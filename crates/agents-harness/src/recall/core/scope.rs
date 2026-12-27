//! What `harness recall import` takes in: which of the host's records are of the clones of the repository, and which are older than the kept time (→ docs/decisions/recall.md#前から在る会話の記録は手で取り込む).
//!
//! Pure: the paths and the times come in as arguments; nothing is read from the disk.

use std::path::{Path, PathBuf};

use crate::iso::DAY_MS;

/// The clone (the index in `roots`) that `cwd` is the root of or is under, by whole path components (`/w/repo2` is not under `/w/repo`). The deepest root wins when one clone is inside another.
pub fn root_of(cwd: &Path, roots: &[PathBuf]) -> Option<usize> {
    roots
        .iter()
        .enumerate()
        .filter(|(_, root)| cwd.starts_with(root))
        .max_by_key(|(_, root)| root.components().count())
        .map(|(at, _)| at)
}

/// Whether a record last written at `written_ms` is older than the kept time. `keep_days` of 0 keeps for ever, so nothing is old. The next sweep would remove the kept file of an old record at once, so it is not imported.
pub fn is_old(written_ms: i64, now_ms: i64, keep_days: u64) -> bool {
    keep_days > 0
        && now_ms.saturating_sub(written_ms) >= i64::try_from(keep_days).unwrap_or(i64::MAX).saturating_mul(DAY_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Vec<PathBuf> {
        ["/w/repo", "/w/repo2", "/w/repo/inner"]
            .iter()
            .map(PathBuf::from)
            .collect()
    }

    #[test]
    fn a_working_directory_is_of_the_clone_it_is_or_is_under_by_whole_components() {
        // Passing: the root itself, a directory under it, and the deeper of two roots.
        assert_eq!(root_of(Path::new("/w/repo"), &roots()), Some(0));
        assert_eq!(root_of(Path::new("/w/repo/crates/x"), &roots()), Some(0));
        assert_eq!(root_of(Path::new("/w/repo2/src"), &roots()), Some(1));
        assert_eq!(root_of(Path::new("/w/repo/inner/a"), &roots()), Some(2));
        // Failing: a name that only starts like a root, another repository, the parent, a scratch directory.
        for cwd in ["/w/repo3", "/w/repository", "/w", "/", "/tmp/claude/scratchpad", ""] {
            assert_eq!(root_of(Path::new(cwd), &roots()), None, "{cwd}");
        }
    }

    #[test]
    fn a_record_is_old_from_the_kept_days_on_and_never_when_nothing_is_removed() {
        let day = DAY_MS;
        let now = 400 * day;
        // Passing: younger than the time, and one day short of it.
        assert!(!is_old(now - 364 * day, now, 365));
        assert!(!is_old(now, now, 365));
        // Failing: the time has passed.
        assert!(is_old(now - 365 * day, now, 365));
        assert!(is_old(0, now, 365));
        // 0 keeps for ever.
        assert!(!is_old(0, now, 0));
    }
}
