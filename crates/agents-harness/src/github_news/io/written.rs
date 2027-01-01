//! The records on disk: `<state>/agents-harness/github-news/written/`, one empty file for each body, so that the guard appends without a lock and the watch uses one up by removing it.
//!
//! The guard writes (`record`, from `hooks::guard::sent`) and says nothing whatever happens: a command is never denied or held up for this.

use std::fs::{self, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use crate::github_news::core::written::Record;
use crate::github_news::core::written::digest;
use crate::message::io::dirs::Dirs;
use crate::private_dir::ensure_private;

/// The directory of the records.
pub fn dir(dirs: &Dirs) -> PathBuf {
    dirs.beside("github-news").join("written")
}

/// Writes one record for each of `bodies`, and removes the ones that have expired.
pub fn record(dir: &Path, bodies: &[String], now_ms: i64) {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let digests: Vec<String> = bodies.iter().filter_map(|body| digest(body)).collect();
    if digests.is_empty() || dir.parent().is_none_or(|parent| ensure_private(parent).is_err()) {
        return;
    }
    if ensure_private(dir).is_err() {
        return;
    }
    for digest in digests {
        let mark = format!("{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let name = Record {
            digest,
            at_ms: now_ms,
            mark,
        }
        .name();
        // A disk that is full leaves no record, and the comment is told: the side to fail on.
        let _ = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dir.join(name));
    }
    for old in read(dir).iter().filter(|record| record.expired(now_ms)) {
        remove(dir, old);
    }
}

/// Every record there is.
pub fn read(dir: &Path) -> Vec<Record> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| Record::of(&entry.file_name().to_string_lossy()))
        .collect()
}

pub fn remove(dir: &Path, record: &Record) {
    let _ = fs::remove_file(dir.join(record.name()));
}
