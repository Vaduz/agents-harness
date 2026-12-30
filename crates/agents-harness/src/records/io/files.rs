//! The records on disk as one set: the tasks log, the saved conversations and the schedule log, under a key or set aside.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::message::io::dirs::Dirs;
use crate::recall::io::store::{entries, head_of};
use crate::tasks::core::event::{Kind, parse_lines};
use crate::worker_clone::repo_key;

/// The directories of the three kinds, by the name each has under the state directory and in a set-aside set.
pub const KINDS: [&str; 3] = ["tasks", "recall", "schedule"];

/// The name of the log in the directory of the tasks and of the schedule.
pub const LOG: &str = "events.jsonl";

/// The file beside a tasks log that remembers the Organizer's clone.
pub const ROOT: &str = "root";

/// Where one set of records is.
#[derive(Clone, Debug)]
pub struct Set {
    pub tasks: PathBuf,
    pub recall: PathBuf,
    pub schedule: PathBuf,
}

/// How much a set holds: lines of the tasks log, saved conversations, lines of the schedule log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub tasks: usize,
    pub sessions: usize,
    pub schedule: usize,
}

impl Counts {
    pub fn is_empty(self) -> bool {
        self == Counts::default()
    }
}

/// The set under the key `key`.
pub fn under(dirs: &Dirs, key: &str) -> Set {
    let [tasks, recall, schedule] = KINDS.map(|kind| dirs.beside(kind).join(key));
    Set {
        tasks,
        recall,
        schedule,
    }
}

/// The set in the directory `dir`, which holds one directory per kind.
pub fn within(dir: &Path) -> Set {
    let [tasks, recall, schedule] = KINDS.map(|kind| dir.join(kind));
    Set {
        tasks,
        recall,
        schedule,
    }
}

pub fn log_text(dir: &Path) -> String {
    fs::read(dir.join(LOG)).map_or_default(|bytes| String::from_utf8_lossy(&bytes).to_string())
}

fn lines_of(dir: &Path) -> usize {
    log_text(dir).lines().filter(|line| !line.is_empty()).count()
}

impl Set {
    pub fn counts(&self) -> Counts {
        Counts {
            tasks: lines_of(&self.tasks),
            sessions: entries(&self.recall).len(),
            schedule: lines_of(&self.schedule),
        }
    }

    /// The conversations (`claude-<id>`, `codex-<id>`) the records name: the saved ones, and those the tasks log holds.
    pub fn conversations(&self) -> BTreeSet<String> {
        let mut found: BTreeSet<String> = entries(&self.recall)
            .into_iter()
            .filter_map(|entry| entry.name.strip_suffix(".jsonl").map(str::to_string))
            .collect();
        for event in parse_lines(&log_text(&self.tasks)).0 {
            found.extend(event.by.session);
            if let Kind::Assigned {
                session: Some(session), ..
            } = event.kind
            {
                found.insert(session);
            }
        }
        found
    }

    /// The Organizer's clone the records of the key `key` name: what the tasks log remembers, else the clone of a saved conversation that the key was made of.
    pub fn recorded_root(&self, key: &str) -> Option<String> {
        let remembered = fs::read_to_string(self.tasks.join(ROOT))
            .ok()
            .map(|text| text.trim().to_string())
            .filter(|text| Path::new(text).is_absolute());
        remembered.or_else(|| {
            entries(&self.recall)
                .iter()
                .filter_map(|entry| head_of(&entry.path))
                .map(|head| head.clone)
                .find(|clone| repo_key(Path::new(clone)) == key)
        })
    }
}

/// The names of the directories of records of any kind under the state directory, keys or not.
pub fn names(dirs: &Dirs) -> BTreeSet<String> {
    KINDS
        .iter()
        .flat_map(|kind| {
            fs::read_dir(dirs.beside(kind))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().to_string())
        })
        .collect()
}
