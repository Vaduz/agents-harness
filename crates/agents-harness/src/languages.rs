//! Language guard: decides in one place whether the tools of a language may be run (→
//! src/agents_harness/docs/languages.md#言語ガードとツール).
//!
//! This file holds what more than one of the children below reads: the tracked files of the clone. A caller names a child
//! itself (`languages::node::enabled`, `languages::linters::group`).
//!
//! - `node`: the language guard of Node (whether its tools may be run, the runner, the locations of the tools).
//! - `linters`: the linters decided by file extension.
//! - `coverage`: the languages whose test coverage is measured, and the limits it is judged by.
//! - `size`: the languages whose code size is measured, and the limits it is judged by.
//! - `tools`: resolving and installing the tools of the linters and the coverage measurement.
//! - `toolchain`: starting a command of a language's toolchain and asking it a question.

use std::path::Path;

use crate::process;

pub mod coverage;
mod install;
pub mod linters;
pub mod node;
pub mod size;
pub mod toolchain;
pub mod tools;

const RUN_TIMEOUT: u64 = 30;

/// The tracked file names that show Rust is present (the manifest of a package). The one place of how Rust is recognised: the
/// coverage table, the size table and the search for manifest directories read it.
pub const RUST_MARKERS: &[&str] = &["Cargo.toml"];

/// The extensions of the files of Rust (read with `RUST_MARKERS` by the same tables).
pub const RUST_EXTENSIONS: &[&str] = &[".rs"];

/// The mark for a name that contained non-UTF-8 bytes and was reinterpreted (the replacement character; →
/// docs/decisions/checks.md#読めない名前は開く渡すものでは対象から外して件数を知らせ一覧では置き換えたまま並べる). The
/// original file cannot be opened with the replaced name, so it is treated as an "unreadable name".
pub const REPLACEMENT: char = '\u{fffd}';

/// (readable names, unreadable names) of the files that `git ls-files -z -- <pathspecs>` lists in `root` (all of them if
/// `pathspecs` is empty). It looks at the index, so a file is included once `git add` is done. Unreadable names (those
/// containing non-UTF-8 bytes and so containing the replacement character) would not be found even if passed to a linter
/// or opened, so they are returned separately. None if git cannot be run. This is the one place that splits the output of
/// `ls-files` on `\0` and divides it by `REPLACEMENT`; `doc::common` reads tracked files through it as well.
pub fn split_tracked(root: &Path, pathspecs: &[&str], timeout: u64) -> Option<(Vec<String>, Vec<String>)> {
    match split_tracked_outcome(root, pathspecs, timeout) {
        Listing::Names(readable, unreadable) => Some((readable, unreadable)),
        Listing::TimedOut | Listing::Failed => None,
    }
}

/// The result of `split_tracked_outcome()`.
pub enum Listing {
    /// (readable names, unreadable names).
    Names(Vec<String>, Vec<String>),
    /// The listing did not end within the time limit.
    TimedOut,
    /// git cannot be started, or exited non-zero.
    Failed,
}

/// `split_tracked()` that tells a time-out from the other failures. `split_tracked()` is this with both made None.
pub fn split_tracked_outcome(root: &Path, pathspecs: &[&str], timeout: u64) -> Listing {
    listing_of(process::git::ls_files_run(root, &["-z"], pathspecs, timeout))
}

/// The `Listing` of the result of `git ls-files -z`: a time-out is `TimedOut`, a git that cannot be started and a non-zero exit are
/// `Failed`, and the output of a successful run is split on `\0` and divided by `REPLACEMENT`. It is apart from the launch so that the
/// decision table can give each result without depending on how long git takes.
fn listing_of(result: Result<process::Done, process::Failure>) -> Listing {
    let done = match result {
        Ok(done) if done.success() => done,
        Err(process::Failure::Timeout) => return Listing::TimedOut,
        Ok(_) | Err(process::Failure::Spawn(_)) => return Listing::Failed,
    };
    let names: Vec<String> = done
        .stdout
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect();
    let (readable, unreadable) = names.into_iter().partition(|name| !name.contains(REPLACEMENT));
    Listing::Names(readable, unreadable)
}

