//! Copying the Organizer's untracked settings files (`.env` and the like) into a Worker's clone (→ docs/decisions/restart.md#worker-の-clone-へ-organizer-の追跡しない設定のファイルを写す).
//!
//! `start`, `workers add`, and the restart of a Worker's pane by an Organizer call `carry` before the pane is opened or restarted. The names come from `[launch] worker_copy_files`
//! (relative to the root of the clone; empty turns it off). One function decides each name, with or without writing, so that `--check` prints the same decision as the real run.
//!
//! The contents never leave the file: the output, errors and the record carry only the name, the decision, and the reason. The reasons are fixed sentences, and an I/O error
//! is reduced to its kind.

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::config::{self, defaults};
use crate::{msg, private_dir, process};

/// The time `git check-ignore` may take (seconds). A git that does not answer is a git that could not answer (`None`), as when it cannot be started.
const GIT_TIMEOUT: u64 = 20;

/// The key in `[launch]`.
const KEY: &str = "WORKER_COPY_FILES";

/// The names to copy, from `[launch] worker_copy_files`. A value of the wrong type and an unreadable config are not read as the default but returned as the reason.
pub fn read_files() -> Result<Vec<String>, String> {
    let values = config::section::values_strict("launch", &defaults::defaults("launch")).map_err(|why| {
        msg!(
            "workers.copy_unreadable",
            "[launch] の worker_copy_files を読むところだが、設定を読めない（{why}）",
            why = why
        )
    })?;
    match config::typed::get(&values, KEY) {
        Some(config::value::Value::List(items))
            if items.iter().all(|item| matches!(item, config::value::Value::Str(_))) =>
        {
            Ok(config::typed::list_strings(&config::value::Value::List(items.clone())))
        }
        _ => Err(msg!(
            "workers.copy_not_strings",
            "[launch] の worker_copy_files は、文字列の一覧で書く"
        )),
    }
}

/// Why a name is not copied.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Why {
    /// The name is empty, absolute, or has a component other than a plain name (`..`, `.`).
    BadName,
    /// The source, or a directory above it, is a symlink.
    SourceLink,
    /// The source is not a regular file.
    SourceKind,
    /// The destination, or a directory above it, is a symlink or not of the kind a copy can go to.
    DestBlocked,
    /// git does not ignore the destination in that clone, so a copy would get into a commit.
    NotIgnored,
    /// `git check-ignore` could not answer.
    CheckFailed,
    /// Reading or writing failed (the kind of the error only).
    Io(String),
}

/// What happens to one name.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Outcome {
    /// The source does not exist: nothing is done and nothing is said.
    NoSource,
    /// The clone does not exist yet (`--check` before it is prepared), so the destination cannot be judged.
    Pending,
    /// The destination does not exist: it is created.
    Copy,
    /// The destination exists with other contents or mode: it is replaced.
    Overwrite,
    /// The destination is already the same (contents and mode): it is not touched.
    Same,
    /// Not copied, with the reason.
    Skip(Why),
}

/// One name and its outcome.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Entry {
    pub name: String,
    pub outcome: Outcome,
}

/// The path of a name relative to a clone root, or None when it is empty, absolute, or has anything but plain components.
fn relative(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    let plain = path.components().all(|part| matches!(part, Component::Normal(_)));
    (!name.is_empty() && plain).then(|| path.to_path_buf())
}

/// What the path `rel` below `base` is, walking from the top and looking at each component without following links.
#[derive(Debug)]
enum Found {
    /// Not there: some component is missing (or a file stands where a directory should).
    Absent,
    /// A symlink at or above the end.
    Link,
    /// A regular file at the end.
    File(fs::Metadata),
    /// Something else at the end (a directory, a device, a socket), or a non-directory above it.
    Other,
}

fn look(base: &Path, rel: &Path) -> Result<Found, std::io::Error> {
    let mut current = base.to_path_buf();
    let count = rel.components().count();
    for (index, part) in rel.components().enumerate() {
        current.push(part);
        let meta = match fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(Found::Absent);
            }
            Err(err) => return Err(err),
        };
        if meta.file_type().is_symlink() {
            return Ok(Found::Link);
        }
        let last = index + 1 == count;
        if last {
            return Ok(if meta.is_file() {
                Found::File(meta)
            } else {
                Found::Other
            });
        }
        if !meta.is_dir() {
            return Ok(Found::Other);
        }
    }
    Ok(Found::Other)
}

