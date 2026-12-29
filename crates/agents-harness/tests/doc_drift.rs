//! Decision table for co-change drift (`harness drift`), for the cases run against a temporary git history (the
//! threshold cutoff and a renamed document). Splitting into sections and extracting reference
//! paths are covered by the crate's unit tests (the tests in src/doc/doc_drift.rs).

mod common;
mod doc_tree;

use std::path::Path;

use common::{git, write};
use doc_tree::Tree;

/// A history that touches only code.ts many times (the document is fixed together only the first time = 3 drifts).
fn history() -> Tree {
    let tree = Tree::new(&[], "[docs]\ndrift_extensions = [\"ts\"]\ndrift_exclude = []\n");
    let root = &tree.root;
    write(root, "docs/a.md", "# 節\n\n`code.ts` を読む。\n");
    write(root, "code.ts", "0\n");
    commit(root, "init", &["docs/a.md", "code.ts"]);
    for number in 1..4 {
        write(root, "code.ts", &format!("{number}\n"));
        commit(root, &format!("c{number}"), &["code.ts"]);
    }
    tree
}

fn commit(root: &Path, message: &str, paths: &[&str]) {
    let mut add = vec!["add", "--"];
    add.extend_from_slice(paths);
    git(root, &add);
    let mut args = vec![
        "-c",
        "user.email=cases@example.invalid",
        "-c",
        "user.name=cases",
        "commit",
        "-q",
        "-m",
        message,
        "--",
    ];
    args.extend_from_slice(paths);
    git(root, &args);
}

/// `[docs] enabled = false` makes drift say that it checks nothing and print no section. With `true`, and without
/// the key, the section is printed (the pair).
#[test]
fn switch() {
    let tree = history();
    for (key, listed) in [("enabled = false\n", false), ("enabled = true\n", true), ("", true)] {
        tree.config(&format!(
            "[docs]\n{key}drift_extensions = [\"ts\"]\ndrift_exclude = []\n"
        ));
        let stdout = tree.stdout("drift", &["--min", "1"]);
        let want: &[&str] = if listed { &["3"] } else { &[] };
        assert_eq!(missed(&stdout), want, "{key:?}: {stdout}");
        assert_eq!(
            stdout.contains("[docs] enabled = false なので、何もチェックしない"),
            !listed,
            "{key:?}: {stdout}"
        );
        if !listed {
            assert_eq!(stdout.lines().count(), 1, "one line: {stdout}");
        }
    }
}

/// In the output, the "number of times not fixed" on a section line.
fn missed(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter(|line| line.contains(".md:"))
        .map(|line| line.split('/').next().unwrap_or("").trim().to_string())
        .collect()
}

#[test]
fn threshold() {
    let tree = history();
    for (minimum, want) in [("3", vec!["3"]), ("4", vec![])] {
        let stdout = tree.stdout("drift", &["--min", minimum]);
        assert_eq!(missed(&stdout), want, "threshold --min {minimum}: {stdout}");
        let count = if want.is_empty() {
            "該当 0 節"
        } else {
            "該当 1 節"
        };
        assert!(stdout.contains(count), "{stdout}");
    }
}

/// A renamed document. History from before the move is counted too, so the drift stays at the 3 times they were
/// not fixed together.
#[test]
fn renamed_document() {
    let tree = history();
    let root = &tree.root;
    write(root, "code.ts", "4\n");
    write(root, "docs/a.md", "# 節\n\n`code.ts` を読む。直した。\n");
    commit(root, "c4", &["docs/a.md", "code.ts"]);
    git(root, &["mv", "docs/a.md", "docs/b.md"]);
    let args = [
        "-c",
        "user.email=cases@example.invalid",
        "-c",
        "user.name=cases",
        "commit",
        "-q",
        "-m",
        "移す",
        "--",
        "docs/a.md",
        "docs/b.md",
    ];
    git(root, &args);
    let stdout = tree.stdout("drift", &["--min", "1"]);
    assert_eq!(
        missed(&stdout),
        vec!["3"],
        "the history from before the rename of a renamed document is not counted: {stdout}"
    );
}
