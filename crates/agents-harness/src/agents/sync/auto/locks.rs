//! Deleting the locks that a commit stopped with SIGKILL left behind.

use std::fs;
use std::path::Path;

/// The identity of a file (device and inode).
fn identity(meta: &fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino())
}

/// Delete the lock left by a commit that was stopped with SIGKILL, and return the name of what was deleted.
///
/// Only two things are deleted: the same file as the `index.lock` that was open just before the abort (`held`; the one
/// this commit held at that time), and the temporary index named after the pid of the stopped git
/// (`next-index-<pid>.lock`; made by a commit with a pathspec). While the git that holds a lock is alive, no other
/// process can create a lock of the same name. However, a git that inherited the ignoring of SIGTERM from its launcher
/// does not end even after deleting the lock on SIGTERM, and another process can create a lock before SIGKILL (measured
/// with git 2.43.0; → docs/decisions/sync.md#自動のバージョンアップの打ち切りは自分の-git-の-lock-だけを消す). While `held` is open, its inode is not
/// reused, so if the current path has the same device and inode, it can be judged to be this commit's lock. When there
/// was no lock just before the abort, or it had been replaced, nothing is touched. A git that ended on SIGTERM deletes
/// the lock itself, so this is called only when it was stopped with SIGKILL.
pub(super) fn remove_own_locks(
    git_dir: &Path,
    index_lock: Option<&Path>,
    held: Option<&fs::File>,
    pid: u32,
) -> Vec<String> {
    let mut removed = Vec::new();
    if let (Some(lock), Some(held)) = (index_lock, held)
        && let (Ok(now), Ok(then)) = (fs::symlink_metadata(lock), held.metadata())
        && identity(&now) == identity(&then)
        && fs::remove_file(lock).is_ok()
    {
        removed.push("index.lock".to_string());
    }
    let next = format!("next-index-{pid}.lock");
    if pid != 0 && fs::remove_file(git_dir.join(&next)).is_ok() {
        removed.push(next);
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::auto::fixture::Repo;

    #[test]
    fn only_own_locks_are_removed() {
        // The decision of the lock to delete when stopped with SIGKILL (only the same file as the index.lock that was
        // open just before the abort, and the temporary index of the pid of the stopped git).
        let repo = Repo::new();
        let git_dir = repo.root.join(repo.git(&["rev-parse", "--git-dir"]));
        let lock = git_dir.join("index.lock");
        let place = |rel: &str| fs::write(git_dir.join(rel), "x").unwrap();
        let open = |rel: &str| fs::File::open(git_dir.join(rel)).unwrap();
        // Passing example: the same lock as just before the abort and the temporary index of the stopped pid are
        // deleted.
        place("index.lock");
        place("next-index-41.lock");
        let held = open("index.lock");
        assert_eq!(
            remove_own_locks(&git_dir, Some(&lock), Some(&held), 41),
            vec!["index.lock".to_string(), "next-index-41.lock".to_string()]
        );
        // Failing example: nothing is touched when there was no lock just before the abort, when it had been replaced,
        // or for the temporary index of another pid. The lock from before the replacement is made a separate file that
        // exists at the same time (if they exist at the same time, their inodes always differ).
        place("index.lock");
        place("next-index-42.lock");
        let other = open("next-index-42.lock");
        assert!(remove_own_locks(&git_dir, Some(&lock), None, 41).is_empty());
        assert!(remove_own_locks(&git_dir, Some(&lock), Some(&other), 41).is_empty());
        assert!(lock.exists() && git_dir.join("next-index-42.lock").exists());
        // Failing example: a lock that was deleted just before the abort and placed again by another process under the
        // same name is not touched. With a form that only records the device and the inode, if
        // the placed-again lock takes the freed inode again, it matches and would be deleted (measured on ext4).
        let held = open("index.lock");
        fs::remove_file(&lock).unwrap();
        place("index.lock");
        assert!(
            remove_own_locks(&git_dir, Some(&lock), Some(&held), 41).is_empty(),
            "deleted a lock that was placed again"
        );
        assert!(lock.exists());
    }
}
