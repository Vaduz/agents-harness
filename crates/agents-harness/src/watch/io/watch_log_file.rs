//! `watch.jsonl` on disk: append one event at a time, and replay at startup (the format is `crates/agents-harness/src/watch/core/watch_log.rs`).
//!
//! **A failure to write never stops the watcher.** The log exists to be read back later, and stopping the watch because of it would have the
//! priorities backwards. Failures are swallowed. Reading happens once, at startup, and that is when old lines are dropped so the file cannot grow
//! without bound: counting on every append would tie one tick of the watcher to the length of the log.
//!
//! The log directory is a parameter: it belongs to the repository being watched (`[watch] log_dir`), not to the executable.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::watch::core::types::event::WatchEvent;
use crate::watch::core::watch_log::{self, FILE_NAME, RESTORE_LIMIT, RESTORE_WITHIN_MS};

/// Appends one event. A failure to write is given up on silently.
pub fn append(log_dir: &Path, event: &WatchEvent) {
    let _ = try_append(log_dir, event);
}

fn try_append(log_dir: &Path, event: &WatchEvent) -> std::io::Result<()> {
    fs::create_dir_all(log_dir)?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_dir.join(FILE_NAME))?;
    // One write of the whole line, so that two watchers appending at once interleave by lines, not by bytes.
    file.write_all(format!("{}\n", watch_log::encode(event)).as_bytes())
}

/// Replays at startup, cutting the file down first if it has grown too long. An unreadable or missing file gives no events.
pub fn load(log_dir: &Path, now_ms: i64) -> Vec<WatchEvent> {
    let path = log_dir.join(FILE_NAME);
    let Ok(bytes) = fs::read(&path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    if let Some(kept) = watch_log::trimmed(&text) {
        // Reading and writing still work even if it cannot be cut.
        let _ = fs::write(&path, kept);
    }
    watch_log::decode_log(&text, now_ms, RESTORE_LIMIT, RESTORE_WITHIN_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::core::types::event::{Mark, Tone};
    use crate::watch::core::watch_log::MAX_LINES;

    fn event(at_ms: i64, text: &str) -> WatchEvent {
        WatchEvent {
            at_ms,
            mark: Mark::Watch,
            text: text.to_string(),
            tone: Some(Tone::Ok),
        }
    }

    #[test]
    fn append_creates_the_directory_and_load_replays_in_order() {
        let scratch = TempDir::new("agents-harness-watchlog-append-").unwrap();
        let dir = scratch.path.join("deep").join("log");
        let now = 1_760_580_123_456;
        append(&dir, &event(now - 2_000, "first"));
        append(&dir, &event(now - 1_000, "second"));
        let events = load(&dir, now);
        assert_eq!(
            events.iter().map(|event| event.text.as_str()).collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(events[0].tone, Some(Tone::Ok));
    }

    #[test]
    fn load_cuts_a_long_file_to_the_newest_lines_and_drops_a_half_written_one() {
        let scratch = TempDir::new("agents-harness-watchlog-trim-").unwrap();
        let dir = &scratch.path;
        let now = 1_760_580_123_456;
        let mut text = String::new();
        for number in 0..(MAX_LINES + 10) {
            text.push_str(&watch_log::encode(&event(now - 1_000, &format!("line {number}"))));
            text.push('\n');
        }
        text.push_str("{\"at\":\"2025-10-16T02:02:03.456Z\",\"mark\":\"wat");
        fs::write(dir.join(FILE_NAME), text).unwrap();
        let events = load(dir, now);
        assert_eq!(events.len(), RESTORE_LIMIT);
        assert_eq!(
            events.last().map(|event| event.text.clone()),
            Some(format!("line {}", MAX_LINES + 9))
        );
        let kept = fs::read_to_string(dir.join(FILE_NAME)).unwrap();
        assert_eq!(kept.lines().count(), MAX_LINES, "the file itself was cut");
    }

    #[test]
    fn a_log_that_cannot_be_written_or_read_never_fails_the_caller() {
        // The log directory is a file: neither appending nor reading can work, and neither panics nor errors out.
        let scratch = TempDir::new("agents-harness-watchlog-blocked-").unwrap();
        let dir = &scratch.path;
        let blocker = dir.join("not-a-directory");
        fs::write(&blocker, "x").unwrap();
        append(&blocker, &event(1, "lost"));
        assert!(load(&blocker, 2).is_empty());
        assert!(load(&dir.join("missing"), 2).is_empty());
    }
}
