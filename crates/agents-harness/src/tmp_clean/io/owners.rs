//! The conversations that are running now, and so which working directories have an owner that is alive. The input of the judgment is the set of the first 8 characters of the conversation ids; where the set is read from can change (→ docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する).
//!
//! When the reading is not whole (`core::reading`), a name that no id has is not evidence that its conversation is over.
//!
//! The ids are those of the rows of `harness sessions` (Claude's `sessionId`, Codex's thread id), of every session on the machine and not only of the clone: an id that is running anywhere keeps its directories, which is the safe side.

use std::collections::HashSet;
use std::io::ErrorKind;

use crate::agent_process::{find_agent, parent_pid};
use crate::tmp_clean::core::judge::Owner;
use crate::tmp_clean::core::reading::{Facts, Gap, Running, Unseen, gap, running_sessions, unrecorded};
use crate::watch::io::processes::PsReader;
use crate::watch::io::sessions::SessionsReader;
use crate::watch::io::sessions::claude::{live_flags, read_session_records};

/// The first 8 characters of every running conversation, without the session that this restart ends (`ending_pid`).
pub fn running_ids(running: &[Running], ending_pid: i64) -> HashSet<String> {
    running
        .iter()
        .filter(|one| one.pid != ending_pid)
        .map(|one| one.session_id.chars().take(8).collect::<String>().to_lowercase())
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

/// The running conversations on the machine now, and why the list may lack one.
pub struct Reading {
    pub running: Vec<Running>,
    pub gap: Option<Gap>,
}

/// Whether this command runs inside an agent session: an agent above it, or the variable that an agent passes to its children (in a Codex sandbox the parents are not seen).
fn inside_agent() -> bool {
    find_agent(parent_pid()).is_some()
        || ["CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// The sessions on the machine now, read from the same places `harness sessions` reads. The session that a restart ends (`ending_pid`) needs no record.
pub fn read_now(ending_pid: i64) -> Reading {
    let records = crate::host_homes::from_env().claude.map(|home| home.join("sessions"));
    let unlisted = records.as_ref().and_then(|dir| match std::fs::read_dir(dir) {
        Err(why) if why.kind() != ErrorKind::NotFound => Some(why.to_string()),
        _ => None,
    });
    let mut reader = SessionsReader::from_env();
    let rows = reader.read(crate::clock::now_ms(), std::process::id());
    let found = records.as_ref().map_or_default(|dir| read_session_records(dir));
    let snapshot = PsReader::new().snapshot();
    let alive = live_flags(&found, &snapshot.procs, snapshot.error.is_some());
    let running = running_sessions(&found, &alive, &rows);
    let facts = Facts {
        records,
        unlisted,
        ps_failed: reader.ps_failed() || snapshot.error.is_some(),
        unrecorded: unrecorded(&rows, ending_pid),
        other_home: reader
            .other_home()
            .iter()
            .filter(|(pid, _)| i64::from(*pid) != ending_pid)
            .map(|(pid, directory)| Unseen {
                pid: *pid,
                directory: directory.clone(),
            })
            .collect(),
        inside_agent: inside_agent(),
        identified: running.len(),
    };
    Reading {
        running,
        gap: gap(&facts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(pid: i64, id: &str) -> Running {
        Running {
            pid,
            session_id: id.to_string(),
            status: "idle".to_string(),
        }
    }

    #[test]
    fn a_name_is_alive_when_a_running_conversation_starts_with_it_and_ended_when_none_does() {
        let ids = running_ids(
            &[
                running(10, "aaaaaaaa-0000-4000-8000-000000000000"),
                running(11, "BBBBBBBB-1111"),
            ],
            -1,
        );
        // Failing: a name that no running conversation has (a conversation that is over, or one before a `/clear`). Passing: the id of a running one, whatever the case.
        assert_eq!(owner_of(&ids, "cccccccc"), Owner::Ended);
        assert_eq!(owner_of(&ids, "aaaaaaaa"), Owner::Alive);
        assert_eq!(owner_of(&ids, "bbbbbbbb"), Owner::Alive);
    }

    #[test]
    fn after_a_clear_the_directory_of_the_old_conversation_goes_and_that_of_the_new_one_stays() {
        // The process lives on and its conversation id changes: the reading before and the reading after, for the same pid. Failing: the directory of the id from before. Passing: the one of the id from after.
        let before = running_ids(&[running(10, "5ad8ba6d-26fd-4898-a688-897a23c6e594")], -1);
        let after = running_ids(&[running(10, "1ff2242e-f9c5-417c-84e7-05b589b78c22")], -1);
        assert_eq!(owner_of(&before, "5ad8ba6d"), Owner::Alive);
        assert_eq!(owner_of(&after, "5ad8ba6d"), Owner::Ended);
        assert_eq!(owner_of(&after, "1ff2242e"), Owner::Alive);
    }

    #[test]
    fn the_session_that_the_restart_ends_does_not_keep_its_directories() {
        let rows = [running(10, "aaaaaaaa-1"), running(12, "dddddddd-1")];
        let ids = running_ids(&rows, 10);
        assert_eq!(owner_of(&ids, "aaaaaaaa"), Owner::Ended, "the ending one");
        assert_eq!(owner_of(&ids, "dddddddd"), Owner::Alive, "another one");
    }
}