/// (readable names, unreadable names) of the tracked files. If it cannot be obtained, both are empty. In a clone without
/// git, no linter becomes active, but it does not block.
pub fn tracked_names(root: &Path) -> (Vec<String>, Vec<String>) {
    split_tracked(root, &[], RUN_TIMEOUT).unwrap_or_default()
}

/// The readable names among the tracked files (the first of `tracked_names`).
pub fn tracked_files(root: &Path) -> Vec<String> {
    tracked_names(root).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_tracked_divides_readable_and_unreadable_names_and_narrows_by_pathspec() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let dir = crate::tempdir::TempDir::new("agents-harness-split-tracked-").expect("temporary directory");
        let root = &dir.path;
        let git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .status()
                .expect("git");
            assert!(status.success(), "git {args:?}");
        };
        git(&["init", "-q"]);
        std::fs::create_dir(root.join("dir")).unwrap();
        std::fs::write(root.join("a.txt"), "").unwrap();
        std::fs::write(root.join("dir/b.md"), "").unwrap();
        std::fs::write(root.join(OsStr::from_bytes(b"bad-\xff.txt")), "").unwrap();
        git(&["add", "-A"]);

        let (readable, unreadable) = split_tracked(root, &[], 30).expect("tracked");
        assert_eq!(readable, vec!["a.txt", "dir/b.md"]);
        assert_eq!(unreadable, vec![format!("bad-{REPLACEMENT}.txt")]);
        assert_eq!(tracked_names(root), (readable, unreadable));

        let (narrowed, none) = split_tracked(root, &["dir"], 30).expect("tracked");
        assert_eq!(narrowed, vec!["dir/b.md"]);
        assert!(none.is_empty());
    }

    // The pair for `listing_of`, with each result given by hand (so the time-out does not depend on how long git takes): a time-out is
    // `TimedOut`; a non-zero exit and a launch failure are `Failed`; a successful run is `Names`, divided into readable and unreadable
    // names. Through the real git, a listing with time is `Names` and one outside git is `Failed`; `split_tracked` makes
    // `TimedOut` and `Failed` None.
    #[test]
    fn listing_tells_a_time_out_from_the_other_failures() {
        use crate::process::{Done, Failure};
        assert!(matches!(listing_of(Err(Failure::Timeout)), Listing::TimedOut));
        let failed = Done {
            code: Some(128),
            stdout: String::new(),
            stderr: String::new(),
        };
        assert!(matches!(listing_of(Ok(failed)), Listing::Failed));
        let spawn = Failure::Spawn(std::io::Error::other("no git"));
        assert!(matches!(listing_of(Err(spawn)), Listing::Failed));
        let ok = Done {
            code: Some(0),
            stdout: format!("a.md\0bad-{REPLACEMENT}.md\0"),
            stderr: String::new(),
        };
        match listing_of(Ok(ok)) {
            Listing::Names(readable, unreadable) => {
                assert_eq!(readable, vec!["a.md"]);
                assert_eq!(unreadable, vec![format!("bad-{REPLACEMENT}.md")]);
            }
            _ => panic!("successful output becomes Names"),
        }

        let dir = crate::tempdir::TempDir::new("agents-harness-split-outcome-").expect("temporary directory");
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(&dir.path)
            .args(["init", "-q"])
            .status()
            .expect("git");
        assert!(status.success());
        assert!(matches!(
            split_tracked_outcome(&dir.path, &[], 30),
            Listing::Names(_, _)
        ));
        let outside = crate::tempdir::TempDir::new("agents-harness-split-outcome-").expect("temporary directory");
        assert!(matches!(split_tracked_outcome(&outside.path, &[], 30), Listing::Failed));
        assert!(split_tracked(&outside.path, &[], 30).is_none());
    }

    #[test]
    fn split_tracked_is_none_and_tracked_names_are_empty_outside_git() {
        let dir = crate::tempdir::TempDir::new("agents-harness-split-tracked-").expect("temporary directory");
        // Not a git repository (the temporary directory lives outside any repository).
        assert!(split_tracked(&dir.path, &[], 30).is_none());
        assert_eq!(tracked_names(&dir.path), (Vec::new(), Vec::new()));
    }
}
