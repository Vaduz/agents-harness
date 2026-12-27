//! The note that says which commit a server's build came from.
//!
//! The watch decides whether a running server is out of date by comparing this commit with HEAD (`crates/agents-harness/src/watch/cli/tree/drift.rs`), so the
//! answer does not depend on **how** HEAD moved: the watch's own merge, a pull by hand, and a commit in the clone all look the same. The note is a file, not a
//! value in memory, because a detached server outlives the watch: the next watch has to know what the server it adopts was built from.
//!
//! **A file that cannot be read, or does not hold a commit name, is treated as no file at all.** The caller then takes the current HEAD as the baseline, which is the
//! side that does not rebuild a production server for no reason.

use std::fs;
use std::path::{Path, PathBuf};

/// Where one server's note lives, next to its pid note under `servers/`.
pub fn path_for(log_dir: &Path, id: &str) -> PathBuf {
    log_dir.join("servers").join(format!("{id}.built"))
}

/// Whether `text` can be a commit name (hexadecimal, abbreviated or whole). The value goes to git as an argument, so a line that begins with `-` is not one.
fn is_commit_name(text: &str) -> bool {
    (7..=64).contains(&text.len()) && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// The commit the server's build came from, or None when there is no note worth trusting.
pub fn read(log_dir: &Path, id: &str) -> Option<String> {
    let text = fs::read_to_string(path_for(log_dir, id)).ok()?;
    let text = text.trim();
    is_commit_name(text).then(|| text.to_string())
}

/// Leaves the note. Failing to write it is **not** fatal: the server is running either way, and what is lost is only the next evaluation's baseline (it falls back to HEAD).
pub fn write(log_dir: &Path, id: &str, commit: &str) -> bool {
    let file = path_for(log_dir, id);
    if let Some(parent) = file.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    fs::write(file, format!("{commit}\n")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn a_note_round_trips_next_to_the_pid_note() {
        let dir = TempDir::new("watch-built-").expect("tempdir");
        assert_eq!(path_for(&dir.path, "admin"), dir.path.join("servers/admin.built"));
        assert_eq!(read(&dir.path, "admin"), None, "no file: no baseline");
        assert!(write(&dir.path, "admin", COMMIT));
        assert_eq!(read(&dir.path, "admin").as_deref(), Some(COMMIT));
    }

    #[test]
    fn a_file_that_is_not_a_commit_name_is_no_file() {
        let dir = TempDir::new("watch-built-").expect("tempdir");
        // Failing examples: an option for git, a half-written line, an empty file, text. Passing example: an abbreviated name.
        for bad in ["--output=/tmp/x", "abc", "", "not a commit", "0123456789abcdefg"] {
            assert!(write(&dir.path, "admin", bad));
            assert_eq!(read(&dir.path, "admin"), None, "{bad:?}");
        }
        assert!(write(&dir.path, "admin", "0123abc"));
        assert_eq!(read(&dir.path, "admin").as_deref(), Some("0123abc"));
    }
}
