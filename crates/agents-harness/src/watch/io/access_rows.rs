//! Following a dev server's log file. The files are the ones in a server's row (`log_files`).
//!
//! This holds the I/O and the memory of how far each file has been read; how a line is read is `crates/agents-harness/src/watch/core/access_log.rs`. **The reader attaches the time.** Neither the
//! lines a dev server writes nor the ones an application writes itself carry one, so a line that has newly appeared is stamped with when it was seen. There are
//! two modes, differing in how the time is attached:
//!
//! - **Catching up** (the first read after startup): there is no way to know when the backlog happened, so those rows carry no time. The **last row** is the
//!   exception: the file's mtime is exactly when it was written (`stamp_final_line`).
//! - **Following** (every read after that): a newly appeared row is stamped with now.
//!
//! The stamps are handed to the next watch through `<log_dir>/watch-access.json` (`{v: 1, files}`); without that, the panel's time column would go blank at every
//! restart. Carrying on is only allowed when it is **the same file, grown**: reusing a position after the file was recreated would mark unread lines as read, so the inode
//! and the size are checked and anything that does not match is discarded. **A failure to write never stops the watch.**
//!
//! The file is never read whole. A dev server's log reaches tens of megabytes over a few hours. The first read takes `FIRST_TAIL_BYTES` from the end, and later reads
//! start from the byte offset left by the last one, at most `MAX_CHUNK_BYTES` back.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use serde_json::{Value, json};

use crate::watch::core::access_log::{access_rows, parse_access_line, stamp_final_line};
use crate::watch::core::types::clone::AccessRow;

/// How much of the end the first read takes. A line is around 200 bytes, so this is reliably a few dozen of them.
const FIRST_TAIL_BYTES: u64 = 32 * 1024;
/// The cap on one follow-up read, so a burst of writes is not read in full.
const MAX_CHUNK_BYTES: u64 = 512 * 1024;
/// The file inside the log directory.
const STATE_FILE: &str = "watch-access.json";

/// What is carried over for one log. `ino` and `size` are what confirm it is the same file, continued.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TailState {
    pub ino: u64,
    pub size: u64,
    pub rows: Vec<AccessRow>,
}

fn row_from_json(value: &Value) -> Option<AccessRow> {
    Some(AccessRow {
        at_ms: value.get("atMs").and_then(Value::as_i64),
        method: value.get("method").and_then(Value::as_str).map(str::to_string),
        target: value.get("target")?.as_str()?.to_string(),
        status: value
            .get("status")
            .and_then(Value::as_u64)
            .and_then(|n| u16::try_from(n).ok()),
        ms: value.get("ms").and_then(Value::as_u64),
    })
}

/// Unreadable or malformed counts as nothing to carry over.
fn load_state(log_dir: &Path) -> BTreeMap<String, TailState> {
    let Ok(text) = fs::read_to_string(log_dir.join(STATE_FILE)) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&text) else {
        return BTreeMap::new();
    };
    // A different shape is not carried over, which also covers a version bump.
    if parsed.get("v").and_then(Value::as_i64) != Some(1) {
        return BTreeMap::new();
    }
    let Some(files) = parsed.get("files").and_then(Value::as_object) else {
        return BTreeMap::new();
    };
    files
        .iter()
        .filter_map(|(file, state)| {
            Some((
                file.clone(),
                TailState {
                    ino: state.get("ino")?.as_u64()?,
                    size: state.get("size")?.as_u64()?,
                    rows: state
                        .get("rows")?
                        .as_array()?
                        .iter()
                        .filter_map(row_from_json)
                        .collect(),
                },
            ))
        })
        .collect()
}

/// Rewrites the whole file. It only ever holds the tail of a few logs, so appending would buy nothing. A failure is ignored: a state file that cannot be written must not stop the watch.
fn save_state(log_dir: &Path, files: &BTreeMap<String, TailState>) {
    let files: serde_json::Map<String, Value> = files
        .iter()
        .map(|(file, state)| {
            (
                file.clone(),
                json!({
                    "ino": state.ino,
                    "size": state.size,
                    "rows": state.rows.iter().map(AccessRow::to_json).collect::<Vec<_>>(),
                }),
            )
        })
        .collect();
    let text = format!("{}\n", json!({ "v": 1, "files": files }));
    let _ = fs::create_dir_all(log_dir);
    let _ = fs::write(log_dir.join(STATE_FILE), text);
}

