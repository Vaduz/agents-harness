//! The copies of seeds that left the ledger's units: the ones to delete and the ones to leave (→
//! docs/decisions/sync.md#外した-seed-の写しは手を入れていなければ消す).
//!
//! A copy that still equals a version the seed had was placed by the harness and nobody edited it, so it is deleted. A copy
//! that equals none of them was edited (or is the repository's own file under the same name), so it is neither rewritten nor
//! deleted; it is reported, with the file that the harness manages in its place.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use super::paths::{safe_rel, through_symlink};
use crate::delivery::template_ledger::blob_of;
use crate::delivery::template_ledger::ledger::Retired;
use crate::delivery::tree::is_symlink;
use crate::msg;

/// What the retired seeds leave in a clone.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Leftover {
    /// Paths to delete (regular files that equal a past version).
    pub delete: Vec<String>,
    /// The lines that report the copies left (the path, and the managed file in its place).
    pub kept: Vec<String>,
}

/// Looks at the clone `root` for the copies of `retired`. A path that is unsafe (absolute, `..`, inside `.git`), a symlink,
/// a path through a symlink, and a path that is not a regular file are not looked at. A copy of a seed of a unit in `declined` (the
/// units this clone declined) is never deleted, even when it equals a past version; it is listed. `delivered` are the paths that this
/// version delivers: a copy at such a path is never deleted here (the delivery decides).
pub fn leftover(root: &Path, retired: &[Retired], delivered: &HashSet<&str>, declined: &[String]) -> Leftover {
    let nothing = HashSet::new();
    let mut out = Leftover::default();
    for item in retired {
        let rel = item.path.as_str();
        if !safe_rel(rel) || delivered.contains(rel) || through_symlink(root, rel, &nothing) {
            continue;
        }
        let target = root.join(rel);
        if is_symlink(&target) || !target.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&target) else { continue };
        let declined_here = item.unit.as_ref().is_some_and(|unit| declined.contains(unit));
        if item.blobs.contains(&blob_of(&bytes)) && !declined_here {
            out.delete.push(rel.to_string());
        } else {
            out.kept.push(match &item.replaced_by {
                Some(managed) => msg!(
                    "sync.kept_seed_replaced",
                    "{rel}（ハーネスが管理するファイル: {managed}）",
                    rel = rel,
                    managed = managed
                ),
                None => rel.to_string(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "old seed\n";

    fn item(path: &str, replaced_by: Option<&str>) -> Retired {
        Retired {
            path: path.to_string(),
            unit: Some("u".to_string()),
            replaced_by: replaced_by.map(str::to_string),
            blobs: vec![blob_of(OLD.as_bytes())],
        }
    }

    fn clone_with(files: &[(&str, &str)]) -> crate::tempdir::TempDir {
        let dir = crate::tempdir::TempDir::new("plan-seeds-").expect("temp dir");
        for (rel, text) in files {
            let path = dir.path.join(rel);
            fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            fs::write(path, text).expect("write");
        }
        dir
    }

    // A copy equal to a past version is deleted; an edited copy is left and reported with the managed file; a missing
    // copy and a directory are not looked at (the failing examples are the edited copy, and the paths that must not be
    // deleted).
    #[test]
    fn an_unedited_copy_is_deleted_and_an_edited_copy_is_left_and_reported() {
        let dir = clone_with(&[("a.yml", OLD), ("b.yml", "edited\n"), ("d/x", "x")]);
        let retired = [
            item("a.yml", None),
            item("b.yml", Some("managed.yml")),
            item("absent.yml", None),
            item("d", None),
        ];
        let found = leftover(&dir.path, &retired, &HashSet::new(), &[]);
        assert_eq!(found.delete, ["a.yml"]);
        assert_eq!(found.kept.len(), 1);
        assert!(
            found.kept[0].starts_with("b.yml") && found.kept[0].contains("managed.yml"),
            "{:?}",
            found.kept
        );
    }

    // A copy of a unit the clone declined is listed even when it equals a past version; without the declining it is deleted.
    #[test]
    fn a_copy_of_a_declined_unit_is_never_deleted() {
        let dir = clone_with(&[("a.yml", OLD)]);
        let retired = [item("a.yml", None)];
        let declined = vec!["u".to_string()];
        let found = leftover(&dir.path, &retired, &HashSet::new(), &declined);
        assert!(found.delete.is_empty() && found.kept.len() == 1, "{found:?}");
        let found = leftover(&dir.path, &retired, &HashSet::new(), &["other".to_string()]);
        assert_eq!(found.delete, ["a.yml"]);
    }

    #[test]
    fn a_path_that_is_delivered_or_unsafe_or_a_symlink_is_never_deleted() {
        let dir = clone_with(&[("a.yml", OLD), ("real.yml", OLD)]);
        #[cfg(unix)]
        std::os::unix::fs::symlink("real.yml", dir.path.join("link.yml")).expect("symlink");
        let retired = [item("a.yml", None), item("../out.yml", None), item("link.yml", None)];
        let delivered: HashSet<&str> = ["a.yml"].into();
        let found = leftover(&dir.path, &retired, &delivered, &[]);
        assert_eq!(found, Leftover::default());
        // The same clone without the delivered path deletes the copy.
        let found = leftover(&dir.path, &retired, &HashSet::new(), &[]);
        assert_eq!(found.delete, ["a.yml"]);
    }
}
