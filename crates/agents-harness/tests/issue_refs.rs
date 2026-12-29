//! Decision table for issue-refs (→ docs/development.md#決定の記録の保存先と-1-件の形式).
//!
//! In a temporary directory it builds a stand-in for the harness repository (a git clone that holds only the crate's
//! Cargo.toml and some files) and launches issue-refs of the built binary. It holds failing examples and passing
//! examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ). The form of the
//! pattern itself is checked by the crate's unit tests (crates/agents-harness/src/devtools/issue_refs.rs).

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Output;

use common::subcommand::{expect_exit, harness_repo, non_harness_clone, run_in_real_repo, run_subcommand};
use common::{Scratch, git, text, write};

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "issue-refs", args)
}

#[test]
fn a_tracked_reference_stops_and_no_gate_only_lists() {
    // Failing example: a tracked file names an Issue. Passing example: the same clone with `--no-gate`.
    let scratch = Scratch::new("issue-refs-hit");
    let root = harness_repo(
        &scratch,
        &[("docs/a.md", "# a\n\n決めた（#12）。\n"), ("src/b.rs", "// ok\n")],
    );
    let done = run(&root, &[]);
    let out = expect_exit(&done, 1);
    assert!(out.contains("docs/a.md:3  #12"), "{out}");
    assert!(!out.contains("src/b.rs"), "{out}");
    assert!(text(&done.stderr).contains("決定の記録"), "{}", text(&done.stderr));
    let listed = expect_exit(&run(&root, &["--no-gate"]), 0);
    assert!(listed.contains("docs/a.md:3  #12"), "{listed}");
    assert!(listed.contains("1 件"), "{listed}");
}

#[test]
fn a_tree_without_references_passes() {
    // Passing example: forms that look similar do not count.
    let scratch = Scratch::new("issue-refs-clean");
    let root = harness_repo(
        &scratch,
        &[
            ("docs/a.md", "[x](./b.md#4-つの値) と &#39; と #NNN と #12px\n"),
            ("src/c.sh", "#!/bin/sh\n# comment\n"),
        ],
    );
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("0 件"), "{out}");
}

#[test]
fn untracked_files_and_binary_files_are_not_read() {
    // Passing example: a reference in an untracked file, and in a file that is not UTF-8 text.
    let scratch = Scratch::new("issue-refs-untracked");
    let root = harness_repo(&scratch, &[]);
    write(&root, "notes.md", "(#12)\n");
    fs::write(root.join("blob.bin"), b"\xff\xfe #12 \xff").unwrap();
    git(&root, &["add", "--", "blob.bin"]);
    expect_exit(&run(&root, &[]), 0);
}

#[test]
fn an_excluded_file_is_not_read_and_a_look_alike_is() {
    // Passing example: the decision table of this check is excluded by its exact path. Failing example: a file whose
    // name only starts with it is not.
    let scratch = Scratch::new("issue-refs-excluded");
    let root = harness_repo(&scratch, &[("crates/agents-harness/tests/issue_refs.rs", "// (#12)\n")]);
    expect_exit(&run(&root, &[]), 0);
    write(&root, "crates/agents-harness/tests/issue_refs.rs.bak", "// (#12)\n");
    git(&root, &["add", "--", "crates/agents-harness/tests/issue_refs.rs.bak"]);
    let out = expect_exit(&run(&root, &[]), 1);
    assert!(out.contains("issue_refs.rs.bak:1  #12"), "{out}");
}

#[test]
fn a_symlink_is_judged_at_its_target_only() {
    // Passing example: a tracked symlink to an excluded file. Failing example: a symlink to a file that is checked is
    // still reported, once, at the target.
    let scratch = Scratch::new("issue-refs-link");
    let root = harness_repo(&scratch, &[("crates/agents-harness/tests/issue_refs.rs", "// (#12)\n")]);
    symlink("crates/agents-harness/tests/issue_refs.rs", root.join("a.rs")).unwrap();
    git(&root, &["add", "a.rs"]);
    expect_exit(&run(&root, &[]), 0);
    write(&root, "b.md", "(#12)\n");
    symlink("b.md", root.join("c.md")).unwrap();
    git(&root, &["add", "b.md", "c.md"]);
    let out = expect_exit(&run(&root, &[]), 1);
    assert!(out.contains("b.md:1  #12") && !out.contains("c.md"), "{out}");
}

#[test]
fn usage_errors_and_other_trees_exit_with_2() {
    let scratch = Scratch::new("issue-refs-usage");
    let root = harness_repo(&scratch, &[]);
    for args in [&["--bogus"][..], &["--no-gate", "x"][..]] {
        let done = run(&root, args);
        expect_exit(&done, 2);
        assert!(text(&done.stderr).contains("使い方: issue-refs"), "{args:?}");
    }
    // Not a harness repository (no crate manifest).
    let other = non_harness_clone(&scratch);
    expect_exit(&run(&other, &[]), 2);
}

#[test]
fn the_real_repository_has_no_references() {
    // The references have been replaced by the decision records, so the real clone passes in the stopping form (exit 0
    // without `--no-gate`) and the listing counts none.
    let scratch = Scratch::new("issue-refs-real");
    let done = run_in_real_repo(&scratch, &["issue-refs"]);
    let out = expect_exit(&done, 0);
    assert!(out.starts_with("Issue 番号の参照 "), "{out}");
    assert!(out.contains("0 件"), "{out}");
}
