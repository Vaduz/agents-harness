//! The records on disk as one set: the tasks log, the saved conversations, the schedule log and the cloud Workers, under a key or set aside. The records of a cloud Worker are counted and moved by the names of
//! their files. Only the clash check of `adopt` reads one, to compare the session it names; no id or address of a session is printed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::message::io::dirs::Dirs;
use crate::message::io::store::write_private;
use crate::recall::io::store::{entries, head_of};
use crate::records::io::clone_id;
use crate::tasks::core::cloud::{is_cloud, number_of};
use crate::tasks::core::event::{Kind, parse_lines};
use crate::worker_clone::repo_key;

/// The directory of the records of cloud Workers.
pub const CLOUD: &str = "cloud-workers";

/// The directories of the four kinds, by the name each has under the state directory and in a set-aside set.
pub const KINDS: [&str; 4] = ["tasks", "recall", "schedule", CLOUD];

/// The name of the log in the directory of the tasks and of the schedule.
pub const LOG: &str = "events.jsonl";

/// The file beside a tasks log, and beside the records of cloud Workers, that remembers the Organizer's clone.
pub const ROOT: &str = "root";

/// The file beside the records of cloud Workers that holds the id of that clone: the watch leaves out the records where the clone at the path has another id.
pub const CLONE_ID: &str = "clone-id";

/// The name of the cloud Worker a file of its records stands for, if it is one.
pub fn cloud_name(file: &str) -> Option<&str> {
    file.strip_suffix(".json").filter(|name| is_cloud(name))
}

/// The file names of the records of cloud Workers in `dir`, in the order of the numbers.
pub fn cloud_files(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|file| cloud_name(file).is_some())
        .collect();
    found.sort_by_key(|file| cloud_name(file).and_then(number_of));
    found
}

/// The session a record of a cloud Worker names, to compare two records. It is printed nowhere.
fn session_of(path: &Path) -> Option<String> {
    let value: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    Some(value.get("session")?.as_str()?.to_string())
}

/// The names both directories have a record of, for different sessions. Records whose session cannot be told are compared whole.
pub fn cloud_clashes(here: &Path, there: &Path) -> Vec<String> {
    cloud_files(there)
        .into_iter()
        .filter(|file| {
            let (mine, theirs) = (here.join(file), there.join(file));
            mine.exists()
                && match (session_of(&mine), session_of(&theirs)) {
                    (Some(mine), Some(theirs)) => mine != theirs,
                    _ => fs::read(mine).ok() != fs::read(theirs).ok(),
                }
        })
        .filter_map(|file| cloud_name(&file).map(str::to_string))
        .collect()
}

/// Writes beside the records of cloud Workers in `dir` that they are those of the Organizer's clone at `root`, and its id where it has one.
pub fn remember_cloud(dir: &Path, root: &Path) -> Result<(), String> {
    write_private(&dir.join(ROOT), root.to_string_lossy().as_bytes())?;
    match clone_id::read(root) {
        Some(id) => write_private(&dir.join(CLONE_ID), id.as_bytes()),
        None => Ok(()),
    }
}

/// Where one set of records is.
#[derive(Clone, Debug)]
pub struct Set {
    pub tasks: PathBuf,
    pub recall: PathBuf,
    pub schedule: PathBuf,
    pub cloud: PathBuf,
}

/// How much a set holds: lines of the tasks log, saved conversations, lines of the schedule log, cloud Workers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub tasks: usize,
    pub sessions: usize,
    pub schedule: usize,
    pub cloud: usize,
}

impl Counts {
    pub fn is_empty(self) -> bool {
        self == Counts::default()
    }
}

/// The set under the key `key`.
pub fn under(dirs: &Dirs, key: &str) -> Set {
    let [tasks, recall, schedule, cloud] = KINDS.map(|kind| dirs.beside(kind).join(key));
    Set {
        tasks,
        recall,
        schedule,
        cloud,
    }
}

/// The set in the directory `dir`, which holds one directory per kind.
pub fn within(dir: &Path) -> Set {
    let [tasks, recall, schedule, cloud] = KINDS.map(|kind| dir.join(kind));
    Set {
        tasks,
        recall,
        schedule,
        cloud,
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
            cloud: cloud_files(&self.cloud).len(),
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

    /// The Organizer's clone the records of the key `key` name: what the tasks log or the records of cloud Workers remember, else the clone of a saved conversation that the key was made of.
    pub fn recorded_root(&self, key: &str) -> Option<String> {
        let remembered = [&self.tasks, &self.cloud].into_iter().find_map(|dir| {
            let text = fs::read_to_string(dir.join(ROOT)).ok()?.trim().to_string();
            Path::new(&text).is_absolute().then_some(text)
        });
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
