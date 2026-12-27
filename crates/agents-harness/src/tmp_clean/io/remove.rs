//! Removing one working directory.

use std::fs;
use std::path::Path;

/// Removes `clone/tmp/<name>`. Only a real directory directly under a `tmp` that is itself a real directory is removed: the path is looked at again here, so a directory that became a link since it was read is not followed.
/// `remove_dir_all` removes a link inside by itself and does not follow it.
pub fn remove(clone: &Path, name: &str) -> Result<(), String> {
    let single = Path::new(name).components().count() == 1 && !name.contains('/') && name != "." && name != "..";
    if !single {
        return Err(format!("{name} is not a single name"));
    }
    let tmp = clone.join("tmp");
    let is_dir = |path: &Path| fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir());
    let target = tmp.join(name);
    if !is_dir(&tmp) || !is_dir(&target) {
        return Err(format!("{} is not a real directory", target.display()));
    }
    fs::remove_dir_all(&target).map_err(|why| format!("{}: {why}", target.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn a_real_directory_goes_with_what_is_in_it_and_a_link_inside_is_removed_without_being_followed() {
        let scratch = TempDir::new("tmp-clean-remove-").unwrap();
        let clone = scratch.path.join("clone");
        let outside = scratch.path.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("precious"), "p").unwrap();
        fs::create_dir_all(clone.join("tmp/claude-aaaaaaaa-x/sub")).unwrap();
        fs::write(clone.join("tmp/claude-aaaaaaaa-x/sub/f"), "f").unwrap();
        std::os::unix::fs::symlink(&outside, clone.join("tmp/claude-aaaaaaaa-x/out")).unwrap();
        assert_eq!(remove(&clone, "claude-aaaaaaaa-x"), Ok(()));
        assert!(!clone.join("tmp/claude-aaaaaaaa-x").exists());
        assert!(
            outside.join("precious").exists(),
            "what the link pointed at is untouched"
        );
    }

    #[test]
    fn a_link_a_missing_name_and_a_name_that_leaves_tmp_are_refused() {
        let scratch = TempDir::new("tmp-clean-remove-").unwrap();
        let clone = scratch.path.join("clone");
        let outside = scratch.path.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("precious"), "p").unwrap();
        fs::create_dir_all(clone.join("tmp")).unwrap();
        std::os::unix::fs::symlink(&outside, clone.join("tmp/claude-aaaaaaaa-link")).unwrap();
        for name in [
            "claude-aaaaaaaa-link",
            "claude-aaaaaaaa-none",
            "../outside",
            "a/b",
            "..",
            ".",
        ] {
            assert!(remove(&clone, name).is_err(), "{name}");
        }
        assert!(outside.join("precious").exists());
        // A `tmp` that is a link is not entered.
        let other = scratch.path.join("other");
        fs::create_dir_all(&other).unwrap();
        std::os::unix::fs::symlink(&outside, other.join("tmp")).unwrap();
        assert!(remove(&other, "precious").is_err());
        assert!(outside.join("precious").exists());
    }
}
