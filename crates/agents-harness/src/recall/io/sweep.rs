//! The sweep of one repository: collects what the sessions that were not collected at their end left in the host's records, then removes the files that have outlived their time (→ docs/decisions/recall.md#取りこぼしの回収と古いものの削除は-sessionstart-と-recall-の動詞と-stop-の-1-日-1-回).
//!
//! It only looks at the repository's own directory: a sweep typed with `--all` still sweeps the repository it was typed in. A session whose host record is gone, or has not grown, is left as it is.

use std::fs;
use std::path::Path;

use super::collect::{Context, Outcome, collect};
use super::errors;
use super::store::{entries, head_of, last_mark};
use crate::iso::DAY_MS;
use crate::message::io::store::write_private;
use crate::recall::core::extract::version;
use crate::recall::core::plan::expired;

/// What a sweep did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Swept {
    /// How many sessions were collected, and the items written.
    pub sessions: usize,
    pub items: usize,
    /// The files removed for being past their time.
    pub removed: Vec<String>,
    /// How many collections failed (each is in the errors file).
    pub failures: usize,
}

/// Sweeps `repo_dir`: collects up to `budget` bytes in all, then removes the files past `keep_days`.
pub fn sweep(repo_dir: &Path, errors_file: &Path, keep_days: u64, now_ms: i64, budget: u64) -> Swept {
    let mut swept = Swept::default();
    let mut left = budget;
    for entry in entries(repo_dir) {
        if left == 0 {
            break;
        }
        let Some(head) = head_of(&entry.path) else {
            continue;
        };
        let host = Path::new(&head.host_path);
        let Ok(meta) = fs::metadata(host) else {
            continue;
        };
        let current = version(head.agent == crate::launch::CLAUDE);
        let grown = last_mark(&entry.path)
            .is_none_or(|mark| mark.off != meta.len() || mark.size != meta.len() || mark.ex < current);
        if !grown {
            continue;
        }
        let context = Context {
            agent: head.agent.clone(),
            session_id: head.session_id.clone(),
            clone: head.clone.clone(),
            cwd: head.cwd.clone(),
            role: head.role.clone(),
            pane: head.pane.clone(),
            imported: head.imported,
        };
        match collect(repo_dir, &context, host, left, now_ms) {
            Ok(Outcome::Done { items, read, .. }) => {
                swept.sessions += 1;
                swept.items += items;
                left = left.saturating_sub(read.max(1));
            }
            Ok(_) => {}
            Err(reason) => {
                swept.failures += 1;
                errors::record(errors_file, now_ms, &head.ident, &reason);
            }
        }
    }
    let files: Vec<(String, i64)> = entries(repo_dir)
        .into_iter()
        .map(|entry| (entry.name, entry.written_ms))
        .collect();
    for name in expired(&files, now_ms, keep_days) {
        if fs::remove_file(repo_dir.join(&name)).is_ok() {
            swept.removed.push(name);
        }
    }
    swept
}

/// Whether a day has passed since the marker was written (a repository that was never swept is due).
pub fn due(marker: &Path, now_ms: i64) -> bool {
    let written = fs::metadata(marker)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX));
    written.is_none_or(|at| now_ms.saturating_sub(at) >= DAY_MS)
}

