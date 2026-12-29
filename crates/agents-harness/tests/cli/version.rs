//! Decision table for `version` alone: the pinned version, the installed one and the one that is running.

use crate::common::{self, ClosedMise, DerivedTree, repo_root, run_in, text};

#[test]
fn version_in_harness_repo() {
    let done = run_in(&repo_root(), &["version"]);
    assert_eq!(done.status.code(), Some(0));
    let out = text(&done.stdout);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "not 3 lines: {out}");
    assert!(
        lines[0].starts_with("固定したバージョン: 無い（ハーネスのリポジトリ"),
        "{out}"
    );
    assert!(
        lines[1].starts_with(&format!(
            "入っているバージョン: agents-harness {}",
            env!("CARGO_PKG_VERSION")
        )),
        "{out}"
    );
    assert!(lines[2].starts_with("起動している package: agents-harness"), "{out}");
}

#[test]
fn version_in_derived_tree() {
    let Some(mise) = ClosedMise::new("version") else {
        eprintln!("no mise, so version of the derived clone is not run");
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.0");
    // Failing example: if the pinned version is not installed, print the reason it is not installed.
    let missing = text(&tree.run(None, &["version"]).stdout);
    let lines: Vec<&str> = missing.lines().collect();
    assert_eq!(lines.len(), 3, "{missing}");
    assert_eq!(lines[0], format!("固定したバージョン: v0.0.0（{}）", common::CONF_D));
    assert!(
        lines[1].starts_with("入っているバージョン: 入っていない（"),
        "{missing}"
    );
    // Passing example: if it is installed in the install location, print that version and the install location. If
    // launched from outside the install location, say so.
    let placed = mise.install("v0.0.0");
    let outside = text(&tree.run(None, &["version"]).stdout);
    let lines: Vec<&str> = outside.lines().collect();
    let want = format!(
        "入っているバージョン: agents-harness {}（インストール先 {}）",
        env!("CARGO_PKG_VERSION"),
        placed.parent().unwrap().display()
    );
    assert_eq!(lines[1], want, "{outside}");
    assert!(
        lines[2].ends_with("固定したバージョンの実行ファイルではない（エージェントのペインなら .agents/harness/bin/bootstrap restart --resume で再起動する。ほかのターミナルでは .agents/harness/bin/bootstrap のパスで実行する）"),
        "{outside}"
    );
    let inside = text(&tree.run(Some(&placed), &["version"]).stdout);
    assert!(
        !inside.contains("固定したバージョンの実行ファイルではない"),
        "the note is added even when started from the install location: {inside}"
    );
}
