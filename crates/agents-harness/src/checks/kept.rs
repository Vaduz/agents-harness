//! The whole output of a failed stage whose output was cut, kept in the clone under `log/test/output/`
//! (→ docs/decisions/checks.md#長い出力は標準出力と標準エラー出力を別々に切って全文を-log-に残す). The output of a stage can hold
//! secrets of the environment, so the directory and the files are readable by the owner only, and git ignores them.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{clock, private_dir};

/// How many outputs stay.
const KEEP: usize = 20;
/// The longest part of a file name that comes from the name of a lane or a stage.
const NAME_PART: usize = 40;

/// A name of a lane or a stage as part of a file name: letters, digits and `-` only, and a bounded length.
fn part(name: &str) -> String {
    name.chars()
        .take(NAME_PART)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// The process that wrote the file named `name`, when it is a name that this module gives
/// (`<13 digits of time>-<pid>-<count>-<lane>-<stage>.log`).
fn writer(name: &str) -> Option<u32> {
    let mut fields = name.strip_suffix(".log")?.splitn(4, '-');
    let digits = |field: &&str| !field.is_empty() && field.bytes().all(|byte| byte.is_ascii_digit());
    let _time = fields.next().filter(|field| field.len() == 13).filter(digits)?;
    let pid = fields.next().filter(digits)?;
    let _count = fields.next().filter(digits)?;
    fields.next()?;
    pid.parse().ok()
}

/// Deletes the oldest outputs in `dir` until at most `keep` stay. Only regular files with a name of this module are counted
/// and deleted, and none that `own` wrote. A file that another run deleted first is no failure.
fn prune(dir: &Path, keep: usize, own: u32) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut all: usize = 0;
    let mut old: Vec<PathBuf> = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        // `file_type` of an entry does not follow a symbolic link.
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let Some(pid) = entry.file_name().to_str().and_then(writer) else {
            continue;
        };
        all += 1;
        if pid != own {
            old.push(entry.path());
        }
    }
    // The names start with the time, so the name order is the time order.
    old.sort();
    for path in old.iter().take(all.saturating_sub(keep)) {
        let _ = fs::remove_file(path);
    }
}

/// The directory, made when missing, with a `.gitignore` of its own: a repository may not ignore `log/`.
fn directory(root: &Path) -> Option<PathBuf> {
    let parent = root.join("log/test");
    fs::create_dir_all(&parent).ok()?;
    let dir = parent.join("output");
    private_dir::ensure_private(&dir).ok()?;
    let ignore = dir.join(".gitignore");
    if private_dir::read_own_file(&ignore, private_dir::own_uid()).as_deref() != Some("*\n") {
        private_dir::replace_file(&ignore, b"*\n").ok()?;
    }
    Some(dir)
}

/// Writes the whole output of a failed stage and returns where. None when it cannot be written (a clone that is read only,
/// a sandbox): the caller then shows the whole output.
pub(super) fn keep(root: &Path, lane: &str, id: &str, head: &str, out: &[u8], err: &[u8]) -> Option<PathBuf> {
    // The lanes run at the same time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = directory(root)?;
    let own = std::process::id();
    prune(&dir, KEEP - 1, own);
    let path = dir.join(format!(
        "{:013}-{own}-{}-{}-{}.log",
        clock::now_ms(),
        COUNT.fetch_add(1, Ordering::SeqCst),
        part(lane),
        part(id)
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .ok()?;
    let written = file
        .write_all(format!("# {head}\n\n--- standard output ---\n").as_bytes())
        .and_then(|()| file.write_all(out))
        .and_then(|()| file.write_all(b"\n--- standard error ---\n"))
        .and_then(|()| file.write_all(err));
    if written.is_err() {
        let _ = fs::remove_file(&path);
        return None;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn mode_of(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    fn name(time: u64, pid: u32) -> String {
        format!("{time:013}-{pid}-0-lane-stage.log")
    }

    #[test]
    fn a_name_of_the_settings_cannot_leave_the_directory() {
        assert_eq!(part("../../etc/x"), "______etc_x");
        assert_eq!(part(".hidden"), "_hidden");
        assert_eq!(part(&"a".repeat(500)).len(), NAME_PART);
        let scratch = TempDir::new("checks-kept-names-").unwrap();
        let path = keep(&scratch.path, "../..", &"/".repeat(500), "cmd", b"o", b"e").unwrap();
        assert_eq!(path.parent().unwrap(), scratch.path.join("log/test/output"));
    }

    #[test]
    fn the_output_is_whole_private_and_ignored() {
        let scratch = TempDir::new("checks-kept-").unwrap();
        let path = keep(&scratch.path, "tests", "unit", "cmd", b"out\xff\n", b"err\n").unwrap();
        assert_eq!(
            fs::read(&path).unwrap(),
            b"# cmd\n\n--- standard output ---\nout\xff\n\n--- standard error ---\nerr\n"
        );
        let dir = path.parent().unwrap();
        assert_eq!((mode_of(dir), mode_of(&path)), (0o700, 0o600));
        assert_eq!(fs::read_to_string(dir.join(".gitignore")).unwrap(), "*\n");
        // Two stages of one run do not share a file.
        assert_ne!(keep(&scratch.path, "tests", "unit", "cmd", b"", b"").unwrap(), path);
    }

    #[test]
    fn a_place_that_cannot_be_written_keeps_nothing() {
        let scratch = TempDir::new("checks-kept-blocked-").unwrap();
        fs::write(scratch.path.join("log"), "a file where the directory goes").unwrap();
        assert_eq!(keep(&scratch.path, "l", "s", "cmd", b"o", b"e"), None);
        // A link where the directory goes is not followed.
        let other = TempDir::new("checks-kept-link-").unwrap();
        fs::create_dir_all(other.path.join("log/test")).unwrap();
        let target = other.path.join("target");
        fs::create_dir(&target).unwrap();
        symlink(&target, other.path.join("log/test/output")).unwrap();
        assert_eq!(keep(&other.path, "l", "s", "cmd", b"o", b"e"), None);
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    }

    #[test]
    fn only_the_oldest_files_of_other_runs_with_its_own_names_are_deleted() {
        let scratch = TempDir::new("checks-kept-prune-").unwrap();
        let dir = scratch.path.as_path();
        for time in 1..=5 {
            fs::write(dir.join(name(time, 7)), "").unwrap();
        }
        // The oldest of all belongs to this run.
        fs::write(dir.join(name(0, 8)), "").unwrap();
        let others = ["times.log", "000-7-0-a-b.log", "0000000000000-7-x-a-b.log", "notes"];
        for other in others {
            fs::write(dir.join(other), "").unwrap();
        }
        let link = dir.join(name(0, 7));
        symlink(dir.join("notes"), &link).unwrap();
        prune(dir, 3, 8);
        let left: Vec<bool> = (1..=5).map(|time| dir.join(name(time, 7)).exists()).collect();
        assert_eq!(left, [false, false, false, true, true]);
        assert!(dir.join(name(0, 8)).exists());
        assert!(others.iter().all(|other| dir.join(other).exists()));
        assert!(fs::symlink_metadata(&link).is_ok());
        // Under the limit nothing is deleted.
        prune(dir, 3, 8);
        assert!(dir.join(name(4, 7)).exists());
    }
}
