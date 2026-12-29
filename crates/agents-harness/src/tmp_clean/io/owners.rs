//! The conversations that are running now, and so which working directories have an owner that is alive. The input of the judgment is the set of the first 8 characters of the conversation ids; where the set is read from can change (→ docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する).
//!
//! When the reading is not whole (`core::reading`), a name that no id has is not evidence that its conversation is over.
//!
//! The ids are those of the rows of `harness sessions` (Claude's `sessionId`, Codex's thread id), of every session on the machine and not only of the clone: an id that is running anywhere keeps its directories, which is the safe side.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::Path;

use crate::tmp_clean::core::judge::Owner;
use crate::tmp_clean::core::reading::{Facts, Gap, gap};
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::sessions::SessionsReader;

/// One running session as the reading gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub pid: i64,
    pub session_id: Option<String>,
    /// Whether its working directory is in the clone that is cleared.
    pub in_clone: bool,
}

/// The first 8 characters of every running conversation, without the session that this restart ends (`ending_pid`). None when a session in the clone has no readable id: then nothing can be said of the clone, and nothing is deleted.
pub fn running_ids(seen: &[Seen], ending_pid: i64) -> Option<HashSet<String>> {
    let mut ids = HashSet::new();
    for one in seen.iter().filter(|one| one.pid != ending_pid) {
        match &one.session_id {
            Some(id) => {
                ids.insert(id.chars().take(8).collect::<String>().to_lowercase());
            }
            None if one.in_clone => return None,
            None => {}
        }
    }
    Some(ids)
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
    pub rows: Vec<(AgentSessionRow, bool)>,
    pub gap: Option<Gap>,
}

impl Reading {
    pub fn seen(&self) -> Vec<Seen> {
        self.rows
            .iter()
            .map(|(row, inside)| Seen {
                pid: i64::from(row.pid),
                in_clone: *inside,
                session_id: row.session_id.clone(),
            })
            .collect()
    }
}

/// The sessions on the machine now, read from the same place `harness sessions` reads. The paths are compared after their links are resolved. The session that a restart ends (`ending_pid`) needs no record.
pub fn read_now(clone: &Path, ending_pid: i64) -> Reading {
    let records = crate::host_homes::from_env().claude.map(|home| home.join("sessions"));
    let unlisted = records.as_ref().and_then(|dir| match std::fs::read_dir(dir) {
        Err(why) if why.kind() != ErrorKind::NotFound => Some(why.to_string()),
        _ => None,
    });
    let mut reader = SessionsReader::from_env();
    let rows = reader.read(crate::clock::now_ms(), std::process::id());
    let facts = Facts {
        records,
        unlisted,
        ps_failed: reader.ps_failed(),
        unrecorded: rows
            .iter()
            .filter(|row| row.unrecorded && i64::from(row.pid) != ending_pid)
            .map(|row| row.pid)
            .collect(),
        identified: rows.iter().filter(|row| row.session_id.is_some()).count(),
    };
    Reading {
        rows: crate::watch::io::sessions::in_clone::mark(rows, clone, &crate::watch::io::sessions::in_clone::real),
        gap: gap(&facts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(pid: i64, id: Option<&str>, in_clone: bool) -> Seen {
        Seen {
            pid,
            session_id: id.map(str::to_string),
            in_clone,
        }
    }

    #[test]
    fn a_name_is_alive_when_a_running_conversation_starts_with_it_and_ended_when_none_does() {
        let ids = running_ids(
            &[
                seen(10, Some("aaaaaaaa-0000-4000-8000-000000000000"), true),
                seen(11, Some("BBBBBBBB-1111"), false),
            ],
            -1,
        )
        .unwrap();
        // Failing: a name that no running conversation has (a conversation that is over, or one before a `/clear`). Passing: the id of a running one, whatever the case and wherever it runs.
        assert_eq!(owner_of(&ids, "cccccccc"), Owner::Ended);
        assert_eq!(owner_of(&ids, "aaaaaaaa"), Owner::Alive);
        assert_eq!(owner_of(&ids, "bbbbbbbb"), Owner::Alive);
    }

    #[test]
    fn after_a_clear_the_directory_of_the_old_conversation_goes_and_that_of_the_new_one_stays() {
        // The process lives on and its conversation id changes: the reading before and the reading after, for the same pid. Failing: the directory of the id from before. Passing: the one of the id from after.
        let before = running_ids(&[seen(10, Some("5ad8ba6d-26fd-4898-a688-897a23c6e594"), true)], -1).unwrap();
        let after = running_ids(&[seen(10, Some("1ff2242e-f9c5-417c-84e7-05b589b78c22"), true)], -1).unwrap();
        assert_eq!(owner_of(&before, "5ad8ba6d"), Owner::Alive);
        assert_eq!(owner_of(&after, "5ad8ba6d"), Owner::Ended);
        assert_eq!(owner_of(&after, "1ff2242e"), Owner::Alive);
    }

    #[test]
    fn the_session_that_the_restart_ends_does_not_keep_its_directories() {
        let rows = [seen(10, Some("aaaaaaaa-1"), true), seen(12, Some("dddddddd-1"), true)];
        let ids = running_ids(&rows, 10).unwrap();
        assert_eq!(owner_of(&ids, "aaaaaaaa"), Owner::Ended, "the ending one");
        assert_eq!(owner_of(&ids, "dddddddd"), Owner::Alive, "another one in the clone");
    }

    #[test]
    fn a_session_in_the_clone_with_no_readable_id_stops_everything_and_one_elsewhere_does_not() {
        // Failing: a session in the clone whose id cannot be read, since its directories cannot be told. Passing: one elsewhere, and the one that is being ended.
        assert_eq!(running_ids(&[seen(10, None, true)], -1), None);
        assert!(running_ids(&[seen(10, None, false)], -1).is_some());
        assert!(running_ids(&[seen(10, None, true)], 10).is_some());
    }
}
