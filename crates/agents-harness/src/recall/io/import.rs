//! `harness recall import`: takes the host's records that were there before the hooks kept them into the store (→ docs/decisions/recall.md#前から在る会話の記録は手で取り込む).
//!
//! Which records are taken is decided by where the session worked (the record says it), not by the name of the directory the host keeps it in. The reading and the writing are the collection's (`collect`), the one the
//! hooks use, so a session kept by a hook goes on from its mark, and a second import writes nothing twice. `--check` runs the same collection in a scratch directory, so what it counts is what an import would write.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use super::collect::{Context, Outcome, READ_CAP, collect};
use super::hosts::{self, Found};
use super::place::{repo_dir, session_file};
use super::settings::Settings;
use crate::clone_place::Here;
use crate::launch::{CLAUDE, CODEX};
use crate::message::core::ids::ident;
use crate::message::io::dirs::{Dirs, ensure_private};
use crate::recall::core::scope::{is_old, root_of};
use crate::records::io::others::others;
use crate::stats::io::transcripts::Transcripts;
use crate::tempdir::TempDir;

/// What an import was asked to do.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Count what would be taken in, and write nothing.
    pub check: bool,
    /// The agents to take records of: both when empty.
    pub agents: Vec<String>,
}

/// What an import found and did for one agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    /// The records looked at.
    pub scanned: usize,
    /// Not taken: the session worked elsewhere (or the record does not say where), it is a subagent's, it is older than the kept time, or another collection held its file.
    pub other: usize,
    pub subagent: usize,
    pub old: usize,
    pub busy: usize,
    /// Not taken: the records of another repository that used the path name the session.
    pub theirs: usize,
    /// Taken: a session that was not in the store, one that had more to say than the store had, and one that had nothing new.
    pub new: usize,
    pub continued: usize,
    pub unchanged: usize,
    pub items: usize,
    /// The items by who, in the order of `Who::ALL`.
    pub who: [usize; 4],
    /// The bytes of the records read.
    pub read: u64,
    /// The sessions whose collection failed, with the reason.
    pub failures: Vec<(String, String)>,
}

/// What an import did, per agent, in the order Claude, Codex (an agent that was not asked for has no entry).
#[derive(Debug, Default)]
pub struct Report {
    pub sides: Vec<(&'static str, Side)>,
    /// How many clones of the repository the records were matched against.
    pub clones: usize,
    /// Another repository used the path: a session its records do not name cannot be told from this repository's.
    pub reused_path: bool,
}

/// The clones of the repository: the Organizer's, and the Worker clones next to it that exist, with their symbolic links resolved.
pub fn clone_roots(here: &Here) -> Vec<PathBuf> {
    let mut roots = vec![here.organizer_root.clone()];
    for number in &here.numbers {
        let dir = crate::worker_clone::clone_resolved(&here.organizer_root, *number);
        if dir.is_dir() {
            roots.push(dir);
        }
    }
    roots
}

fn real(path: &str) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path))
}

/// Takes in (or counts) one record. The collection goes on step by step until the end of the record.
fn take(side: &mut Side, found: &Found, context: &Context, dir: &Path, now_ms: i64, existed: bool) {
    let name = ident(&context.agent, &context.session_id);
    let (mut did, mut moved) = (false, false);
    loop {
        match collect(dir, context, &found.path, READ_CAP, now_ms) {
            Ok(Outcome::Done { items, who, read, more }) => {
                did = true;
                moved |= items > 0 || read > 0;
                side.items += items;
                side.read += read;
                for (total, count) in side.who.iter_mut().zip(who) {
                    *total += count;
                }
                if !more {
                    break;
                }
            }
            Ok(Outcome::Busy) => {
                side.busy += 1;
                return;
            }
            Ok(Outcome::Left) => {
                side.subagent += 1;
                return;
            }
            Ok(Outcome::Nothing) => break,
            Err(reason) => {
                side.failures.push((name, reason));
                return;
            }
        }
    }
    match (existed, did) {
        (false, true) => side.new += 1,
        (true, true) if moved => side.continued += 1,
        _ => side.unchanged += 1,
    }
}

/// Makes the file's last-written time the record's, so the sweep ages the imported session by when it last said anything and not by the day of the import.
fn age_like_the_record(file: &Path, written_ms: i64, now_ms: i64) {
    let at = written_ms.clamp(0, now_ms);
    if let Ok(handle) = OpenOptions::new().append(true).open(file) {
        let _ = handle.set_modified(UNIX_EPOCH + Duration::from_millis(u64::try_from(at).unwrap_or(0)));
    }
}

/// Imports (or counts, with `--check`) the records of the repository's clones. The setting is the caller's to look at first: this takes in what it is asked to.
pub fn run(
    dirs: &Dirs,
    here: &Here,
    settings: Settings,
    options: &Options,
    transcripts: &Transcripts,
    now_ms: i64,
) -> Result<Report, String> {
    let roots = clone_roots(here);
    let real_dir = repo_dir(dirs, &here.repo);
    let scratch = if options.check {
        Some(TempDir::new("agents-harness-recall-check-").map_err(|err| err.to_string())?)
    } else {
        None
    };
    let target = scratch
        .as_ref()
        .map_or_else(|| real_dir.clone(), |scratch| scratch.path.join("repo"));
    let others = others(dirs, &here.organizer_root);
    let mut report = Report {
        clones: roots.len(),
        reused_path: others.had,
        ..Report::default()
    };
    let wanted = |agent: &str| options.agents.is_empty() || options.agents.iter().any(|name| name == agent);
    for (agent, found) in [
        (
            CLAUDE,
            wanted(CLAUDE).then(|| transcripts.claude_projects().map_or_default(|dir| hosts::claude(&dir))),
        ),
        (
            CODEX,
            wanted(CODEX).then(|| transcripts.codex_sessions().map_or_default(|dir| hosts::codex(&dir))),
        ),
    ] {
        let Some(found) = found else {
            continue;
        };
        let mut side = Side::default();
        for record in found {
            side.scanned += 1;
            let Some(cwd) = record.cwd.as_deref().filter(|_| !record.subagent) else {
                if record.subagent {
                    side.subagent += 1;
                } else {
                    side.other += 1;
                }
                continue;
            };
            let Some(at) = root_of(&real(cwd), &roots) else {
                side.other += 1;
                continue;
            };
            if is_old(record.written_ms, now_ms, settings.keep_days) {
                side.old += 1;
                continue;
            }
            let context = Context {
                agent: agent.to_string(),
                session_id: record.session_id.clone(),
                clone: roots[at].to_string_lossy().to_string(),
                cwd: cwd.to_string(),
                role: None,
                pane: None,
                imported: true,
            };
            let name = ident(agent, &record.session_id);
            if others.theirs.contains(&name) {
                side.theirs += 1;
                continue;
            }
            let kept = session_file(&real_dir, &name);
            let existed = kept.is_file();
            if let Some(scratch_dir) = scratch.as_ref().map(|_| &target) {
                // The scratch directory holds this session only, as the store has it (nothing, or the file as it is), so the count is of one session at a time.
                let _ = fs::remove_dir_all(scratch_dir);
                ensure_private(scratch_dir)?;
                if existed {
                    fs::copy(&kept, session_file(scratch_dir, &name)).map_err(|err| err.to_string())?;
                }
            }
            let before = (side.new, side.continued);
            take(&mut side, &record, &context, &target, now_ms, existed);
            if !options.check && (side.new, side.continued) != before {
                age_like_the_record(&kept, record.written_ms, now_ms);
            }
        }
        report.sides.push((agent, side));
    }
    Ok(report)
}
