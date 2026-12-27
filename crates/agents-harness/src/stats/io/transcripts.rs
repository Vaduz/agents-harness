//! The conversation records of the agents, read for tokens: `<Claude home>/projects/*/<sessionId>.jsonl` (Claude) and `<Codex home>/sessions/*/*/*/rollout-*-<thread id>.jsonl` (Codex). The homes are the ones `host_homes` answers.
//!
//! Each record is read once and kept, so a session that appears in several totals is not read again. A record that cannot be found or read is `None`, which the totals say as "unreadable".

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::host_homes::{self, HostHomes};
use crate::message::core::ids::split_ident;
use crate::stats::core::tokens::{Record, Usage};

/// The homes of the two agents and what has been read of them.
pub struct Transcripts {
    claude_home: Option<PathBuf>,
    codex_home: Option<PathBuf>,
    read: RefCell<BTreeMap<String, Option<Record>>>,
}

impl Transcripts {
    /// The homes of this user, as `host_homes` answers them. A home that cannot be named has no records.
    pub fn of_this_user() -> Transcripts {
        Transcripts::of(host_homes::from_env())
    }

    pub fn of(homes: HostHomes) -> Transcripts {
        Transcripts {
            claude_home: homes.claude,
            codex_home: homes.codex,
            read: RefCell::new(BTreeMap::new()),
        }
    }

    #[cfg(test)]
    pub fn at(claude_home: PathBuf, codex_home: PathBuf) -> Transcripts {
        Transcripts::of(HostHomes {
            claude: Some(claude_home),
            codex: Some(codex_home),
        })
    }

    /// The tokens the session used in `[from_ms, to_ms)`. None when its record is not there, cannot be read, or has no reading.
    pub fn tokens(&self, identifier: &str, from_ms: i64, to_ms: i64) -> Option<Usage> {
        let mut cache = self.read.borrow_mut();
        let record = cache
            .entry(identifier.to_string())
            .or_insert_with(|| self.load(identifier));
        record.as_ref()?.between(from_ms, to_ms)
    }

    /// Where Claude keeps the records of its sessions (`projects/`), and Codex (`sessions/`). None when the home cannot be named.
    pub fn claude_projects(&self) -> Option<PathBuf> {
        self.claude_home.as_ref().map(|home| home.join("projects"))
    }

    pub fn codex_sessions(&self) -> Option<PathBuf> {
        self.codex_home.as_ref().map(|home| home.join("sessions"))
    }

    /// Where Claude keeps the files of its registry of live sessions (`sessions/<pid>.json`). None when the home cannot be named.
    pub fn claude_sessions(&self) -> Option<PathBuf> {
        self.claude_home.as_ref().map(|home| home.join("sessions"))
    }

    /// The path of the session's record: where the host keeps it, or None when it cannot be found.
    pub fn path_of(&self, identifier: &str) -> Option<PathBuf> {
        let (agent, id) = split_ident(identifier)?;
        if agent == "claude" {
            find_claude(&self.claude_projects()?, id)
        } else {
            find_codex(&self.codex_sessions()?, id)
        }
    }

    fn load(&self, identifier: &str) -> Option<Record> {
        let (agent, _) = split_ident(identifier)?;
        let path = self.path_of(identifier)?;
        let text = fs::read_to_string(path).ok()?;
        Some(if agent == "claude" {
            Record::of_claude(&text)
        } else {
            Record::of_codex(&text)
        })
    }
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    })
}

/// `projects/<slug>/<id>.jsonl`. A session id that is only the start of the id (the form `harness message` allows) is not looked up: the id here is whole.
fn find_claude(projects: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.contains('/') {
        return None;
    }
    subdirs(projects)
        .into_iter()
        .map(|slug| slug.join(format!("{id}.jsonl")))
        .find(|path| path.is_file())
}

