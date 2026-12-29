//! Decision table for help-comments (→ docs/decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す).
//!
//! In a temporary directory it builds a stand-in for the harness repository (a git clone that holds the crate's
//! Cargo.toml and a copy of the real `cli.rs`) and launches help-comments of the built binary. It holds failing examples and
//! passing examples in pairs (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ). The comparison
//! and the rewrite themselves are checked by the crate's unit tests (crates/agents-harness/src/devtools/help_comments.rs).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::subcommand::{expect_exit_with_stderr, harness_repo, non_harness_clone, run_in_real_repo, run_subcommand};
use common::{Scratch, repo_root, text, write};

const CLI: &str = "crates/agents-harness/src/cli.rs";

fn real_cli() -> String {
    fs::read_to_string(repo_root().join(CLI)).unwrap()
}

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "help-comments", args)
}

/// A stand-in whose `cli.rs` comments are written by `--write` from the `-h` output the stand-in itself gives. The document
/// references in `-h` (`{ref:...}`) are drawn by what files the clone holds, so a copy of the real comments does not match
/// here. Returns the root and the written source.
fn written_repo(scratch: &Scratch) -> (PathBuf, String) {
    let root = harness_repo(scratch, &[(CLI, &real_cli())]);
    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    let source = fs::read_to_string(root.join(CLI)).unwrap();
    (root, source)
}

#[test]
fn a_copy_that_matches_passes_and_one_changed_character_fails() {
    // Passing example: the comments `--write` wrote. Failing example: one character of a copy is changed, and the report
    // names the subcommand and the first line that differs. After `--write` the check passes again.
    let scratch = Scratch::new("help-comments-edit");
    let (root, source) = written_repo(&scratch);
    let (out, _) = expect_exit_with_stderr(&run(&root, &[]), 0);
    assert!(out.contains("のコメントが -h の出力と一致"), "{out}");

    let from = "// version — lists the pinned version";
    assert!(source.contains(from), "the written source has no marker line");
    write(
        &root,
        CLI,
        &source.replacen(from, "// version — lists the pinned versiom", 1),
    );
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("version のコメントが -h の出力と違う"), "{err}");
    assert!(err.contains("pinned versiom"), "{err}");

    let (out, _) = expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert!(out.contains("書き直した"), "{out}");
    assert_eq!(fs::read_to_string(root.join(CLI)).unwrap(), source);
    expect_exit_with_stderr(&run(&root, &[]), 0);
    let (out, _) = expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert!(out.contains("書き直す箇所は無い"), "{out}");
}

#[test]
fn a_missing_block_fails() {
    // Failing example: a subcommand's block is deleted. Passing example: `--write` puts it back.
    let scratch = Scratch::new("help-comments-missing");
    let (root, source) = written_repo(&scratch);
    let (head, rest) = source
        .split_once("        // harness lint -h\n")
        .expect("there is no lint block");
    let (_, tail) = rest.split_once("        \"lint\" =>").expect("there is no lint line");
    write(&root, CLI, &format!("{head}        \"lint\" =>{tail}"));
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("lint の行の真上に -h のコピーのコメントが無い"), "{err}");
    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert_eq!(fs::read_to_string(root.join(CLI)).unwrap(), source);
}

#[test]
fn usage_errors_and_other_trees_exit_with_2() {
    let scratch = Scratch::new("help-comments-usage");
    let root = harness_repo(&scratch, &[(CLI, &real_cli())]);
    for args in [&["--bogus"][..], &["--write", "x"][..]] {
        let done = run(&root, args);
        expect_exit_with_stderr(&done, 2);
        assert!(text(&done.stderr).contains("使い方: help-comments"), "{args:?}");
    }
    // Not a harness repository (no crate manifest).
    let other = non_harness_clone(&scratch);
    expect_exit_with_stderr(&run(&other, &[]), 2);
}

#[test]
fn a_clone_without_the_source_exits_with_1() {
    // Failing example: the harness repository has no cli.rs to read.
    let scratch = Scratch::new("help-comments-nosource");
    let root = harness_repo(&scratch, &[(CLI, "")]);
    fs::remove_file(root.join(CLI)).unwrap();
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("を読めない"), "{err}");
}

#[test]
fn the_real_repository_matches() {
    // The real clone passes in the check form, and `--write` is not needed.
    let scratch = Scratch::new("help-comments-real");
    let done = run_in_real_repo(&scratch, &["help-comments"]);
    let (out, _) = expect_exit_with_stderr(&done, 0);
    assert!(out.contains("のコメントが -h の出力と一致"), "{out}");
}
