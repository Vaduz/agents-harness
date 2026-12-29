//! Decision table for comment-language (→ docs/development.md#コードのコメントは英語だけで書く).
//!
//! In a temporary directory it builds a stand-in for the harness repository (a git clone that holds only the crate's
//! Cargo.toml and some files) and launches comment-language of the built binary. It holds failing examples and passing
//! examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ). What counts as a
//! comment, as a message and as Japanese is checked by the crate's unit tests
//! (crates/agents-harness/src/devtools/comment_language.rs and comment_language/messages/tests.rs).

mod common;

use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Output;

use common::subcommand::{expect_exit, harness_repo, non_harness_clone, run_subcommand};
use common::{Scratch, git, text, write};

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "comment-language", args)
}

#[test]
fn japanese_in_a_comment_of_each_language_stops_and_no_gate_only_lists() {
    // Failing example: a comment of each language holds a Japanese sentence. Passing example: the same clone with
    // `--no-gate`.
    let scratch = Scratch::new("comment-language-hit");
    let root = harness_repo(
        &scratch,
        &[
            ("src/a.rs", "// 読む\nfn a() {}\n"),
            ("src/b.ts", "const x = 1; // 値\n"),
            ("c.toml", "# 設定\n"),
            (".github/workflows/d.yml", "on: push # 起動\n"),
            ("src/agents_harness/tmuxp.yaml", "# 訳の無い原文\n"),
        ],
    );
    let done = run(&root, &[]);
    let out = expect_exit(&done, 1);
    for hit in ["src/a.rs:1", "src/b.ts:1", "c.toml:1", "d.yml:1", "tmuxp.yaml:1"] {
        assert!(out.contains(hit), "{hit}: {out}");
    }
    assert!(text(&done.stderr).contains("英語で書く"), "{}", text(&done.stderr));
    let listed = expect_exit(&run(&root, &["--no-gate"]), 0);
    assert!(listed.contains("5 件"), "{listed}");
}

#[test]
fn japanese_in_a_failure_message_stops_and_compared_values_pass() {
    // Failing example: a message of an assertion, of `panic!` and of `expect`, each on its own line. Passing example:
    // the same clone where Japanese only stands in what is compared.
    let scratch = Scratch::new("comment-language-message");
    let root = harness_repo(
        &scratch,
        &[(
            "src/a.rs",
            "fn a() {\n    assert!(x, \"読めない\");\n    panic!(\"読めない\");\n    y.expect(\"読めない\");\n}\n",
        )],
    );
    let out = expect_exit(&run(&root, &[]), 1);
    for hit in ["src/a.rs:2", "src/a.rs:3", "src/a.rs:4"] {
        assert!(out.contains(hit), "{hit}: {out}");
    }
    write(
        &root,
        "src/a.rs",
        "fn a() {\n    assert_eq!(\"読む\", x, \"x\");\n    assert!(x.contains(\"読む\"));\n}\n",
    );
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("0 件"), "{out}");
}

#[test]
fn citations_strings_and_the_japanese_side_pass() {
    // Passing examples: what a comment cites, Japanese in a string, the Japanese side of a delivered pair, the seeds and
    // the copies of past versions, and a language that is not checked.
    let scratch = Scratch::new("comment-language-clean");
    let root = harness_repo(
        &scratch,
        &[
            ("src/a.rs", "// The words are `必須`.\nconst A: &str = \"// 日本語\";\n"),
            ("src/agents_harness/tmuxp.yaml", "# 原文\n"),
            ("src/agents_harness/locales/en/tmuxp.yaml", "# translation\n"),
            ("src/agents_harness/template/a.yml", "# 雛形\n"),
            ("crates/agents-harness/tests/fixtures/b.yaml", "# 写し\n"),
            ("c.sh", "# shell は見ない\n"),
        ],
    );
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("0 件"), "{out}");
}

#[test]
fn a_symlink_is_judged_at_its_target_only() {
    // Passing example: a tracked symlink to the Japanese side of a pair. Failing example: the same symlink to a file
    // that is checked is still reported, once, at the target.
    let scratch = Scratch::new("comment-language-link");
    let root = harness_repo(
        &scratch,
        &[
            ("src/agents_harness/a.toml", "# 原文\n"),
            ("src/agents_harness/locales/en/a.toml", "# translation\n"),
        ],
    );
    symlink("src/agents_harness/a.toml", root.join("a.toml")).unwrap();
    git(&root, &["add", "a.toml"]);
    expect_exit(&run(&root, &[]), 0);
    write(&root, "b.toml", "# 値\n");
    symlink("b.toml", root.join("c.toml")).unwrap();
    git(&root, &["add", "b.toml", "c.toml"]);
    let out = expect_exit(&run(&root, &[]), 1);
    assert!(out.contains("b.toml:1") && !out.contains("c.toml"), "{out}");
}

#[test]
fn usage_errors_and_other_trees_exit_with_2() {
    let scratch = Scratch::new("comment-language-usage");
    let root = harness_repo(&scratch, &[("src/a.rs", "// ok\n")]);
    for args in [&["--bogus"][..], &["--no-gate", "x"][..]] {
        let done = run(&root, args);
        expect_exit(&done, 2);
        assert!(text(&done.stderr).contains("使い方: comment-language"), "{args:?}");
    }
    let other = non_harness_clone(&scratch);
    expect_exit(&run(&other, &[]), 2);
}
