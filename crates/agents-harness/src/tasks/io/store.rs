//! The tasks log on disk: `<state>/agents-harness/tasks/<repo>/events.jsonl`, in the form of `crate::repo_log` (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::message::io::dirs::Dirs;
use crate::message::io::store::write_private;
use crate::msg;
use crate::repo_log::{self, LogLine, RepoLog};
use crate::tasks::core::event::{Event, parse_lines};
use crate::tasks::core::state::{Task, fold_into};

/// The log of one repository.
pub type TaskLog = RepoLog<Event>;

/// The log, with its lock held.
pub type Held<'a> = repo_log::Held<'a, Event>;

impl LogLine for Event {
    const DIR: &'static str = "tasks";
    type State = BTreeMap<String, Task>;

    fn parse(text: &str) -> (Vec<Event>, usize) {
        parse_lines(text)
    }

    fn fold_into(state: &mut Self::State, lines: &[Event]) {
        fold_into(state, lines);
    }

    fn encode(&self) -> String {
        self.to_json().to_string()
    }

    fn open_failed(path: &Path, err: &std::io::Error) -> String {
        msg!(
            "tasks.log_open",
            "担当の記録 {path} を開けない: {err}",
            path = path.display(),
            err = err
        )
    }

    fn write_failed(path: &Path, err: &std::io::Error) -> String {
        msg!(
            "tasks.log_write",
            "担当の記録 {path} に書けない: {err}",
            path = path.display(),
            err = err
        )
    }
}

/// The directory of the tasks of every repository: beside the messages, outside any clone.
pub fn tasks_root(dirs: &Dirs) -> PathBuf {
    repo_log::root::<Event>(dirs)
}

/// Every repository that has a log, with the Organizer's clone it remembered: (the key, the clone, the log). A repository whose `root` cannot be read is left out.
pub fn repos(dirs: &Dirs) -> Vec<(String, PathBuf, TaskLog)> {
    let Ok(entries) = fs::read_dir(tasks_root(dirs)) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf, TaskLog)> = entries
        .flatten()
        .filter_map(|entry| {
            let root = fs::read_to_string(entry.path().join("root")).ok()?;
            let root = PathBuf::from(root.trim());
            root.is_absolute().then(|| {
                (
                    entry.file_name().to_string_lossy().to_string(),
                    root,
                    TaskLog::at(&entry.path()),
                )
            })
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

impl Held<'_> {
    /// Remembers the Organizer's clone of this repository in `root` beside the log, so that the watch, which sees the whole machine, can find the repository's Organizer from the log alone.
    pub fn remember(&self, organizer_root: &Path) -> Result<(), String> {
        let path = self.dir().join("root");
        if fs::read_to_string(&path).is_ok_and(|text| text.trim() == organizer_root.to_string_lossy()) {
            return Ok(());
        }
        write_private(&path, organizer_root.to_string_lossy().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::event::{Kind, sample};
    use crate::tempdir::TempDir;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_log_that_does_not_exist_reads_empty_and_is_not_made_by_reading() {
        let scratch = TempDir::new("tasks-store-").unwrap();
        let dir = scratch.path.join("tasks/repo-1");
        let log = TaskLog::at(&dir);
        assert_eq!(log.read(), (Vec::new(), 0));
        assert!(!dir.exists(), "a read made a directory");
    }

    #[test]
    fn lines_are_appended_in_order_under_private_modes_and_a_bad_line_is_counted() {
        let scratch = TempDir::new("tasks-store-").unwrap();
        let dir = scratch.path.join("tasks/repo-1");
        let log = TaskLog::at(&dir);
        let held = log.hold().unwrap();
        held.append(&sample(Kind::Accepted)).unwrap();
        held.append(&sample(Kind::Withdrawn { reason: None })).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join("events.jsonl"))), (0o700, 0o600));
        let (events, skipped) = held.read();
        assert_eq!(
            events.iter().map(|event| event.kind.name()).collect::<Vec<_>>(),
            ["accepted", "withdrawn"]
        );
        assert_eq!(skipped, 0);
        drop(held);
        fs::OpenOptions::new()
            .append(true)
            .open(dir.join("events.jsonl"))
            .unwrap()
            .write_all(b"garbage\n")
            .unwrap();
        assert_eq!(log.read().1, 1);
    }
}
