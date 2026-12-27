//! The lines a diff adds, per file (the reading itself is `crate::git_diff`).

use std::collections::{BTreeMap, BTreeSet};

use crate::git_diff::{self, Line};

/// File → the line numbers (in the new file) that the diff adds or changes. A deleted file has none. The diff has to be
/// made with `git_diff::FORM`.
pub fn added_lines(diff: &str) -> BTreeMap<String, BTreeSet<u32>> {
    let mut files: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    let mut current: Option<&str> = None;
    git_diff::read(diff, |line| match line {
        Line::File(name) => current = Some(name),
        Line::Added { number, .. } => {
            if let Some(name) = current {
                files.entry(name.to_string()).or_default().insert(number);
            }
        }
        Line::Outside(_) => {}
    });
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_added_and_changed_lines_per_file() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3,0 +4,2 @@ fn x\n+a\n+b\n@@ -10 +12 @@\n-c\n+d\n@@ -20,2 +22,0 @@\n-e\n-f\n";
        let files = added_lines(diff);
        assert_eq!(files["src/a.rs"], BTreeSet::from([4, 5, 12]));
    }
}
