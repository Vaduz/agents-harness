//! Paths in the clone: whether a path may be deleted, whether a symlink sits in a parent of a path, and the files in a
//! delivery location. The stages of `diff` ask these about each path.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

use crate::delivery::tree::is_symlink;
use crate::languages::REPLACEMENT;
use crate::{process, pypath};

/// Time to wait for git (seconds).
const GIT_TIMEOUT: u64 = 60;

/// Whether the path is in a form that may be deleted. Absolute paths, `..`, and anything inside `.git` are not deleted.
/// A path of only `.` is not deleted either.
pub(super) fn safe_rel(rel: &str) -> bool {
    let parts = pypath::parts(rel);
    !rel.is_empty()
        && !rel.starts_with('/')
        && !parts.contains(&"..")
        && parts.first().is_some_and(|first| *first != ".git")
}

/// Whether a symlink sits in a parent of `rel` (inside the clone). If it does, writing could reach outside the clone.
/// A symlink listed in `leaving` is deleted before writing in the same run, so it is not counted as sitting in the way.
pub(super) fn through_symlink(root: &Path, rel: &str, leaving: &HashSet<String>) -> bool {
    pypath::parents(rel)
        .into_iter()
        .any(|parent| is_symlink(&root.join(&parent)) && !leaving.contains(&parent))
}

/// Whether a parent of `rel` is a symlink that is deleted before writing. If so, decide by the form after the deletion,
/// not by the current content of the clone.
pub(super) fn under_leaving(rel: &str, leaving: &HashSet<String>) -> bool {
    pypath::parents(rel).iter().any(|parent| leaving.contains(parent))
}

/// The files in the clone of `rel` (tracked ones, and untracked ones that are not ignored either).
///
/// It does not walk the working tree directly (it would pick up generated files such as `__pycache__`). An unreadable
/// name (a non-UTF-8 name that was replaced) cannot be checked for being a file, but it is used for the list shown
/// without deleting, so it is kept as the replaced name (→
/// docs/decisions/checks.md#読めない名前は開く渡すものでは対象から外して件数を知らせ一覧では置き換えたまま並べる).
pub(super) fn git_files(root: &Path, rel: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for flags in [&["-z"][..], &["-z", "--others", "--exclude-standard"][..]] {
        if let Some(done) = process::git::ls_files(root, flags, &[rel], GIT_TIMEOUT) {
            found.extend(
                done.stdout
                    .split('\0')
                    .filter(|path| !path.is_empty())
                    .map(str::to_string),
            );
        }
    }
    found
        .into_iter()
        .filter(|path| {
            let target = root.join(path);
            path.contains(REPLACEMENT) || (target.is_file() && !is_symlink(&target))
        })
        .collect()
}

#[cfg(unix)]
pub(super) fn executable_bit(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
pub(super) fn executable_bit(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_paths_follow_python() {
        assert!(safe_rel(".agents/harness/docs/a.md"));
        assert!(safe_rel("./a//b"));
        assert!(!safe_rel(""));
        assert!(!safe_rel("/etc/passwd"));
        assert!(!safe_rel("../outside.txt"));
        assert!(!safe_rel("a/../../b"));
        assert!(!safe_rel(".git/config"));
        assert!(!safe_rel("."));
    }

    #[test]
    fn under_leaving_follows_the_deleted_symlinks_in_a_parent() {
        let leaving: HashSet<String> = [".codex".to_string()].into();
        assert!(under_leaving(".codex/hooks.json", &leaving));
        assert!(!under_leaving(".codexx/hooks.json", &leaving));
    }
}
