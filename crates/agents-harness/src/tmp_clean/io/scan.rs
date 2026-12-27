//! Reading the entries directly under a clone's `tmp/`.

use std::fs;
use std::path::Path;

use crate::process::git::git_in;
use crate::tmp_clean::core::judge::{Entry, Kind, Owner};
use crate::tmp_clean::core::name;

/// Whether git tracks any file under `tmp/<name>` of `clone`. A git that cannot answer counts as tracked, so that a doubt keeps the directory.
fn tracked(clone: &Path, name: &str) -> bool {
    let path = format!("tmp/{name}");
    match git_in(clone, &["ls-files", "-z", "--", &path], 20) {
        Some(done) if done.success() => !done.stdout.is_empty(),
        _ => true,
    }
}

/// The entries directly under `clone/tmp`, by name. `owner_of` gives the owner for a prefix of 8 characters. A `tmp` that is missing is no entry; one that is a link or not a directory is an Err (nothing is read through it).
pub fn read(clone: &Path, owner_of: &dyn Fn(&str) -> Owner) -> Result<Vec<Entry>, String> {
    let tmp = clone.join("tmp");
    let Ok(meta) = fs::symlink_metadata(&tmp) else {
        return Ok(Vec::new());
    };
    if !meta.file_type().is_dir() {
        return Err(format!("{} is not a directory (a link is not followed)", tmp.display()));
    }
    let mut entries: Vec<Entry> = fs::read_dir(&tmp)
        .map_err(|why| format!("{}: {why}", tmp.display()))?
        .flatten()
        .map(|entry| {
            let file_name = entry.file_name().to_string_lossy().to_string();
            let kind = match entry.file_type() {
                Ok(kind) if kind.is_dir() => Kind::Directory,
                Ok(kind) if kind.is_symlink() => Kind::Link,
                _ => Kind::Other,
            };
            let owned = name::parse(&file_name);
            Entry {
                tracked: kind == Kind::Directory && owned.is_some() && tracked(clone, &file_name),
                owner: owned.map_or(Owner::Ended, |(prefix, _)| owner_of(&prefix)),
                name: file_name,
                kind,
            }
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn git(dir: &Path, args: &[&str]) {
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    #[test]
    fn the_entries_are_read_with_their_kind_their_tracking_and_their_owner() {
        let scratch = TempDir::new("tmp-clean-scan-").unwrap();
        let clone = scratch.path.join("clone");
        fs::create_dir_all(clone.join("tmp/claude-aaaaaaaa-gone")).unwrap();
        fs::create_dir_all(clone.join("tmp/claude-bbbbbbbb-kept")).unwrap();
        fs::create_dir_all(clone.join("tmp/2026-11-13-notes")).unwrap();
        fs::write(clone.join("tmp/claude-aaaaaaaa-gone/a.txt"), "a").unwrap();
        fs::write(clone.join("tmp/claude-bbbbbbbb-kept/keep.md"), "k").unwrap();
        fs::write(clone.join("tmp/file"), "f").unwrap();
        std::os::unix::fs::symlink("/etc", clone.join("tmp/claude-cccccccc-link")).unwrap();
        git(&clone, &["init", "-q", "."]);
        git(&clone, &["add", "-f", "tmp/claude-bbbbbbbb-kept/keep.md"]);
        let owner = |prefix: &str| {
            if prefix == "aaaaaaaa" {
                Owner::Ended
            } else {
                Owner::Alive
            }
        };
        let read = read(&clone, &owner).unwrap();
        let row = |name: &str| read.iter().find(|entry| entry.name == name).unwrap().clone();
        assert_eq!(
            read.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(),
            [
                "2026-11-13-notes",
                "claude-aaaaaaaa-gone",
                "claude-bbbbbbbb-kept",
                "claude-cccccccc-link",
                "file"
            ]
        );
        assert_eq!(
            (
                row("claude-aaaaaaaa-gone").kind,
                row("claude-aaaaaaaa-gone").tracked,
                row("claude-aaaaaaaa-gone").owner
            ),
            (Kind::Directory, false, Owner::Ended)
        );
        assert!(row("claude-bbbbbbbb-kept").tracked, "git tracks a file in it");
        assert_eq!(row("claude-cccccccc-link").kind, Kind::Link, "a link is not followed");
        assert_eq!(row("file").kind, Kind::Other);
        // A name with no owner is not looked up in git.
        assert!(!row("2026-11-13-notes").tracked);
    }

    #[test]
    fn a_missing_tmp_has_no_entries_and_a_link_or_a_file_in_its_place_is_refused() {
        let scratch = TempDir::new("tmp-clean-scan-").unwrap();
        let none = |_: &str| Owner::Ended;
        let bare = scratch.path.join("bare");
        fs::create_dir_all(&bare).unwrap();
        assert_eq!(read(&bare, &none), Ok(Vec::new()));
        let linked = scratch.path.join("linked");
        fs::create_dir_all(&linked).unwrap();
        std::os::unix::fs::symlink("/etc", linked.join("tmp")).unwrap();
        assert!(read(&linked, &none).is_err());
        let file = scratch.path.join("file");
        fs::create_dir_all(&file).unwrap();
        fs::write(file.join("tmp"), "x").unwrap();
        assert!(read(&file, &none).is_err());
    }
}
