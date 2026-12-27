//! Collects one session: reads the host's record from where the last collection stopped, and appends the items and a mark to the session's file (→ docs/decisions/recall.md#保管は前に読んだ位置より後ろだけを読み書く側の失敗で止めない).
//!
//! The same code runs from a Stop hook, from a sweep and from `harness recall sweep`, so a session that ended without a Stop is collected the way another is, and an item is not written twice: the offset of the mark says where to
//! continue, and a record that shrank or was replaced is read again from the top with the keys of the kept items skipped. The lock is the session file's own, waited for only a moment: a collection that finds it held longer leaves the work to the next.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use super::place::session_file;
use super::store::{append, keys_of, last_mark};
use crate::message::core::ids::ident;
use crate::message::io::dirs::ensure_private;
use crate::message::io::lock;
use crate::recall::core::codex::codex;
use crate::recall::core::extract::{claude, version};
use crate::recall::core::item::{Head, Item, Mark, Who};
use crate::recall::core::plan::{Start, complete_len, start};
use crate::watch::core::sessions::codex::rollout::parse_codex_session_meta;

/// How long a collection waits for the lock of the session's file. A lock can stay held for a moment after its holder let it go, when a child process that another thread starts inherits the file (the decision tables run side by side), and a real
/// holder keeps it for the time of one read at most.
const LOCK_WAIT: Duration = Duration::from_millis(500);

/// The most bytes of the host's record read in one collection. A first collection of a record bigger than this takes more than one run, so a Stop that is waited for is never made to wait for a whole big record.
pub const READ_CAP: u64 = 32 * 1024 * 1024;

/// What a collection did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The record has not grown, or is not there.
    Nothing,
    /// Another collection holds the file; it will do the work.
    Busy,
    /// The session is a subagent's and is left out.
    Left,
    /// `items` were written, from `read` bytes of the record; `more` when the cap stopped the read short of the end.
    Done {
        items: usize,
        /// The items by who, in the order of `Who::ALL`.
        who: [usize; 4],
        read: u64,
        more: bool,
    },
}

/// Where the session worked and what it is, as the hook or the head says.
#[derive(Clone, Debug)]
pub struct Context {
    pub agent: String,
    pub session_id: String,
    pub clone: String,
    pub cwd: String,
    pub role: Option<String>,
    pub pane: Option<String>,
    /// The head says the session was imported.
    pub imported: bool,
}

/// The bytes of the first line of a file (at most `limit` of them), for the line that tells what a Codex session is.
fn first_line(file: &mut File, limit: u64) -> Option<String> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut buffer = Vec::new();
    file.by_ref().take(limit).read_to_end(&mut buffer).ok()?;
    let line = buffer.split(|byte| *byte == b'\n').next()?;
    Some(String::from_utf8_lossy(line).to_string())
}

/// Whether the first line of a Codex record says it is a subagent's (the one reader of `watch` reads it), and the session it was forked from when it says. None when the first line is not a `session_meta` that can be read.
fn codex_origin(record: &mut File) -> Option<(bool, Option<String>)> {
    let meta = first_line(record, 256 * 1024).and_then(|line| parse_codex_session_meta(&line))?;
    Some((meta.subagent, meta.forked_from_id))
}

/// Whether the byte before `at` in the file is a line break (an `at` of 0 has nothing before it, and counts as one).
fn before_is_break(file: &mut File, at: u64) -> bool {
    if at == 0 {
        return true;
    }
    let mut byte = [0u8; 1];
    file.seek(SeekFrom::Start(at - 1)).is_ok() && file.read_exact(&mut byte).is_ok() && byte[0] == b'\n'
}

/// The lines one collection appends, as one text: the head (the first time only), the items, and the mark.
fn batch_text(head: Option<&Head>, items: &[Item], mark: Mark) -> String {
    let mut lines: Vec<String> = head.iter().map(|head| head.to_line()).collect();
    lines.extend(items.iter().map(Item::to_line));
    lines.push(mark.to_line());
    lines.join("\n") + "\n"
}

