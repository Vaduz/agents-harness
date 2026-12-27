//! What the two reviews of the tracked files (`issue-refs` and `comment-language`) share: the argument `--no-gate`, the rows
//! of the paths left out, the loop over the files, and the end of the report. What is found in a file and the sentences
//! of the report are each review's own.

use std::fs;
use std::path::Path;

use crate::languages;

/// `Some(true)` (stop on a finding) without arguments, `Some(false)` for `--no-gate` alone, None for anything else.
pub(super) fn parse_gate(args: &[String]) -> Option<bool> {
    match args {
        [] => Some(true),
        [flag] if flag == "--no-gate" => Some(false),
        _ => None,
    }
}

/// Whether the row `path` of a table of paths left out covers `rel`: the file itself, or, for a row that ends with `/`,
/// everything under that directory. Both are relative to the root of the repository.
pub(super) fn covers(path: &str, rel: &str) -> bool {
    rel == path || (path.ends_with('/') && rel.starts_with(path))
}

/// What `find` finds in the tracked files of `root` that `left_out` does not name, each with its path. A symbolic link is
/// not followed: what it points to is judged at its own path. A file that is not UTF-8 text is skipped.
pub(super) fn scan<T>(
    root: &Path,
    left_out: impl Fn(&str) -> bool,
    find: impl Fn(&str, &str) -> Vec<T>,
) -> Result<Vec<(String, T)>, String> {
    let (listed, _) = languages::split_tracked(root, &[], 120).ok_or("git ls-files が失敗した")?;
    let mut hits = Vec::new();
    for rel in listed {
        if left_out(&rel) {
            continue;
        }
        let path = root.join(&rel);
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_symlink()) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        hits.extend(find(&rel, &text).into_iter().map(|hit| (rel.clone(), hit)));
    }
    Ok(hits)
}

/// Prints the headline and one indented row per finding. With the gate on and a finding, prints `fix` to the error output
/// and returns 1; otherwise 0.
pub(super) fn report(headline: &str, rows: &[String], gate: bool, fix: impl FnOnce() -> String) -> i32 {
    println!("{headline}");
    for row in rows {
        println!("  {row}");
    }
    if gate && !rows.is_empty() {
        eprintln!("{}", fix());
        return 1;
    }
    0
}

/// The decision table (the loop over the files is checked by the cases that launch the two reviews).
#[cfg(test)]
mod tests {
    use super::*;

    /// The arguments: none and `--no-gate` are read; anything else is not.
    #[test]
    fn parses_only_the_known_arguments() {
        assert_eq!(parse_gate(&[]), Some(true));
        assert_eq!(parse_gate(&["--no-gate".to_string()]), Some(false));
        assert_eq!(parse_gate(&["--gate".to_string()]), None);
        assert_eq!(parse_gate(&["--no-gate".to_string(), "x".to_string()]), None);
    }

    /// Passing examples: the file itself and a file under a directory row. Failing examples: a longer name, and a file
    /// beside the directory.
    #[test]
    fn a_row_covers_a_file_or_what_is_under_a_directory() {
        assert!(covers("a/b.rs", "a/b.rs"));
        assert!(covers("a/", "a/b.rs"));
        assert!(!covers("a/b.rs", "a/b.rs.bak"));
        assert!(!covers("a/b", "a/b/c.rs"));
        assert!(!covers("a/", "ab/c.rs"));
    }
}
