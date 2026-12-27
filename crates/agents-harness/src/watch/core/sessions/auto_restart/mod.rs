//! Which sessions the watcher restarts on its own: the pure side. A session qualifies when it has been idle for a while, started on an older version than the installed CLI, and has not been
//! handled already. What cannot be known from a row (the repository it works in, its input box, its flags) is decided by `gates`, after this.

pub mod draft;
pub mod gates;

use std::collections::BTreeSet;

use crate::watch::core::tools::{Standing, standing};
use crate::watch::core::types::{machine::ToolVersionRow, session::AgentSessionRow};

/// How long a session must have been idle before it is restarted. A session that has just finished its turn is the one most likely to receive the next message within minutes (an Organizer answers a
/// report, a person reads the output and types), so restarting it then would cut that off. Five minutes (→ docs/decisions/restart.md#watch-は-idle-で遅れたセッションを会話を続けて再起動する).
pub const MIN_IDLE_SECONDS: u64 = 300;

/// The key under which a decision about a session is remembered: the CLI, the conversation, and the installed version it was decided against. The pid is not part of it, because a restart gives the
/// conversation a new pid; a session that is still behind after its restart (the new process reads an old version) must not be restarted again for the same installed version.
pub fn settle_key(agent: &str, session_id: &str, installed: &str) -> String {
    format!("{agent}:{session_id}:{installed}")
}

/// Whether a session that runs `running` is behind the installed `installed`: **exactly `Behind`** by version. A session on a newer prerelease than the installed CLI, one whose version cannot be ranked,
/// and one whose version (or the installed one) is unknown are not behind (restarting them would move them to an older version, or on a guess). This is the one judgment of "behind" that the watcher's automatic restart
/// (`candidates`) and `harness restart --closed` with `worker_on_close = "auto"` share.
pub fn is_behind_installed(running: Option<&str>, installed: Option<&str>) -> bool {
    standing(running, installed) == Standing::Behind
}

/// A session to consider, with the installed version it is behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub row: AgentSessionRow,
    pub installed: String,
}

