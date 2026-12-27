//! The events log on disk: `<state>/agents-harness/events/<YYYY>-<MM>.jsonl`, appended by one writer at a time, read by `harness stats` (→ docs/decisions/events.md#watch-は構造を持つイベントの記録を-clone-の外に月ごとのファイルで書く).
//!
//! The machine's watches all see the whole machine, so two of them would write the same change twice. The one that holds the writer lock (`writer.lock` in the directory, taken without waiting) writes; another one tries again
//! at each sample and takes over when the holder is gone (the lock goes with the process, however it ends). A write that fails is given up on in silence, as the screen log's is: the watch must not stop for it.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::events::core::months::{self, expired};
use crate::events::core::record::{Record, parse_lines};
use crate::message::io::dirs::{Dirs, ensure_private};
use crate::message::io::lock::{self, Lock};

/// The directory of the events log: beside the messages and the tasks, outside any clone.
pub fn events_root(dirs: &Dirs) -> PathBuf {
    dirs.beside("events")
}

const LOCK_FILE: &str = "writer.lock";

/// The place of the one writer. It holds the lock for as long as it lives.
pub struct Writer {
    dir: PathBuf,
    _lock: Lock,
}

impl Writer {
    /// Takes the place, creating the directory (readable by the owner only) when it is missing. Ok(None) when another process holds it; Err when the directory cannot be used.
    pub fn take(dir: &Path) -> Result<Option<Writer>, String> {
        ensure_private(dir)?;
        match lock::acquire(&dir.join(LOCK_FILE), Duration::ZERO) {
            Ok(lock) => Ok(Some(Writer {
                dir: dir.to_path_buf(),
                _lock: lock,
            })),
            // The only failure that is not "someone else has it" is one that cannot be told from it here, and the next sample tries again.
            Err(_) => Ok(None),
        }
    }

    /// Appends the lines, each to the file of its month. Whatever cannot be written is given up on.
    pub fn append(&self, records: &[Record]) {
        let mut by_file: Vec<(String, String)> = Vec::new();
        for record in records {
            let name = months::file_name(record.at_ms);
            let line = format!("{}\n", record.encode());
            match by_file.iter_mut().find(|(known, _)| *known == name) {
                Some((_, text)) => text.push_str(&line),
                None => by_file.push((name, line)),
            }
        }
        for (name, text) in by_file {
            // One write of the whole text, so that a reader never sees half a line from this call.
            let _ = OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(self.dir.join(name))
                .and_then(|mut file| file.write_all(text.as_bytes()));
        }
    }

    /// Deletes the month files that are past their time to live and returns their names (the ones that were deleted).
    pub fn prune(&self, now_ms: i64, keep_days: u64) -> Vec<String> {
        let names = month_files(&self.dir);
        expired(&names, now_ms, keep_days)
            .into_iter()
            .filter(|name| fs::remove_file(self.dir.join(name)).is_ok())
            .collect()
    }
}

/// The names of the month files in the directory, oldest first. Nothing when it cannot be read.
pub fn month_files(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| months::month_of(name).is_some())
        .collect();
    names.sort();
    names
}

/// What a reader got from the directory.
#[derive(Debug, Default)]
pub struct Log {
    /// The lines, in the order of their times (a line from another watch's writer is merged by time).
    pub records: Vec<Record>,
    /// How many lines could not be read.
    pub skipped: usize,
    /// When the log begins: the time of its first line. None when there is no line at all. Before it there is no record, which is not the same as a record of nothing happening.
    pub begins_ms: Option<i64>,
}