/// Writes the marker, now.
pub fn touch(marker: &Path, now_ms: i64) {
    let _ = write_private(marker, now_ms.to_string().as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall::io::place::session_file;
    use crate::tempdir::TempDir;
    use serde_json::json;
    use std::time::{Duration, SystemTime};

    fn user(uuid: &str, text: &str) -> String {
        format!(
            "{}\n",
            json!({"type":"user","uuid":uuid,"timestamp":"2026-11-11T00:00:00Z","message":{"role":"user","content":text}})
        )
    }

    fn context(id: &str) -> Context {
        Context {
            agent: "claude".into(),
            session_id: id.into(),
            clone: "/w/repo".into(),
            cwd: "/w/repo".into(),
            role: None,
            pane: None,
            imported: false,
        }
    }

    fn age(path: &Path, days: u64) {
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(days * 86_400))
            .unwrap();
    }

    #[test]
    fn a_session_that_ended_without_a_stop_is_collected_from_what_its_record_grew_by() {
        let scratch = TempDir::new("agents-harness-recall-sweep-").unwrap();
        let (repo, errors_file) = (scratch.path.join("repo"), scratch.path.join("errors.jsonl"));
        let host = scratch.path.join("host.jsonl");
        fs::write(&host, user("u1", "一")).unwrap();
        collect(&repo, &context("aaaa"), &host, 1 << 20, 1).unwrap();
        // The session goes on to say more, and ends with no Stop to collect it.
        fs::write(&host, format!("{}{}", user("u1", "一"), user("u2", "二"))).unwrap();
        let swept = sweep(&repo, &errors_file, 365, 5, 1 << 20);
        assert_eq!((swept.sessions, swept.items), (1, 1));
        // Passing: a second sweep finds nothing to do, and the item is not written twice.
        assert_eq!(sweep(&repo, &errors_file, 365, 6, 1 << 20), Swept::default());
        let saved = crate::recall::io::store::keys_of(&session_file(&repo, "claude-aaaa"));
        assert_eq!(saved.len(), 2);
    }

    #[test]
    fn a_session_whose_record_is_gone_is_left_as_it_is_and_the_budget_ends_the_sweep() {
        let scratch = TempDir::new("agents-harness-recall-sweep-").unwrap();
        let (repo, errors_file) = (scratch.path.join("repo"), scratch.path.join("errors.jsonl"));
        let host = scratch.path.join("host.jsonl");
        fs::write(&host, user("u1", "一")).unwrap();
        collect(&repo, &context("aaaa"), &host, 1 << 20, 1).unwrap();
        fs::remove_file(&host).unwrap();
        assert_eq!(sweep(&repo, &errors_file, 365, 5, 1 << 20), Swept::default());
        assert!(session_file(&repo, "claude-aaaa").exists());
    }

    #[test]
    fn only_the_session_files_past_their_time_are_removed_and_nothing_else_in_the_directory() {
        let scratch = TempDir::new("agents-harness-recall-sweep-").unwrap();
        let (repo, errors_file) = (scratch.path.join("repo"), scratch.path.join("errors.jsonl"));
        fs::create_dir_all(&repo).unwrap();
        let old = session_file(&repo, "claude-aaaa");
        let young = session_file(&repo, "codex-bbbb");
        let others = [
            repo.join("errors.jsonl"),
            repo.join(".sweep"),
            repo.join("notes.txt"),
            repo.join("claude-aaaa.lock"),
        ];
        for path in [&old, &young].into_iter().chain(others.iter()) {
            fs::write(path, "").unwrap();
            age(path, 400);
        }
        age(&young, 10);
        let swept = sweep(&repo, &errors_file, 365, crate::clock::now_ms(), 1 << 20);
        assert_eq!(swept.removed, ["claude-aaaa.jsonl"]);
        assert!(!old.exists() && young.exists());
        for path in &others {
            assert!(path.exists(), "{}", path.display());
        }
        // Zero keeps everything, however old.
        assert!(
            sweep(&repo, &errors_file, 0, crate::clock::now_ms(), 1 << 20)
                .removed
                .is_empty()
        );
    }

    #[test]
    fn the_marker_says_a_day_has_passed_only_after_a_day() {
        let scratch = TempDir::new("agents-harness-recall-sweep-").unwrap();
        let marker = scratch.path.join(".sweep");
        let now = crate::clock::now_ms();
        assert!(due(&marker, now));
        touch(&marker, now);
        assert!(!due(&marker, now + DAY_MS / 2));
        assert!(due(&marker, now + DAY_MS + 1000));
    }
}
