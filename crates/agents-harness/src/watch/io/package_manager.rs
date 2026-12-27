//! Reading a checkout to find out which package manager it uses.
//!
//! **Read it when the answer is needed, never once at startup.** The pull that migrates a repository from one manager to another (a `bun.lock` arriving, a
//! package-lock.json going) is exactly the pull that moves the dependencies and so triggers an install. A value read when the watch began would answer with the
//! manager the repository has just stopped using.

use std::path::Path;

use crate::watch::core::package_manager::{Choice, package_manager_for};

/// What is in a directory. **Unreadable answers the same as empty**, because the reading taken from it has a defensible answer for a directory with nothing in it: npm.
fn entries_of(root: &Path) -> Vec<String> {
    std::fs::read_dir(root).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    })
}

/// The package manager this checkout installs with, as it stands right now.
pub fn package_manager_at(root: &Path) -> Choice {
    package_manager_for(&entries_of(root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::fs;

    #[test]
    fn the_manager_is_read_when_asked_so_a_migrating_pull_is_seen() {
        let dir = TempDir::new("watch-pm-").expect("tempdir");
        assert_eq!(package_manager_at(&dir.path).manager, "npm");
        fs::write(dir.path.join("package-lock.json"), "{}").unwrap();
        assert_eq!(package_manager_at(&dir.path).manager, "npm");
        // The pull brings bun.lock: the very next read answers bun, with no restart of the watch.
        fs::write(dir.path.join("bun.lock"), "").unwrap();
        assert_eq!(package_manager_at(&dir.path).lockfile, Some("bun.lock"));
        // A directory that cannot be read is npm, the same as an empty one.
        assert_eq!(package_manager_at(&dir.path.join("missing")).manager, "npm");
    }
}