/// The sessions that are idle, behind the installed CLI, and not settled, in the order of `rows`.
///
/// - Status is exactly `idle`: `busy`, `waiting`, `shell` (a background shell or monitor is running; measured with Claude Code 2.1.317; while a background subagent runs it is `shell` or `busy`) and an unreadable `?` are not.
/// - Idle for at least `MIN_IDLE_SECONDS`; an unknown idle time does not count.
/// - **Exactly `Behind`** by version: a session on a newer prerelease than the installed CLI, or one whose version cannot be ranked, is not restarted (restarting it would move it to an older version).
/// - Not the watcher's own session, and the conversation id is known (the restart continues the conversation).
pub fn candidates(rows: &[AgentSessionRow], versions: &[ToolVersionRow], settled: &BTreeSet<String>) -> Vec<Candidate> {
    rows.iter()
        .filter_map(|row| {
            if row.is_self || !row.status.is_idle() || row.idle_seconds.is_none_or(|idle| idle < MIN_IDLE_SECONDS) {
                return None;
            }
            let session = row.session_id.as_deref().filter(|id| !id.is_empty())?;
            let installed = versions
                .iter()
                .find(|tool| tool.name == row.agent)?
                .version
                .as_deref()?;
            if !is_behind_installed(row.version.as_deref(), Some(installed)) {
                return None;
            }
            (!settled.contains(&settle_key(&row.agent, session, installed))).then(|| Candidate {
                row: row.clone(),
                installed: installed.to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{session_row, tool_row};

    fn row(change: impl FnOnce(&mut AgentSessionRow)) -> AgentSessionRow {
        let mut row = session_row();
        row.agent = "claude".to_string();
        row.status = crate::session_status::Status::Idle;
        row.idle_seconds = Some(MIN_IDLE_SECONDS);
        row.version = Some("2.1.317".to_string());
        row.session_id = Some("abc".to_string());
        change(&mut row);
        row
    }

    fn versions() -> Vec<ToolVersionRow> {
        vec![
            tool_row("claude", Some("2.1.318"), Some("2.1.318")),
            tool_row("codex", Some("0.166.0"), Some("0.166.0")),
        ]
    }

    fn picked(rows: &[AgentSessionRow], settled: &BTreeSet<String>) -> usize {
        candidates(rows, &versions(), settled).len()
    }

    #[test]
    fn an_idle_session_on_an_older_version_is_a_candidate_for_both_clis() {
        let codex = row(|row| {
            row.agent = "codex".to_string();
            row.version = Some("0.165.0".to_string());
        });
        let found = candidates(&[row(|_| {}), codex], &versions(), &BTreeSet::new());
        assert_eq!(
            found
                .iter()
                .map(|c| (c.row.agent.as_str(), c.installed.as_str()))
                .collect::<Vec<_>>(),
            [("claude", "2.1.318"), ("codex", "0.166.0")]
        );
    }

    #[test]
    fn a_codex_row_is_judged_by_the_version_of_its_process_as_a_claude_row_is() {
        let none = BTreeSet::new();
        let codex = |version: Option<&str>| {
            row(|r| {
                r.agent = "codex".to_string();
                r.version = version.map(str::to_string);
            })
        };
        // A process of an older release is restarted; a process of the installed release, which may be a thread created long ago and resumed since, is not; a process whose version is unknown is not.
        assert_eq!(picked(&[codex(Some("0.165.0"))], &none), 1);
        assert_eq!(picked(&[codex(Some("0.166.0"))], &none), 0);
        assert_eq!(picked(&[codex(None)], &none), 0);
    }

    #[test]
    fn what_is_not_idle_not_long_enough_idle_not_behind_or_not_continuable_is_left_alone() {
        let none = BTreeSet::new();
        // Each failing example is the passing one with a single thing changed.
        assert_eq!(picked(&[row(|_| {})], &none), 1);
        for status in ["busy", "waiting", "shell", "?", "no record", "thinking"] {
            assert_eq!(
                picked(
                    &[row(
                        |r| r.status = crate::session_status::Status::from_host(Some(status))
                    )],
                    &none
                ),
                0,
                "{status}"
            );
        }
        assert_eq!(
            picked(&[row(|r| r.idle_seconds = Some(MIN_IDLE_SECONDS - 1))], &none),
            0
        );
        assert_eq!(picked(&[row(|r| r.idle_seconds = None)], &none), 0);
        assert_eq!(picked(&[row(|r| r.version = Some("2.1.318".to_string()))], &none), 0);
        assert_eq!(
            picked(&[row(|r| r.version = Some("2.1.319-beta.1".to_string()))], &none),
            0
        );
        assert_eq!(picked(&[row(|r| r.version = Some("nightly".to_string()))], &none), 0);
        assert_eq!(picked(&[row(|r| r.version = None)], &none), 0);
        assert_eq!(picked(&[row(|r| r.is_self = true)], &none), 0);
        assert_eq!(picked(&[row(|r| r.session_id = None)], &none), 0);
        assert_eq!(picked(&[row(|r| r.session_id = Some(String::new()))], &none), 0);
        // Nothing installed to compare against: no comparison is made.
        assert!(candidates(&[row(|_| {})], &[tool_row("claude", None, None)], &none).is_empty());
        assert!(candidates(&[row(|_| {})], &[], &none).is_empty());
    }

    #[test]
    fn a_settled_conversation_is_not_taken_again_for_the_same_installed_version_whatever_its_pid() {
        let mut settled = BTreeSet::new();
        settled.insert(settle_key("claude", "abc", "2.1.318"));
        // Failing example: the same conversation under a new pid (what a restart gives), still reading the old version.
        assert_eq!(picked(&[row(|r| r.pid = 999)], &settled), 0);
        // Passing examples: another conversation, another CLI, and the same conversation once the installed version moves on.
        assert_eq!(
            picked(&[row(|r| r.session_id = Some("other".to_string()))], &settled),
            1
        );
        let newer = vec![tool_row("claude", Some("2.1.319"), Some("2.1.319"))];
        assert_eq!(candidates(&[row(|_| {})], &newer, &settled).len(), 1);
    }
}