struct FileStat {
    ino: u64,
    size: u64,
    mtime_ms: i64,
}

fn stat_of(file: &str) -> Option<FileStat> {
    let meta = fs::metadata(file).ok()?;
    Some(FileStat {
        ino: meta.ino(),
        size: meta.len(),
        mtime_ms: meta.mtime() * 1_000 + meta.mtime_nsec() / 1_000_000,
    })
}

/// Follows one file. **It lives as long as the watcher does**, because it remembers where it had read to.
struct AccessLogTail {
    file: String,
    keep: usize,
    offset: Option<u64>,
    rows: Vec<AccessRow>,
    /// What the previous watch handed over. Consumed by the first `read`, and discarded if it does not match.
    saved: Option<TailState>,
    caught_up: bool,
    /// Increments whenever the offset moves. **This is the signal to rewrite the state**; while it stands still, nothing is written.
    revision: u64,
    ino: Option<u64>,
}

impl AccessLogTail {
    pub fn new(file: &str, keep: usize, saved: Option<TailState>) -> AccessLogTail {
        AccessLogTail {
            file: file.to_string(),
            keep,
            offset: None,
            rows: Vec::new(),
            saved,
            caught_up: false,
            revision: 0,
            ino: None,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What to hand to the next watch, or None when nothing has been read yet. If the log was recreated mid-watch, the rows read from the previous file go along too: they are
    /// already on screen, and a restart should not erase them.
    pub fn state(&self) -> Option<TailState> {
        Some(TailState {
            ino: self.ino?,
            size: self.offset?,
            rows: self.rows.clone(),
        })
    }

    /// Reads on from last time, stamping newly appeared rows, and returns what is buffered, oldest first.
    pub fn read(&mut self, now_ms: i64) -> &[AccessRow] {
        let Some(stat) = stat_of(&self.file) else {
            return &self.rows;
        };
        self.ino = Some(stat.ino);
        self.restore(&stat);
        // A log recreated by a restart is shorter than the offset; drop the position and reread.
        if self.offset.is_some_and(|offset| stat.size < offset) {
            self.offset = None;
        }
        let catch_up = !self.caught_up;
        self.caught_up = true;
        match self.offset {
            None => self.read_first(&stat),
            Some(offset) if stat.size > offset => self.read_more(&stat, if catch_up { None } else { Some(now_ms) }),
            Some(_) => {}
        }
        &self.rows
    }

    /// Takes over from the previous watch, but only when **the same file has grown**, and only on the first read.
    fn restore(&mut self, stat: &FileStat) {
        let Some(saved) = self.saved.take() else { return };
        if saved.ino != stat.ino || stat.size < saved.size {
            return;
        }
        self.offset = Some(saved.size);
        let excess = saved.rows.len().saturating_sub(self.keep);
        self.rows = saved.rows[excess..].to_vec();
    }

    /// The catch-up read: the end of the file only, stamping just the last row.
    fn read_first(&mut self, stat: &FileStat) {
        let start = stat.size.saturating_sub(FIRST_TAIL_BYTES);
        let text = self.slice(start, stat.size, start > 0);
        let rows = stamp_final_line(&access_rows(&text, self.keep, None), &text, stat.mtime_ms);
        self.push(rows);
        self.offset = Some(stat.size);
        self.revision += 1;
    }

    /// A follow-up read of what has newly appeared. A None `at_ms` means this is still catching up, so only the last row is stamped.
    fn read_more(&mut self, stat: &FileStat, at_ms: Option<i64>) {
        let offset = self.offset.unwrap_or(0);
        let start = offset.max(stat.size.saturating_sub(MAX_CHUNK_BYTES));
        let text = self.slice(start, stat.size, start > offset);
        self.offset = Some(stat.size);
        self.revision += 1;
        let fresh: Vec<AccessRow> = text
            .split('\n')
            .filter_map(|line| parse_access_line(line, at_ms))
            .collect();
        let rows = if at_ms.is_none() {
            stamp_final_line(&fresh, &text, stat.mtime_ms)
        } else {
            fresh
        };
        self.push(rows);
    }

    /// Reads part of the file, dropping the truncated first line when `drop_head` is set.
    fn slice(&self, start: u64, end: u64, drop_head: bool) -> String {
        let Ok(mut file) = fs::File::open(&self.file) else {
            return String::new();
        };
        if file.seek(SeekFrom::Start(start)).is_err() {
            return String::new();
        }
        let mut bytes = Vec::new();
        if file.take(end.saturating_sub(start)).read_to_end(&mut bytes).is_err() {
            return String::new();
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if drop_head {
            match text.find('\n') {
                Some(at) => text[at + 1..].to_string(),
                None => text,
            }
        } else {
            text
        }
    }

    fn push(&mut self, rows: Vec<AccessRow>) {
        self.rows.extend(rows);
        let excess = self.rows.len().saturating_sub(self.keep);
        self.rows.drain(..excess);
    }
}

/// The followers of every log of a watch: one per file, kept unique so the read position is shared, and the state a previous watch left behind (read once).
pub struct AccessFollower {
    log_dir: std::path::PathBuf,
    keep: usize,
    saved: BTreeMap<String, TailState>,
    tails: BTreeMap<String, AccessLogTail>,
}

impl AccessFollower {
    pub fn new(log_dir: &Path, keep: usize) -> AccessFollower {
        AccessFollower {
            log_dir: log_dir.to_path_buf(),
            keep,
            saved: load_state(log_dir),
            tails: BTreeMap::new(),
        }
    }

    /// The access rows for one server, reading all of its logs together when it has several. The state is rewritten only when a position actually moved, never on an
    /// idle pass.
    pub fn rows(&mut self, log_files: &[String], now_ms: i64, persist: bool) -> Vec<AccessRow> {
        let mut out = Vec::new();
        let mut moved = false;
        for file in log_files {
            let keep = self.keep;
            let saved = &mut self.saved;
            let tail = self
                .tails
                .entry(file.clone())
                .or_insert_with(|| AccessLogTail::new(file, keep, saved.remove(file)));
            let before = tail.revision();
            out.extend_from_slice(tail.read(now_ms));
            moved = moved || tail.revision() != before;
        }
        if moved && persist {
            save_state(&self.log_dir, &self.states());
        }
        let excess = out.len().saturating_sub(self.keep);
        out.drain(..excess);
        out
    }

    /// Everything the followers can hand over, which is **only what could be read**.
    fn states(&self) -> BTreeMap<String, TailState> {
        self.tails
            .iter()
            .filter_map(|(file, tail)| tail.state().map(|state| (file.clone(), state)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::io::Write;

    fn append(path: &Path, text: &str) {
        let mut file = fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn targets(rows: &[AccessRow]) -> Vec<String> {
        rows.iter().map(|row| row.target.clone()).collect()
    }

    #[test]
    fn the_first_read_stamps_only_the_last_row_and_a_follow_up_stamps_new_rows_with_now() {
        let dir = TempDir::new("watch-access-").expect("tempdir");
        let log = dir.path.join("dev.txt");
        append(&log, " GET /a 200 in 5ms\n GET /b 200 in 7ms\n");
        let mut tail = AccessLogTail::new(&log.to_string_lossy(), 40, None);
        let rows = tail.read(1_000).to_vec();
        assert_eq!(targets(&rows), ["/a", "/b"]);
        assert_eq!(rows[0].at_ms, None, "the backlog has no time of its own");
        assert!(rows[1].at_ms.is_some_and(|at| at > 0), "the last row has the mtime");
        let revision = tail.revision();
        // Nothing new: nothing is read, and the revision stands still.
        assert_eq!(tail.read(2_000).len(), 2);
        assert_eq!(tail.revision(), revision);
        append(&log, " GET /c 404 in 3ms\n");
        let rows = tail.read(3_000).to_vec();
        assert_eq!(targets(&rows), ["/a", "/b", "/c"]);
        assert_eq!(rows[2].at_ms, Some(3_000));
        assert!(tail.revision() > revision);
    }

    #[test]
    fn a_log_recreated_shorter_is_read_again_from_its_tail() {
        let dir = TempDir::new("watch-access-").expect("tempdir");
        let log = dir.path.join("dev.txt");
        append(&log, " GET /old 200 in 5ms\n GET /older 200 in 5ms\n");
        let mut tail = AccessLogTail::new(&log.to_string_lossy(), 40, None);
        tail.read(1_000);
        fs::remove_file(&log).unwrap();
        append(&log, " GET /new 200 in 1ms\n");
        let rows = tail.read(2_000).to_vec();
        assert_eq!(targets(&rows).last().map(String::as_str), Some("/new"));
    }

    #[test]
    fn the_rows_are_cut_to_what_is_kept() {
        let dir = TempDir::new("watch-access-").expect("tempdir");
        let log = dir.path.join("dev.txt");
        for index in 0..10 {
            append(&log, &format!(" GET /{index} 200 in 1ms\n"));
        }
        let mut tail = AccessLogTail::new(&log.to_string_lossy(), 3, None);
        assert_eq!(targets(tail.read(1)), ["/7", "/8", "/9"]);
    }

    #[test]
    fn the_state_is_carried_to_the_next_watch_only_for_the_same_file_grown() {
        let dir = TempDir::new("watch-access-").expect("tempdir");
        let log = dir.path.join("dev.txt");
        let logs = vec![log.to_string_lossy().into_owned()];
        append(&log, " GET /a 200 in 5ms\n");
        let mut follower = AccessFollower::new(&dir.path, 40);
        follower.rows(&logs, 1_000, true);
        append(&log, " GET /b 200 in 5ms\n");
        let rows = follower.rows(&logs, 2_000, true);
        assert_eq!(rows[1].at_ms, Some(2_000));
        assert!(dir.path.join(STATE_FILE).exists());
        // The next watch: the same file, grown. The stamp of /b survives, and /c (new) is stamped with the new now.
        append(&log, " GET /c 200 in 5ms\n");
        let mut next = AccessFollower::new(&dir.path, 40);
        let rows = next.rows(&logs, 9_000, true);
        assert_eq!(targets(&rows), ["/a", "/b", "/c"]);
        assert_eq!(rows[1].at_ms, Some(2_000));
        // Failing example: the log is recreated (another inode, shorter): nothing is carried over, and the rows are read afresh.
        fs::remove_file(&log).unwrap();
        append(&log, " GET /z 200 in 1ms\n");
        let mut fresh = AccessFollower::new(&dir.path, 40);
        assert_eq!(targets(&fresh.rows(&logs, 10_000, true)), ["/z"]);
    }

    #[test]
    fn a_state_that_cannot_be_read_is_nothing_to_carry_over_and_a_write_failure_is_silent() {
        let dir = TempDir::new("watch-access-").expect("tempdir");
        assert!(load_state(&dir.path).is_empty());
        fs::write(dir.path.join(STATE_FILE), "not json").unwrap();
        assert!(load_state(&dir.path).is_empty());
        fs::write(dir.path.join(STATE_FILE), "{\"v\":2,\"files\":{}}").unwrap();
        assert!(load_state(&dir.path).is_empty(), "another version is not carried over");
        // No panic and no error when the directory cannot be written.
        save_state(&dir.path.join("a-file/never"), &BTreeMap::new());
    }

    #[test]
    fn a_server_with_no_log_yet_shows_no_rows() {
        let dir = TempDir::new("watch-access-").expect("tempdir");
        let mut follower = AccessFollower::new(&dir.path, 40);
        assert!(
            follower
                .rows(&[dir.path.join("none.txt").to_string_lossy().into_owned()], 1, true)
                .is_empty()
        );
    }
}
