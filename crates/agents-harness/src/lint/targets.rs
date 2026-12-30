//! What `harness lint` is asked to look at: the arguments that are paths, `--max-files`, the files that exist, and the count
//! compared with the limit.

use std::path::Path;

use crate::{languages, msg, named_paths};

pub(super) fn parse_max_files(args: &[String]) -> usize {
    let Some(index) = args.iter().position(|arg| arg == "--max-files") else {
        return 0;
    };
    args.get(index + 1)
        .and_then(|value| value.trim().parse::<i64>().ok())
        .map_or(0, |value| value.max(0) as usize)
}

/// Arguments passed as paths. The value of `--max-files` is skipped.
pub(super) fn positional(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for token in args {
        if skip {
            skip = false;
            continue;
        }
        if token == "--max-files" {
            skip = true;
            continue;
        }
        if !token.starts_with('-') {
            out.push(token.clone());
        }
    }
    out
}

/// Names on standard error each given path that is no file under `root` (missing, or a real directory), and returns whether there
/// was one. The caller then runs nothing and ends with 1: what was not looked at is not a pass. A path without a text of its own
/// (`named_paths::has_no_text`) is not named.
pub(super) fn report_unreadable(root: &Path, given: &[String]) -> bool {
    let mut found = false;
    for rel in given
        .iter()
        .filter(|rel| !root.join(rel).is_file() && !named_paths::has_no_text(root, rel))
    {
        eprintln!(
            "{rel}  [unreadable] {}",
            msg!("docs.unreadable", "ファイルを読み取れない")
        );
        found = true;
    }
    found
}

/// The paths to lint that exist as files. With no paths given, the tracked files; the count of tracked names that are not
/// UTF-8 is returned too (always 0 when paths are given).
pub(super) fn collect_targets(root: &Path, given: Vec<String>) -> (Vec<String>, usize) {
    let (paths, unreadable) = if given.is_empty() {
        languages::tracked_names(root)
    } else {
        (given, Vec::new())
    };
    let targets = paths.into_iter().filter(|rel| root.join(rel).is_file()).collect();
    (targets, unreadable.len())
}

/// The number of files actually passed to linters. A path that goes into two linters is counted as 2.
pub(super) fn count_passed(groups: &[(&'static str, Vec<String>)]) -> usize {
    groups.iter().map(|(_, files)| files.len()).sum()
}

/// Whether `total` is above `max_files`. 0 means no limit.
pub(super) fn over_limit(total: usize, max_files: usize) -> bool {
    max_files > 0 && total > max_files
}

#[cfg(test)]
mod tests {
    use super::*;

    // Over the limit only when a limit is set and the count is strictly above it (0 is no limit; equal to the limit still runs).
    #[test]
    fn over_limit_needs_a_limit_and_a_count_above_it() {
        assert!(over_limit(3, 2));
        assert!(!over_limit(2, 2));
        assert!(!over_limit(1, 2));
        assert!(!over_limit(1000, 0));
    }

    // A path that goes into two linters is counted as 2, because the count is of the files passed to linters.
    #[test]
    fn count_passed_counts_each_linter_separately() {
        let groups = vec![
            ("a", vec!["x".to_string(), "y".to_string()]),
            ("b", vec!["x".to_string()]),
        ];
        assert_eq!(count_passed(&groups), 3);
        assert_eq!(count_passed(&[]), 0);
    }

    // With paths given, only those that exist as files are targets and nothing is counted as unreadable.
    #[test]
    fn collect_targets_keeps_only_existing_files_from_given_paths() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let given = vec!["Cargo.toml".to_string(), "no-such-file".to_string(), "src".to_string()];
        let (targets, unreadable) = collect_targets(root, given);
        assert_eq!(targets, vec!["Cargo.toml".to_string()]);
        assert_eq!(unreadable, 0);
    }
}
