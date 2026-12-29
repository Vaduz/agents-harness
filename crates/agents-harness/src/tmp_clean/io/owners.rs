//! The conversations that are running now, and so which working directories have an owner that is alive. The input of the judgment is the set of the first 8 characters of the conversation ids; where the set is read from can change (→ docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する).
//!
//! When the reading is not whole (`core::reading`), a name that no id has is not evidence that its conversation is over.
//!
//! The ids are those of the rows of `harness sessions` (Claude's `sessionId`, Codex's thread id), of every session on the machine and not only of the clone: an id that is running anywhere keeps its directories, which is the safe side.

use std::collections::HashSet;
use std::io::ErrorKind;

use crate::tmp_clean::core::judge::Owner;
use crate::tmp_clean::core::reading::{Facts, Gap, Unseen, gap, rows_facts};
use crate::watch::core::sessions::claude::{AgentSessionRecord, is_interactive_session};
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::processes::PsReader;
use crate::watch::io::sessions::SessionsReader;
use crate::watch::io::sessions::claude::{live_flags, read_session_records};

/// One running session as the reading gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub pid: i64,
    pub session_id: Option<String>,
}

/// The first 8 characters of every running conversation, without the session that this restart ends (`ending_pid`). A session with no id gives none: whether that leaves the reading whole is `core::reading`.
pub fn running_ids(seen: &[Seen], ending_pid: i64) -> HashSet<String> {
    seen.iter()
        .filter(|one| one.pid != ending_pid)
        .filter_map(|one| one.session_id.as_deref())
        .map(|id| id.chars().take(8).collect::<String>().to_lowercase())
        .collect()
}

/// Whether the 8 characters `prefix` belong to a conversation that is running.
pub fn owner_of(ids: &HashSet<String>, prefix: &str) -> Owner {
    if ids.contains(prefix) {
        Owner::Alive
    } else {
        Owner::Ended
    }
}

/// The sessions on the machine now, each with whether it works in the clone, and why the list may lack one.
pub struct Reading {
    pub rows: Vec<AgentSessionRow>,
    /// The running sessions that the list leaves out and whose record is readable: `claude -p`.
    pub unlisted_sessions: Vec<Seen>,
    pub gap: Option<Gap>,
}

impl Reading {
    pub fn seen(&self) -> Vec<Seen> {
        self.rows
            .iter()
            .map(|row| Seen {
                pid: i64::from(row.pid),
                session_id: row.session_id.clone(),
            })
            .chain(self.unlisted_sessions.iter().cloned())
            .collect()
    }
}

/// The running sessions among `records` (with whether each is alive) that `harness sessions` does not list: the non-interactive ones.
pub fn not_listed(records: &[AgentSessionRecord], alive: &[bool]) -> Vec<Seen> {
    records
        .iter()
        .zip(alive)
        .filter(|(record, alive)| **alive && !is_interactive_session(record))
        .map(|(record, _)| Seen {
            pid: i64::from(record.pid),
            session_id: Some(record.session_id.clone()),
        })
        .collect()
}

/// The sessions on the machine now, read from the same place `harness sessions` reads. The session that a restart ends (`ending_pid`) needs no record.
pub fn read_now(ending_pid: i64) -> Reading {
    let records = crate::host_homes::from_env().claude.map(|home| home.join("sessions"));
    let unlisted = records.as_ref().and_then(|dir| match std::fs::read_dir(dir) {
        Err(why) if why.kind() != ErrorKind::NotFound => Some(why.to_string()),
        _ => None,
    });
    let mut reader = SessionsReader::from_env();
    let rows = reader.read(crate::clock::now_ms(), std::process::id());
    let unlisted_sessions = records.as_ref().map_or_default(|dir| {
        let found = read_session_records(dir);
        let snapshot = PsReader::new().snapshot();
        let alive = live_flags(&found, &snapshot.procs, snapshot.error.is_some());
        not_listed(&found, &alive)
    });
    let (unrecorded, identified) = rows_facts(&rows, ending_pid);
    let other_home = reader
        .other_home()
        .iter()
        .filter(|(pid, _)| i64::from(*pid) != ending_pid)
        .map(|(pid, directory)| Unseen {
            pid: *pid,
            directory: directory.clone(),
        })
        .collect();
    let facts = Facts {
        records,
        unlisted,
        ps_failed: reader.ps_failed(),
        unrecorded,
        other_home,
        identified,
    };
    Reading {
        rows,
        unlisted_sessions,
        gap: gap(&facts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(pid: i64, id: Option<&str>) -> Seen {
        Seen {
            pid,
            session_id: id.map(str::to_string),
        }
    }

    #[test]
    fn a_name_is_alive_when_a_running_conversation_starts_with_it_and_ended_when_none_does() {
        let ids = running_ids(
            &[
                seen(10, Some("aaaaaaaa-0000-4000-8000-000000000000")),
                seen(11, Some("BBBBBBBB-1111")),
            ],
            -1,
        );
        // Failing: a name that no running conversation has (a conversation that is over, or one before a `/clear`). Passing: the id of a running one, whatever the case and wherever it runs.
        assert_eq!(owner_of(&ids, "cccccccc"), Owner::Ended);
        assert_eq!(owner_of(&ids, "aaaaaaaa"), Owner::Alive);
        assert_eq!(owner_of(&ids, "bbbbbbbb"), Owner::Alive);
    }

    #[test]
    fn after_a_clear_the_directory_of_the_old_conversation_goes_and_that_of_the_new_one_stays() {
        // The process lives on and its conversation id changes: the reading before and the reading after, for the same pid. Failing: the directory of the id from before. Passing: the one of the id from after.
        let before = running_ids(&[seen(10, Some("5ad8ba6d-26fd-4898-a688-897a23c6e594"))], -1);
        let after = running_ids(&[seen(10, Some("1ff2242e-f9c5-417c-84e7-05b589b78c22"))], -1);
        assert_eq!(owner_of(&before, "5ad8ba6d"), Owner::Alive);
        assert_eq!(owner_of(&after, "5ad8ba6d"), Owner::Ended);
        assert_eq!(owner_of(&after, "1ff2242e"), Owner::Alive);
    }

    #[test]
    fn the_session_that_the_restart_ends_does_not_keep_its_directories() {
        let rows = [seen(10, Some("aaaaaaaa-1")), seen(12, Some("dddddddd-1"))];
        let ids = running_ids(&rows, 10);
        assert_eq!(owner_of(&ids, "aaaaaaaa"), Owner::Ended, "the ending one");
        assert_eq!(owner_of(&ids, "dddddddd"), Owner::Alive, "another one in the clone");
    }

    #[test]
    fn a_running_claude_p_owns_its_directory_and_an_ended_one_does_not() {
        let record = |pid: u32, id: &str, entrypoint: &str| {
            crate::watch::core::sessions::claude::parse_agent_session(&format!(
                r#"{{"pid":{pid},"sessionId":"{id}","entrypoint":"{entrypoint}"}}"#
            ))
            .unwrap()
        };
        let records = [
            record(1, "aaaaaaaa-1", "sdk-cli"),
            record(2, "bbbbbbbb-1", "sdk-cli"),
            record(3, "cccccccc-1", "cli"),
        ];
        // Passing: the running non-interactive one is added. Failing: the ended one, and the interactive one, which the list already holds.
        let ids = running_ids(&not_listed(&records, &[true, false, true]), -1);
        assert_eq!(ids, HashSet::from(["aaaaaaaa".to_string()]));
    }
}
