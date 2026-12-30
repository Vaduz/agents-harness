//! Where `workers open` reads from: the task log (the task and the conversations it holds) and the conversations of the clone that can be continued.

use std::path::{Path, PathBuf};

use crate::clone_place::here_of;
use crate::msg;
use crate::records::io::others::{Others, others};
use crate::tasks::core::event::Kind;
use crate::tasks::core::state::fold;
use crate::tasks::io::store::TaskLog;
use crate::watch::core::sessions::claude::AgentSessionRecord;
use crate::watch::io::processes::PsReader;
use crate::watch::io::sessions::claude::{live_flags, read_session_records, transcript_file, transcripts_of};

use super::previous::{Candidate, candidates, choose, logged_ids};

/// The task of the clone as the log says (the Issue and the phase) and the conversation ids it holds, from the assignment and the last report. Reads only.
pub(super) fn task_of(clone: &Path) -> (String, Vec<String>) {
    let none = msg!("workers.open_no_task", "終了していない担当は無い");
    let Ok(dirs) = crate::message::io::dirs::current() else {
        return (none, Vec::new());
    };
    let here = here_of(clone);
    if !crate::records::io::access::usable(&dirs, &here.organizer_root) {
        return (none, Vec::new());
    }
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

/// What the records say of the conversations of the repository of the clone at `clone`.
pub(super) fn others_of(clone: &Path) -> Others {
    crate::message::io::dirs::current().map_or_default(|dirs| others(&dirs, &here_of(clone).organizer_root))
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
                "clone {clone} で、生きているセッション（pid {pid}）が動いているので、開かない",
                clone = clone_text,
                pid = record.pid
            )),
            None => Ok(()),
        }
    }

    /// The candidates of the clone and the conversation to open: the transcripts of the clone's project directory, newest first (`given` names one). Where another repository used the path (`others`), only a
    /// conversation this repository's records name is chosen without being given.
    pub(super) fn resume_choice(
        &self,
        clone_text: &str,
        given: Option<&str>,
        others: &Others,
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
        let own: Vec<Candidate> = found
            .iter()
            .filter(|candidate| !others.had || others.own.contains(&format!("claude-{}", candidate.id)))
            .cloned()
            .collect();
        if given.is_none() && own.is_empty() && !found.is_empty() {
            return Err(msg!(
                "workers.open_reused_path",
                "clone {clone} のパスは、前に別のリポジトリが使っていた。このリポジトリの記録にある会話が候補に無いので、会話を自動では選ばない。--resume <会話の id> で指定するか、--new で開く。候補（新しい順）: {ids}",
                clone = clone_text,
                ids = found
                    .iter()
                    .take(10)
                    .map(|candidate| {
                        if others.theirs.contains(&format!("claude-{}", candidate.id)) {
                            msg!(
                                "workers.open_theirs_id",
                                "{id}（このパスを使っていた別のリポジトリの会話）",
                                id = candidate.id
                            )
                        } else {
                            candidate.id.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let chosen = choose(
            if given.is_none() { &own } else { &found },
            given,
            &has,
            &running,
            clone_text,
        )?;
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
        let chosen = |home: Option<PathBuf>| {
            known_in(home)
                .resume_choice("/w/repo", None, &Others::default())
                .map(|(_, id)| id)
        };
        assert_eq!(
            chosen(Some(replaced)).as_deref(),
            Ok("0a1b2c3d-0000-4000-8000-000000000001")
        );
        assert!(chosen(Some(default)).is_err());
        assert!(chosen(None).is_err());
    }

    #[test]
    fn a_path_another_repository_used_opens_only_a_conversation_of_its_own_without_an_id() {
        let scratch = TempDir::new("workers-open-source-").unwrap();
        let home = scratch.path.join("claude");
        std::fs::create_dir_all(home.join("projects/-w-repo")).unwrap();
        let id = "0a1b2c3d-0000-4000-8000-000000000001";
        std::fs::write(home.join(format!("projects/-w-repo/{id}.jsonl")), "{}\n").unwrap();
        let chosen = |given: Option<&str>, others: &Others| {
            known_in(Some(home.clone()))
                .resume_choice("/w/repo", given, others)
                .map(|(_, id)| id)
        };
        let mut others = Others {
            had: true,
            ..Others::default()
        };
        others.theirs.insert(format!("claude-{id}"));
        // Failing: the only candidate is not this repository's. Passing: it is given by hand, or this repository's records name it, or no other repository used the path.
        assert!(chosen(None, &others).unwrap_err().contains(id));
        assert_eq!(chosen(Some(id), &others).as_deref(), Ok(id));
        others.own.insert(format!("claude-{id}"));
        assert_eq!(chosen(None, &others).as_deref(), Ok(id));
        assert_eq!(chosen(None, &Others::default()).as_deref(), Ok(id));
    }
}