/// `sessions/<YYYY>/<MM>/<DD>/rollout-<time>-<id>.jsonl`.
fn find_codex(sessions: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.contains('/') {
        return None;
    }
    let suffix = format!("-{id}.jsonl");
    for year in subdirs(sessions) {
        for month in subdirs(&year) {
            for day in subdirs(&month) {
                let Ok(entries) = fs::read_dir(&day) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("rollout-") && name.ends_with(&suffix) {
                        return Some(entry.path());
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso;
    use crate::tempdir::TempDir;

    fn at(text: &str) -> i64 {
        iso::parse(text).unwrap()
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn world() -> (TempDir, Transcripts) {
        let scratch = TempDir::new("agents-harness-transcripts-").unwrap();
        let claude = scratch.path.join("claude");
        let codex = scratch.path.join("codex");
        write(
            &claude.join("projects/-w-repo2/aaaa-1111.jsonl"),
            "{\"type\":\"assistant\",\"timestamp\":\"2026-11-10T01:00:00Z\",\"message\":{\"id\":\"m1\",\"usage\":{\"input_tokens\":3,\"output_tokens\":4}}}\n",
        );
        write(
            &codex.join("sessions/2026/11/10/rollout-2026-11-10T01-00-00-bbbb-2222.jsonl"),
            "{\"timestamp\":\"2026-11-10T01:00:00Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":50,\"cached_input_tokens\":5,\"output_tokens\":6}}}}\n",
        );
        let transcripts = Transcripts::at(claude, codex);
        (scratch, transcripts)
    }

    #[test]
    fn a_claude_session_and_a_codex_thread_are_found_by_their_identifier_and_read() {
        let (_scratch, transcripts) = world();
        let (from, to) = (at("2026-11-10T00:00:00Z"), at("2026-11-11T00:00:00Z"));
        let claude = transcripts.tokens("claude-aaaa-1111", from, to).unwrap();
        assert_eq!((claude.input, claude.output), (3, 4));
        let codex = transcripts.tokens("codex-bbbb-2222", from, to).unwrap();
        assert_eq!((codex.input, codex.output, codex.cache_read), (45, 6, 5));
    }

    #[test]
    fn a_session_whose_record_is_not_there_or_whose_identifier_is_not_one_is_unreadable() {
        let (_scratch, transcripts) = world();
        for identifier in ["claude-missing", "codex-missing", "other-1", "claude-", "claude-../x"] {
            assert_eq!(transcripts.tokens(identifier, 0, i64::MAX), None, "{identifier}");
        }
    }

    #[test]
    fn the_records_are_read_in_the_homes_that_are_answered_and_a_home_that_cannot_be_named_has_none() {
        // The record of the Claude session is in the replaced home (`CLAUDE_CONFIG_DIR`), and a decoy under `HOME/.claude` names the same session with other tokens. Passing example: the replaced one is read. Failing example
        // (before the one rule, for the readers that did not follow the variable): the `HOME` one. With no `HOME` and no override there is no home and no record.
        use crate::host_homes::homes_in;
        let scratch = TempDir::new("agents-harness-transcripts-").unwrap();
        let line = |output: u64| {
            format!(
                "{{\"type\":\"assistant\",\"timestamp\":\"2026-11-10T01:00:00Z\",\"message\":{{\"id\":\"m1\",\"usage\":{{\"input_tokens\":1,\"output_tokens\":{output}}}}}}}\n"
            )
        };
        write(&scratch.path.join("replaced/projects/-w/aaaa-1111.jsonl"), &line(40));
        write(&scratch.path.join("home/.claude/projects/-w/aaaa-1111.jsonl"), &line(2));
        let (from, to) = (at("2026-11-10T00:00:00Z"), at("2026-11-11T00:00:00Z"));
        let home = scratch.path.join("home").display().to_string();
        let replaced = scratch.path.join("replaced").display().to_string();
        let output = |vars: Vec<(&str, String)>| {
            let transcripts = Transcripts::of(homes_in(|name| {
                vars.iter().find(|(key, _)| *key == name).map(|(_, value)| value.into())
            }));
            transcripts
                .tokens("claude-aaaa-1111", from, to)
                .map(|usage| usage.output)
        };
        assert_eq!(
            output(vec![("HOME", home.clone()), ("CLAUDE_CONFIG_DIR", replaced)]),
            Some(40)
        );
        assert_eq!(output(vec![("HOME", home)]), Some(2));
        assert_eq!(output(vec![]), None);
    }
}
