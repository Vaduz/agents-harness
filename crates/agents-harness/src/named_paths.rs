//! The one judgment about a path named on a command line that is no file but is no mistake either, shared by the commands
//! that read the named files (lint, ts-syntax, docs, terms, claims, markup). `git ls-files` lists such entries, so a script that
//! passes its output names them
//! (→ docs/decisions/architecture.md#余分な引数と読み取れない指定ファイルは通したことにしない).

use std::path::Path;

use crate::process::{self, git::ASK_TIMEOUT};

/// The named paths that a command reads: `given` without those that have no text. An empty answer for a non-empty `given`
/// means there is nothing to read, so the caller decides "were paths named" from `given`, not from the answer.
pub(crate) fn with_text(root: &Path, given: &[String]) -> Vec<String> {
    given.iter().filter(|rel| !has_no_text(root, rel)).cloned().collect()
}

/// Whether `rel` under `root` has no text of its own: a symlink whose target is a directory, or a submodule. A command
/// skips such a path without a finding. A real directory, a missing path and a symlink without a target are not skipped.
pub(crate) fn has_no_text(root: &Path, rel: &str) -> bool {
    let path = root.join(rel);
    if !path.is_dir() {
        return false;
    }
    path.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) || is_submodule(root, rel)
}

/// Whether the index of `root` records `rel` as a submodule. False when git cannot answer.
fn is_submodule(root: &Path, rel: &str) -> bool {
    process::git::ls_files(root, &["-z", "-s"], &[rel], ASK_TIMEOUT)
        .filter(process::Done::success)
        .is_some_and(|done| records_submodule(root, rel, &done.stdout))
}

/// `listed` is the output of `git ls-files -s -z`: `<mode> <object> <stage>\t<path>` per entry. The pathspec of a real
/// directory also lists what is under it, so the entry has to be `rel` itself.
fn records_submodule(root: &Path, rel: &str, listed: &str) -> bool {
    listed.split('\0').any(|entry| {
        entry
            .split_once('\t')
            .is_some_and(|(info, path)| info.starts_with("160000 ") && root.join(path) == root.join(rel))
    })
}

#[cfg(test)]
mod tests {
    use super::records_submodule;
    use std::path::Path;

    // Only the entry that is the named path itself, with the mode of a submodule, counts.
    #[test]
    fn a_submodule_is_the_named_entry_with_mode_160000() {
        let cases = [
            ("sub", "160000 abc 0\tsub\0", true),
            ("./sub/", "160000 abc 0\tsub\0", true),
            ("vendor", "160000 abc 0\tvendor/sub\0", false),
            ("dir", "100644 abc 0\tdir/a\0", false),
            ("sub", "120000 abc 0\tsub\0", false),
            ("sub", "", false),
        ];
        for (rel, listed, expected) in cases {
            assert_eq!(
                records_submodule(Path::new("/repo"), rel, listed),
                expected,
                "{rel} {listed:?}"
            );
        }
    }
}
