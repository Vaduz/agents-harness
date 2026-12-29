//! The rows that release-check and release-assets print: one checked item (`Row`), printing the rows with a mark, the
//! row for whether the working tree is clean, and the result of git they are built from.

use std::path::Path;

use crate::{git_status, process};

/// The time one git call may take (seconds). `ls-remote` asks the network, so it is not short; a git that does not answer is a failed call (`false`, no output), like a git that cannot be started.
const GIT_TIMEOUT: u64 = 60;

/// Result of git (whether it succeeded, standard output).
pub(super) fn git(root: &Path, args: &[&str]) -> (bool, String) {
    match process::git::git(args, root, GIT_TIMEOUT) {
        Some(done) => (done.success(), done.stdout),
        None => (false, String::new()),
    }
}

/// One checked item: whether it matches, and what was checked with the result.
#[derive(Debug, PartialEq)]
pub(super) struct Row {
    pub(super) ok: bool,
    pub(super) text: String,
}

impl Row {
    pub(super) fn new(ok: bool, text: impl Into<String>) -> Self {
        Self { ok, text: text.into() }
    }

    pub(super) fn pass(text: impl Into<String>) -> Self {
        Self::new(true, text)
    }

    pub(super) fn fail(text: impl Into<String>) -> Self {
        Self::new(false, text)
    }
}

/// Prints each row with a mark (✓ for a match, ✗ for a mismatch) and returns the number of mismatches.
pub(super) fn print_rows(rows: &[Row]) -> usize {
    for row in rows {
        println!("{} {}", if row.ok { '✓' } else { '✗' }, row.text);
    }
    rows.iter().filter(|row| !row.ok).count()
}

/// The row for whether the working tree is clean (`git status --porcelain` is empty; untracked files are also counted).
pub(super) fn worktree_row(root: &Path) -> Row {
    let status = git(root, &git_status::STATUS).1;
    let dirty: Vec<&str> = status.lines().filter(|line| !line.is_empty()).collect();
    match dirty.first() {
        None => Row::pass("ワーキングツリー: clean"),
        Some(first) => Row::fail(format!(
            "ワーキングツリー: clean でない（{} 件。{} など）",
            dirty.len(),
            first.trim()
        )),
    }
}

/// The first n characters (Python's `text[:n]`).
pub(super) fn head(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}