/// Collects the session `context` names, whose record is `host`, into `repo_dir`, reading at most `budget` bytes. `now_ms` stamps the mark.
pub fn collect(repo_dir: &Path, context: &Context, host: &Path, budget: u64, now_ms: i64) -> Result<Outcome, String> {
    let Ok(mut record) = File::open(host) else {
        return Ok(Outcome::Nothing);
    };
    let size = record.metadata().map_err(|err| err.to_string())?.len();
    if size == 0 {
        return Ok(Outcome::Nothing);
    }
    let claude_agent = context.agent == crate::launch::CLAUDE;
    let ident = ident(&context.agent, &context.session_id);
    let file = session_file(repo_dir, &ident);
    let kept_len = std::fs::metadata(&file).map_or(0, |meta| meta.len());
    // A subagent's record is left out: Claude keeps it under `subagents/`, and Codex says it in the first line (looked at when the session is first kept, since a kept session is not a subagent's).
    let mut parent = None;
    if claude_agent {
        if host.components().any(|part| part.as_os_str() == "subagents") {
            return Ok(Outcome::Left);
        }
    } else if kept_len == 0
        && let Some((subagent, forked)) = codex_origin(&mut record)
    {
        if subagent {
            return Ok(Outcome::Left);
        }
        parent = forked.map(|id| crate::message::core::ids::ident(&context.agent, &id));
    }
    ensure_private(repo_dir)?;
    let Ok(_held) = lock::acquire(&file, LOCK_WAIT) else {
        return Ok(Outcome::Busy);
    };
    let mark = if kept_len > 0 { last_mark(&file) } else { None };
    let from = match start(
        mark,
        size,
        mark.is_none_or(|mark| before_is_break(&mut record, mark.off)),
        version(claude_agent),
    ) {
        Start::Nothing => return Ok(Outcome::Nothing),
        Start::From(at) => at,
        Start::Restart => 0,
    };
    let known = if from == 0 && kept_len > 0 {
        keys_of(&file)
    } else {
        HashSet::default()
    };
    record.seek(SeekFrom::Start(from)).map_err(|err| err.to_string())?;
    let mut bytes = Vec::new();
    record
        .by_ref()
        .take(budget)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    let whole = complete_len(&bytes);
    let more = from + (bytes.len() as u64) < size;
    if whole == 0 && more {
        return Err(crate::msg!(
            "recall.line_too_long",
            "{path} の 1 行が、1 回に読む上限（{cap} バイト）より長い",
            path = host.display(),
            cap = budget
        ));
    }
    let text = String::from_utf8_lossy(&bytes[..whole]);
    let mut items: Vec<Item> = Vec::new();
    for line in text.lines() {
        for item in if claude_agent { claude(line) } else { codex(line) } {
            if !known.contains(&item.key) && !items.iter().any(|seen| seen.key == item.key) {
                items.push(item);
            }
        }
    }
    let head = (kept_len == 0).then(|| Head {
        ident,
        agent: context.agent.clone(),
        session_id: context.session_id.clone(),
        clone: context.clone.clone(),
        cwd: context.cwd.clone(),
        role: context.role.clone(),
        pane: context.pane.clone(),
        host_path: host.to_string_lossy().to_string(),
        parent,
        imported: context.imported,
    });
    let mark = Mark {
        off: from + whole as u64,
        size,
        at: now_ms,
        ex: version(claude_agent),
    };
    let batch = batch_text(head.as_ref(), &items, mark);
    append(&file, &batch)?;
    let mut who = [0; 4];
    for item in &items {
        who[Who::ALL.iter().position(|kind| *kind == item.who).unwrap_or(0)] += 1;
    }
    Ok(Outcome::Done {
        items: items.len(),
        who,
        read: whole as u64,
        more,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall::core::item::Line;
    use crate::recall::io::store::lines;
    use crate::tempdir::TempDir;
    use serde_json::json;
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    fn user(uuid: &str, text: &str) -> String {
        format!(
            "{}\n",
            json!({"type":"user","uuid":uuid,"timestamp":"2026-11-11T00:00:00Z","message":{"role":"user","content":text}})
        )
    }

    fn assistant(uuid: &str, text: &str) -> String {
        format!(
            "{}\n",
            json!({"type":"assistant","uuid":uuid,"timestamp":"2026-11-11T00:00:01Z","message":{"role":"assistant","content":[{"type":"text","text":text}]}})
        )
    }

    fn context(agent: &str) -> Context {
        Context {
            agent: agent.into(),
            session_id: "aaaa-1111".into(),
            clone: "/w/repo".into(),
            cwd: "/w/repo".into(),
            role: Some("worker".into()),
            pane: None,
            imported: false,
        }
    }

    struct World {
        scratch: TempDir,
    }

    impl World {
        fn new() -> World {
            World {
                scratch: TempDir::new("agents-harness-recall-collect-").unwrap(),
            }
        }
        fn host(&self) -> std::path::PathBuf {
            self.scratch.path.join("host.jsonl")
        }
        fn repo(&self) -> std::path::PathBuf {
            self.scratch.path.join("repo")
        }
        fn append_host(&self, text: &str) {
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.host())
                .unwrap();
            file.write_all(text.as_bytes()).unwrap();
        }
        fn run(&self, agent: &str) -> Outcome {
            collect(&self.repo(), &context(agent), &self.host(), READ_CAP, 5).unwrap()
        }
        fn saved(&self) -> Vec<String> {
            lines(&session_file(&self.repo(), &format!("claude-{}", "aaaa-1111")))
                .into_iter()
                .filter_map(|line| {
                    if let Line::Say(item) = line {
                        Some(item.text)
                    } else {
                        None
                    }
                })
                .collect()
        }
    }

    #[test]
    fn a_second_collection_reads_only_what_was_added_and_writes_no_item_twice() {
        let world = World::new();
        world.append_host(&format!("{}{}", user("u1", "一"), assistant("a1", "二")));
        assert_eq!(
            world.run("claude"),
            Outcome::Done {
                items: 2,
                who: [1, 0, 1, 0],
                read: world.host().metadata().unwrap().len(),
                more: false
            }
        );
        assert_eq!(world.saved(), ["一", "二"]);
        // Passing: nothing grew, nothing is written.
        assert_eq!(world.run("claude"), Outcome::Nothing);
        world.append_host(&user("u2", "三"));
        assert!(matches!(world.run("claude"), Outcome::Done { items: 1, .. }));
        assert_eq!(world.saved(), ["一", "二", "三"]);
        // The head is written once.
        let heads = lines(&session_file(&world.repo(), "claude-aaaa-1111"))
            .into_iter()
            .filter(|line| matches!(line, Line::Head(_)))
            .count();
        assert_eq!(heads, 1);
    }

    #[test]
    fn the_file_is_private_and_so_is_its_directory() {
        let world = World::new();
        world.append_host(&user("u1", "一"));
        world.run("claude");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&world.repo()), 0o700);
        assert_eq!(mode(&session_file(&world.repo(), "claude-aaaa-1111")), 0o600);
    }

    #[test]
    fn a_half_written_last_line_is_left_until_it_is_whole() {
        let world = World::new();
        let whole = user("u2", "後");
        world.append_host(&format!("{}{}", user("u1", "前"), &whole[..20]));
        assert!(matches!(world.run("claude"), Outcome::Done { items: 1, .. }));
        assert_eq!(world.saved(), ["前"]);
        // The rest of the line arrives, and the line is taken whole, once.
        world.append_host(&whole[20..]);
        assert!(matches!(world.run("claude"), Outcome::Done { items: 1, .. }));
        assert_eq!(world.saved(), ["前", "後"]);
    }

    #[test]
    fn a_record_that_shrank_or_was_replaced_is_read_again_without_writing_the_kept_items_again() {
        let world = World::new();
        world.append_host(&format!("{}{}", user("u1", "一"), user("u2", "二")));
        world.run("claude");
        // Shrunk: the host kept the first line only, and the second one is new text under another id.
        fs::write(world.host(), user("u1", "一")).unwrap();
        assert_eq!(
            world.run("claude"),
            Outcome::Done {
                items: 0,
                who: [0; 4],
                read: world.host().metadata().unwrap().len(),
                more: false
            }
        );
        // Replaced by a larger record that holds the kept line and new ones.
        fs::write(
            world.host(),
            format!("{}{}{}", user("u1", "一"), user("u3", "三"), user("u4", "四")),
        )
        .unwrap();
        assert!(matches!(world.run("claude"), Outcome::Done { items: 2, .. }));
        assert_eq!(world.saved(), ["一", "二", "三", "四"]);
    }

    #[test]
    fn a_record_that_is_gone_or_a_subagents_is_not_collected() {
        let world = World::new();
        assert_eq!(world.run("claude"), Outcome::Nothing);
        assert!(!world.repo().exists());
        // Claude's subagent record lives under `subagents/`.
        let sub = world.scratch.path.join("subagents").join("agent.jsonl");
        fs::create_dir_all(sub.parent().unwrap()).unwrap();
        fs::write(&sub, user("u1", "x")).unwrap();
        assert_eq!(
            collect(&world.repo(), &context("claude"), &sub, READ_CAP, 5).unwrap(),
            Outcome::Left
        );
        // Codex's says it in the first line.
        let codex_sub = world.scratch.path.join("rollout.jsonl");
        fs::write(
            &codex_sub,
            format!(
                "{}\n",
                json!({"timestamp":"t","type":"session_meta","payload":{"id":"x","parent_thread_id":"p"}})
            ),
        )
        .unwrap();
        assert_eq!(
            collect(&world.repo(), &context("codex"), &codex_sub, READ_CAP, 5).unwrap(),
            Outcome::Left
        );
        assert!(!world.repo().exists());
    }

    #[test]
    fn a_big_record_is_read_in_parts_and_a_line_longer_than_the_cap_is_an_error() {
        let world = World::new();
        let line = user("u1", &"あ".repeat(100));
        world.append_host(&format!("{line}{}{}", user("u2", "二"), user("u3", "三")));
        let cap = line.len() as u64 + 10;
        let run = |world: &World| collect(&world.repo(), &context("claude"), &world.host(), cap, 5).unwrap();
        assert!(matches!(
            run(&world),
            Outcome::Done {
                items: 1,
                more: true,
                ..
            }
        ));
        assert!(matches!(
            run(&world),
            Outcome::Done {
                items: 2,
                more: false,
                ..
            }
        ));
        assert_eq!(world.saved().len(), 3);
        // Failing: a line that does not fit the cap at all.
        let tight = World::new();
        tight.append_host(&line);
        assert!(collect(&tight.repo(), &context("claude"), &tight.host(), 20, 5).is_err());
    }

    #[test]
    fn a_collection_that_finds_the_file_held_leaves_the_work_to_the_next() {
        let world = World::new();
        world.append_host(&user("u1", "一"));
        ensure_private(&world.repo()).unwrap();
        let file = session_file(&world.repo(), "claude-aaaa-1111");
        let held = lock::acquire(&file, Duration::ZERO).unwrap();
        assert_eq!(world.run("claude"), Outcome::Busy);
        drop(held);
        assert!(matches!(world.run("claude"), Outcome::Done { items: 1, .. }));
    }
}
