//! The git state the decision to upgrade reads (an operation in progress, the paths with uncommitted changes), and the
//! paths the harness touches.

use std::collections::BTreeSet;
use std::path::Path;

use super::GIT_TIMEOUT;
use crate::agents::sync::plan::record::read_record;
use crate::{delivery, git_status, pin, process};

/// The paths the harness touches (for deciding whether the clone is dirty, and the targets of the commit): the list
/// delivered before, the merged wiring, the pin file, and conf.d. If the record cannot be read, the list delivered
/// before is treated as empty (the stopping side is left to the upgrading `sync --to`, and its reason is put in the
/// notice).
pub(super) fn harness_paths(root: &Path) -> Vec<String> {
    let merged: Vec<String> =
        delivery::list::ledger().map_or_default(|ledger| ledger.merge.into_iter().map(|item| item.to).collect());
    let recorded = read_record(root).ok().flatten().unwrap_or_default();
    let all: BTreeSet<String> = recorded
        .into_iter()
        .chain(merged)
        .chain([pin::PATH.to_string(), pin::CONF_D.to_string()])
        .collect();
    all.into_iter().collect()
}

/// The copies of the seeds that left the units and that are gone from the working tree now (the sync of the upgrade deleted them;
/// a copy that still exists was edited or belongs to a declined unit, and is the user's, so it is neither staged nor committed).
fn deleted_retired_seeds(root: &Path) -> Vec<String> {
    delivery::retired_seeds::bundled()
        .into_iter()
        .map(|item| item.path)
        .filter(|rel| std::fs::symlink_metadata(root.join(rel)).is_err())
        .collect()
}

/// Those of `paths` that have uncommitted changes (staged or unstaged, or a new untracked file).
pub(super) fn changed(root: &Path, paths: &[String]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["status", "--porcelain", "-z", "--untracked-files=all", "--"];
    args.extend(paths.iter().map(String::as_str));
    let Some(done) = process::git::git_in(root, &args, GIT_TIMEOUT).filter(process::Done::success) else {
        return Vec::new();
    };
    let found: BTreeSet<String> = git_status::parse_nul(&done.stdout)
        .iter()
        .flat_map(git_status::Entry::paths)
        .map(str::to_string)
        .collect();
    found.into_iter().collect()
}

/// The paths that the upgrade changed: the paths touched before and after the sync, narrowed to the ones that are
/// uncommitted now.
pub(super) fn touched_paths(root: &Path, before: Vec<String>) -> Vec<String> {
    let after: BTreeSet<String> = before
        .into_iter()
        .chain(harness_paths(root))
        .chain(deleted_retired_seeds(root))
        .collect();
    changed(root, &after.into_iter().collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::auto::fixture::Repo;
    use std::fs;

    // The copies of retired seeds that sync deleted are touched by the upgrade (so the commit takes the deletion); a copy that is
    // still there (edited, or of a declined unit) is not.
    #[test]
    fn deleted_retired_seeds_are_touched_and_the_remaining_ones_are_not() {
        let repo = Repo::new();
        let all = deleted_retired_seeds(&repo.root);
        assert!(all.iter().any(|rel| rel == ".github/dependabot.yml"), "{all:?}");
        let kept = ".github/workflows/checks.yml";
        fs::create_dir_all(repo.root.join(".github/workflows")).unwrap();
        fs::write(repo.root.join(kept), "mine\n").unwrap();
        let found = deleted_retired_seeds(&repo.root);
        assert!(!found.iter().any(|rel| rel == kept), "{found:?}");
        assert_eq!(found.len() + 1, all.len());
    }

    // A staged rename touches both paths. (The `-z` record of the old path has no status columns; it used to be read as an entry of its own with its first three characters cut off, so
    // the old path came out as `DME.md` for `README.md`, and the commit could not take the deletion by its name.)
    #[test]
    fn changed_gives_both_paths_of_a_staged_rename() {
        let repo = Repo::new();
        repo.git(&["mv", "README.md", "DOCS.md"]);
        let found = changed(&repo.root, &["README.md".to_string(), "DOCS.md".to_string()]);
        assert_eq!(found, vec!["DOCS.md".to_string(), "README.md".to_string()]);
    }

    #[test]
    fn changed_reads_unreadable_names() {
        // A non-UTF-8 name is also listed under its replacement-character name without stopping.
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let repo = Repo::new();
            let name = std::ffi::OsStr::from_bytes(b"bad\xff.md");
            fs::write(repo.root.join(name), "x\n").unwrap();
            let found = changed(&repo.root, &["README.md".to_string(), ".".to_string()]);
            assert_eq!(found, vec!["bad\u{fffd}.md".to_string()]);
        }
    }
}