/// The permission bits of a file (0 where the OS has none).
#[cfg(unix)]
fn mode_of(meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o777
}

#[cfg(not(unix))]
fn mode_of(_meta: &fs::Metadata) -> u32 {
    0
}

/// Whether git ignores `rel` in `clone`: Some(true) ignored, Some(false) not ignored (a tracked file counts as not ignored), None when git could not answer.
fn ignored(clone: &Path, rel: &Path) -> Option<bool> {
    let rel_text = rel.to_string_lossy();
    let done = process::git::git_in(clone, &["check-ignore", "-q", "--", rel_text.as_ref()], GIT_TIMEOUT)?;
    match done.code {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

fn io_why(err: &std::io::Error) -> Why {
    Why::Io(err.kind().to_string())
}

/// The decision for one name, without writing. The source file is read only to compare with the destination.
fn decide(org: &Path, clone: &Path, name: &str) -> Entry {
    let outcome = judge(org, clone, name);
    Entry {
        name: name.to_string(),
        outcome,
    }
}

fn judge(org: &Path, clone: &Path, name: &str) -> Outcome {
    let Some(rel) = relative(name) else {
        return Outcome::Skip(Why::BadName);
    };
    let source = match look(org, &rel) {
        Ok(Found::Absent) => return Outcome::NoSource,
        Ok(Found::Link) => return Outcome::Skip(Why::SourceLink),
        Ok(Found::Other) => return Outcome::Skip(Why::SourceKind),
        Ok(Found::File(meta)) => meta,
        Err(err) => return Outcome::Skip(io_why(&err)),
    };
    if !clone.is_dir() {
        return Outcome::Pending;
    }
    let dest = match look(clone, &rel) {
        Ok(Found::Link | Found::Other) => return Outcome::Skip(Why::DestBlocked),
        Ok(found) => found,
        Err(err) => return Outcome::Skip(io_why(&err)),
    };
    match ignored(clone, &rel) {
        Some(true) => {}
        Some(false) => return Outcome::Skip(Why::NotIgnored),
        None => return Outcome::Skip(Why::CheckFailed),
    }
    let Found::File(dest_meta) = dest else {
        return Outcome::Copy;
    };
    let same = mode_of(&source) == mode_of(&dest_meta)
        && matches!((fs::read(org.join(&rel)), fs::read(clone.join(&rel))), (Ok(a), Ok(b)) if a == b);
    if same { Outcome::Same } else { Outcome::Overwrite }
}

/// Writes `org/rel` to `clone/rel`: a new file next to the destination, created with mode 0600, filled, given the source's mode, and renamed over the destination
/// (so the contents are never readable by others, even for a moment, and a failed write leaves the old destination).
fn write(org: &Path, clone: &Path, rel: &Path) -> Result<(), std::io::Error> {
    let source = org.join(rel);
    let dest = clone.join(rel);
    let mode = mode_of(&fs::metadata(&source)?);
    let contents = fs::read(&source)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = dest.file_name().map_or_default(|n| n.to_string_lossy().to_string());
    let temp = dest.with_file_name(format!(".{file_name}.harness-{}.tmp", private_dir::writer_mark()));
    let _ = fs::remove_file(&temp);
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(&contents)?;
        drop(file);
        set_mode(&temp, mode)?;
        fs::rename(&temp, &dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), std::io::Error> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<(), std::io::Error> {
    Ok(())
}

/// Decides every name in `files` for the clone, and when `writing` is true, writes the ones decided `Copy` or `Overwrite`. A write that fails turns that entry into a skip with the
/// kind of the error.
pub fn sync(org: &Path, clone: &Path, files: &[String], writing: bool) -> Vec<Entry> {
    files
        .iter()
        .map(|name| {
            let mut entry = decide(org, clone, name);
            if writing && matches!(entry.outcome, Outcome::Copy | Outcome::Overwrite) {
                let rel = relative(name).unwrap_or_default();
                if let Err(err) = write(org, clone, &rel) {
                    entry.outcome = Outcome::Skip(io_why(&err));
                }
            }
            entry
        })
        .collect()
}

mod report;
pub use report::{carry, line};

#[cfg(test)]
mod tests;
