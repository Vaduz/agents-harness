//! The log, `messages.jsonl`: one JSON object per line, appended under a lock, and trimmed to the newest lines.
//!
//! The log lives beside the messages and not in a clone's event log, because a message crosses clones: writing into another clone's log would write into another clone's working tree, and writing into
//! the sender's only would leave the record on one side (→ docs/decisions/message.md#置き場は-xdg_state_home-の下の-messages-と-tmpdir-の下の送り箱に分ける).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::lock;
use super::store::write_private;
use crate::iso;
use crate::message::core::record::Event;
use crate::message::core::tune::LOCK_WAIT;
use crate::msg;

/// The log in one directory.
#[derive(Clone, Debug)]
pub struct Log {
    path: PathBuf,
    lock: PathBuf,
}

impl Log {
    /// The log in `dir` (the store directory).
    pub fn in_dir(dir: &Path) -> Log {
        Log {
            path: dir.join("messages.jsonl"),
            lock: dir.join("locks").join("log.lock"),
        }
    }

    /// Appends one line, then trims the log to its newest `max_lines` lines when it has grown past that. The reason if it could not be done.
    pub fn append(&self, event: &Event, at_ms: i64, max_lines: usize) -> Result<(), String> {
        let _held = lock::acquire(&self.lock, LOCK_WAIT)?;
        let line = format!("{}\n", event.to_json(&iso::format(at_ms)));
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&self.path)
            .map_err(|err| {
                msg!(
                    "message.log_open",
                    "記録 {path} を開けない: {err}",
                    path = self.path.display(),
                    err = err
                )
            })?;
        file.write_all(line.as_bytes()).map_err(|err| {
            msg!(
                "message.log_write",
                "記録 {path} に書けない: {err}",
                path = self.path.display(),
                err = err
            )
        })?;
        drop(file);
        self.trim(max_lines)
    }

    /// Keeps the newest `max_lines` lines. Counting needs the whole file, so a file smaller than `max_lines` bytes is not even read: it cannot hold more lines than bytes.
    fn trim(&self, max_lines: usize) -> Result<(), String> {
        let small = fs::metadata(&self.path).is_ok_and(|meta| meta.len() < max_lines as u64);
        if small {
            return Ok(());
        }
        let Ok(text) = fs::read_to_string(&self.path) else {
            return Ok(());
        };
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() <= max_lines {
            return Ok(());
        }
        let kept = lines[lines.len() - max_lines..].join("\n") + "\n";
        write_private(&self.path, kept.as_bytes())
    }

    /// The lines now, oldest first. For the decision tables: no command reads the log.
    #[cfg(test)]
    pub fn lines(&self) -> Vec<String> {
        fs::read_to_string(&self.path).map_or_default(|text| text.lines().map(str::to_string).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::record::check_record;
    use crate::tempdir::TempDir;
    use std::os::unix::fs::PermissionsExt;

    fn setup() -> (TempDir, Log) {
        let scratch = TempDir::new("message-log-").unwrap();
        fs::create_dir(scratch.path.join("locks")).unwrap();
        let log = Log::in_dir(&scratch.path);
        (scratch, log)
    }

    #[test]
    fn lines_are_appended_in_order_as_valid_records_with_mode_0600() {
        let (scratch, log) = setup();
        for index in 0..3 {
            log.append(
                &Event::Read {
                    id: format!("m-{index}-00000000"),
                },
                1_000 * index,
                100,
            )
            .unwrap();
        }
        let lines = log.lines();
        assert_eq!(lines.len(), 3);
        for (index, line) in lines.iter().enumerate() {
            let json: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(check_record(&json), Ok(()));
            assert_eq!(json["id"], format!("m-{index}-00000000"));
        }
        let mode = fs::metadata(scratch.path.join("messages.jsonl"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn the_log_is_trimmed_to_the_newest_lines_once_it_passes_the_limit() {
        let (_scratch, log) = setup();
        for index in 0..30 {
            log.append(
                &Event::Read {
                    id: format!("m-{index:x}-00000000"),
                },
                0,
                5,
            )
            .unwrap();
        }
        let lines = log.lines();
        assert_eq!(lines.len(), 5, "{lines:?}");
        assert!(
            lines[4].contains("m-1d-00000000") && lines[0].contains("m-19-00000000"),
            "{lines:?}"
        );
        // At the limit nothing is dropped.
        let (_scratch, log) = setup();
        for index in 0..5 {
            log.append(
                &Event::Read {
                    id: format!("m-{index}-00000000"),
                },
                0,
                5,
            )
            .unwrap();
        }
        assert_eq!(log.lines().len(), 5);
    }
}
