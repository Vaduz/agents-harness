//! One Worker in a cloud session recorded on this machine, with its task. Only what this machine knows: whether the session is busy, its model and what it uses are not here, and neither are its id and its address.

use serde_json::{Value, json};

use crate::tasks::core::state::Phase;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudWorkerRow {
    /// `cloud-<number>`, which is unique within a repository only.
    pub name: String,
    /// The directory name of the Organizer's clone.
    pub repo: String,
    pub task: CloudTask,
}

/// The task a cloud Worker has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudTask {
    /// The tasks are not read (`[watch] tasks = false`).
    Unread,
    /// None, or only a finished one.
    Free,
    /// One that is not done.
    Held {
        issue: String,
        phase: Phase,
        /// The pull request, once a report has given it.
        pr: Option<u64>,
        /// When the phase began. None for a time in the log that cannot be read.
        since_ms: Option<i64>,
    },
}

/// The whole seconds since `since_ms`, 0 for a time ahead of the clock.
pub fn phase_seconds(since_ms: Option<i64>, now_ms: i64) -> Option<u64> {
    since_ms.map(|since| u64::try_from((now_ms - since) / 1_000).unwrap_or(0))
}

impl CloudTask {
    /// The task without its time: what a change of is worth a new panel.
    pub fn timeless(&self) -> CloudTask {
        let mut task = self.clone();
        if let CloudTask::Held { since_ms, .. } = &mut task {
            *since_ms = None;
        }
        task
    }
}

impl CloudWorkerRow {
    /// `task` is left out when the tasks are not read, and is null when there is none.
    pub fn to_json(&self, now_ms: i64) -> Value {
        let mut json = json!({ "name": self.name, "repo": self.repo });
        match &self.task {
            CloudTask::Unread => {}
            CloudTask::Free => json["task"] = Value::Null,
            CloudTask::Held {
                issue,
                phase,
                pr,
                since_ms,
            } => {
                json["task"] = json!({
                    "issue": issue,
                    "phase": phase.as_str(),
                    "pr": pr,
                    "sinceMs": since_ms,
                    "phaseSeconds": phase_seconds(*since_ms, now_ms),
                });
            }
        }
        json
    }
}
