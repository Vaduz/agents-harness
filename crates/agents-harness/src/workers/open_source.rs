//! Where `workers open` reads from: the task log (the task and the conversations it holds) and the conversations of the clone that can be continued.

use std::path::{Path, PathBuf};

use crate::clone_place::here_of;
use crate::msg;
use crate::tasks::core::event::Kind;
use crate::tasks::core::state::fold;
use crate::tasks::io::store::TaskLog;
use crate::watch::core::sessions::claude::AgentSessionRecord;
use crate::watch::io::processes::PsReader;
use crate::watch::io::sessions::claude::{live_flags, read_session_records, transcript_file, transcripts_of};

use super::previous::{Candidate, candidates, choose, logged_ids};

/// The task of the clone as the log says (the Issue and the phase) and the conversation ids it holds, from the assignment and the last report. Reads only.
pub(super) fn task_of(clone: &Path) -> (String, Vec<String>) {
    let none = msg!("workers.open_no_task", "終わっていない担当は無い");
    let Ok(dirs) = crate::message::io::dirs::current() else {
        return (none, Vec::new());
    };
    let here = here_of(clone);
    let (events, _) = TaskLog::of(&dirs, &here.repo).read();
    let reported = events
        .iter()
        .rev()
        .find(|event| event.clone == here.name && matches!(event.kind, Kind::Reported { .. }))
        .and_then(|event| event.by.session.clone());
    let tasks = fold(&events);
    match tasks
        .get(&here.name)
        .filter(|task| task.phase != crate::tasks::core::state::Phase::Done)
    {
        Some(task) => (
            msg!(
                "workers.open_task",
                "Issue {issue}（{phase}）",
                issue = task.issue,
                phase = task.phase.label()
            ),
            logged_ids(task.session.as_deref(), reported.as_deref()),
        ),
        None => (none, logged_ids(None, reported.as_deref())),
    }
}

/// The session records and which of them are running. Read once, for the stop and for the candidates.
pub(super) struct Known {
    home: Option<PathBuf>,
    records: Vec<AgentSessionRecord>,
    live: Vec<bool>,
}

pub(super) fn known() -> Known {
    known_in(crate::host_homes::from_env().claude)
}

/// The same for the Claude home that is given (None: no home can be named, so there are no records).
fn known_in(home: Option<PathBuf>) -> Known {
    let records = home
        .as_ref()
        .map_or_default(|home| read_session_records(&home.join("sessions")));
    let snapshot = PsReader::new().snapshot();
    let live = live_flags(&records, &snapshot.procs, snapshot.error.is_some());
    Known { home, records, live }
}

impl Known {
    /// The reason to stop when a live session runs in the clone, for both `--resume` and `--new`: a second agent must not work on the same tree. The cwd must be the clone itself
    /// (a session started in a sub-directory, or through a symbolic link, is not seen: the record holds the cwd as the CLI wrote it).
    pub(super) fn stop_if_live(&self, clone_text: &str) -> Result<(), String> {
        match self
            .records
            .iter()
            .zip(&self.live)
            .find(|(record, live)| **live && record.cwd.trim_end_matches('/') == clone_text)
        {
            Some((record, _)) => Err(msg!(
                "workers.open_live",
                "clone {clone} で、生きているセッション（pid {pid}）が動いている。開かずに止める",
                clone = clone_text,
                pid = record.pid
            )),
            None => Ok(()),
        }
    }

    /// The candidates of the clone and the conversation to open: the transcripts of the clone's project directory, newest first (`given` names one).
    pub(super) fn resume_choice(
        &self,
        clone_text: &str,
        given: Option<&str>,
    ) -> Result<(Vec<Candidate>, String), String> {
        let has = |id: &str| {
            self.home
                .as_deref()
                .is_some_and(|home| transcript_file(home, clone_text, id).is_some())
        };
        let transcripts = self
            .home
            .as_deref()
            .map_or_default(|home| transcripts_of(home, clone_text));
        let found = candidates(&transcripts, &self.records, &self.live);
        let running: Vec<String> = self
            .records
            .iter()
            .zip(&self.live)
            .filter(|(_, live)| **live)
            .map(|(record, _)| record.session_id.clone())
            .collect();
        let chosen = choose(&found, given, &has, &running, clone_text)?;
        Ok((found, chosen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn the_conversations_of_a_clone_are_read_in_the_claude_home_that_is_given() {
        // The only transcript of the clone is in the replaced home. Passing example: that home gives the candidate and it is the one chosen. Failing example (before the one rule): the `.claude` under `HOME`, which holds
        // none, was read and `--resume` stopped for want of a record. A home that cannot be named has none either.
        let scratch = TempDir::new("workers-open-source-").unwrap();
        let replaced = scratch.path.join("replaced");
        let default = scratch.path.join(".claude");
        std::fs::create_dir_all(&default).unwrap();
        std::fs::create_dir_all(replaced.join("projects/-w-repo")).unwrap();
        std::fs::write(
            replaced.join("projects/-w-repo/0a1b2c3d-0000-4000-8000-000000000001.jsonl"),
            "{}\n",
        )
        .unwrap();
        let chosen = |home: Option<PathBuf>| known_in(home).resume_choice("/w/repo", None).map(|(_, id)| id);
        assert_eq!(
            chosen(Some(replaced)).as_deref(),
            Ok("0a1b2c3d-0000-4000-8000-000000000001")
        );
        assert!(chosen(Some(default)).is_err());
        assert!(chosen(None).is_err());
    }
}