/// Reads the directory. `from_ms` and `to_ms` bound the files read by month (a month that does not touch the span is not opened), and the lines are not cut: the caller cuts them. A reader never creates anything.
pub fn read(dir: &Path, from_ms: Option<i64>, to_ms: Option<i64>) -> Log {
    let names = month_files(dir);
    let mut log = Log::default();
    if let Some(first) = names.first()
        && let Ok(text) = fs::read_to_string(dir.join(first))
    {
        log.begins_ms = parse_lines(&text).0.into_iter().map(|record| record.at_ms).min();
    }
    for name in &names {
        let Some(start) = months::month_start_ms(name) else {
            continue;
        };
        let end = months::month_end_ms_of(name).unwrap_or(i64::MAX);
        if from_ms.is_some_and(|from| end <= from) || to_ms.is_some_and(|to| start > to) {
            continue;
        }
        let Ok(text) = fs::read_to_string(dir.join(name)) else {
            continue;
        };
        let (mut records, skipped) = parse_lines(&text);
        log.skipped += skipped;
        log.records.append(&mut records);
    }
    log.records.sort_by_key(|record| record.at_ms);
    log
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::core::record::{Body, Lifecycle};
    use crate::iso;
    use crate::tempdir::TempDir;

    fn at(text: &str) -> i64 {
        iso::parse(text).unwrap()
    }

    fn alive(at_ms: i64) -> Record {
        Record {
            at_ms,
            body: Body::Alive,
        }
    }

    #[test]
    fn the_events_directory_is_beside_the_messages() {
        let dirs = crate::message::io::dirs::dirs_for("/s", "/h", "/t", 7).unwrap();
        assert_eq!(events_root(&dirs), PathBuf::from("/s/agents-harness/events"));
    }

    #[test]
    fn only_one_writer_holds_the_place_and_the_next_one_takes_it_when_the_holder_is_gone() {
        let scratch = TempDir::new("agents-harness-events-writer-").unwrap();
        let dir = scratch.path.join("events");
        let first = Writer::take(&dir).unwrap();
        assert!(first.is_some());
        // Failing example: a second watch cannot write while the first holds it.
        assert!(Writer::take(&dir).unwrap().is_none());
        drop(first);
        // Passing example: it takes over when the holder is gone. A child that another test has just forked may hold the descriptor for an instant before it execs, so it is tried for a moment.
        let taken = (0..100).any(|_| {
            Writer::take(&dir).unwrap().is_some() || {
                std::thread::sleep(std::time::Duration::from_millis(30));
                false
            }
        });
        assert!(taken);
    }

    #[test]
    fn the_directory_and_the_files_are_readable_by_the_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = TempDir::new("agents-harness-events-mode-").unwrap();
        let dir = scratch.path.join("events");
        let writer = Writer::take(&dir).unwrap().unwrap();
        writer.append(&[alive(at("2026-11-10T03:00:00Z"))]);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("2026-11.jsonl")), 0o600);
    }

    #[test]
    fn lines_go_to_the_file_of_their_month_and_are_read_back_in_time_order() {
        let scratch = TempDir::new("agents-harness-events-append-").unwrap();
        let dir = scratch.path.join("events");
        let writer = Writer::take(&dir).unwrap().unwrap();
        writer.append(&[alive(at("2026-12-01T00:00:00Z")), alive(at("2026-11-30T23:59:59Z"))]);
        writer.append(&[Record {
            at_ms: at("2026-11-01T00:00:00Z"),
            body: Body::Watch(Lifecycle::Started),
        }]);
        assert_eq!(month_files(&dir), ["2026-11.jsonl", "2026-12.jsonl"]);
        let log = read(&dir, None, None);
        assert_eq!(
            log.records.iter().map(|record| record.at_ms).collect::<Vec<_>>(),
            [
                at("2026-11-01T00:00:00Z"),
                at("2026-11-30T23:59:59Z"),
                at("2026-12-01T00:00:00Z")
            ]
        );
        assert_eq!(log.begins_ms, Some(at("2026-11-01T00:00:00Z")));
        assert_eq!(log.skipped, 0);
    }

    #[test]
    fn pruning_deletes_only_the_month_files_past_their_time_and_says_which() {
        let scratch = TempDir::new("agents-harness-events-prune-").unwrap();
        let dir = scratch.path.join("events");
        let writer = Writer::take(&dir).unwrap().unwrap();
        for month in ["2026-05", "2026-07", "2026-08", "2026-11"] {
            writer.append(&[alive(at(&format!("{month}-15T00:00:00Z")))]);
        }
        fs::write(dir.join("notes.txt"), "keep").unwrap();
        let gone = writer.prune(at("2026-11-10T00:00:00Z"), 90);
        // Failing example: a month wholly before the boundary is deleted.
        assert_eq!(gone, ["2026-05.jsonl", "2026-07.jsonl"]);
        // Passing example: the month holding the boundary (August) and later ones stay, and so does a file that is not a month file.
        assert_eq!(month_files(&dir), ["2026-08.jsonl", "2026-11.jsonl"]);
        assert!(dir.join("notes.txt").exists());
    }

    #[test]
    fn a_month_that_does_not_touch_the_span_is_not_read() {
        let scratch = TempDir::new("agents-harness-events-span-").unwrap();
        let dir = scratch.path.join("events");
        let writer = Writer::take(&dir).unwrap().unwrap();
        for month in ["2026-09", "2026-10", "2026-11"] {
            writer.append(&[alive(at(&format!("{month}-15T00:00:00Z")))]);
        }
        let log = read(&dir, Some(at("2026-10-10T00:00:00Z")), Some(at("2026-10-20T00:00:00Z")));
        assert_eq!(log.records.len(), 1);
        // The start of the log is still the first file's first line, whatever the span.
        assert_eq!(log.begins_ms, Some(at("2026-09-15T00:00:00Z")));
    }

    #[test]
    fn a_missing_directory_reads_as_an_empty_log_and_creates_nothing() {
        let scratch = TempDir::new("agents-harness-events-none-").unwrap();
        let dir = scratch.path.join("events");
        let log = read(&dir, None, None);
        assert!(log.records.is_empty() && log.begins_ms.is_none());
        assert!(!dir.exists());
    }
}
