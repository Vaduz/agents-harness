//! Decision table for commands-doc (→ docs/decisions/docs-checks.md#人が一覧で読むコマンドリファレンスは--h-から生成し食い違いは-commands-doc-が止める).
//!
//! In a temporary directory it builds a stand-in for the harness repository (a git clone that holds the crate's Cargo.toml)
//! and launches commands-doc of the built binary. It holds failing examples and passing examples in pairs (→
//! src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ). The generation and the comparison themselves
//! are checked by the crate's unit tests (crates/agents-harness/src/devtools/commands_doc.rs).

mod common;

use std::fs;
use std::path::Path;
use std::process::Output;

use common::subcommand::{expect_exit_with_stderr, harness_repo, non_harness_clone, run_in_real_repo, run_subcommand};
use common::{Scratch, text, write};

const DOC: &str = "docs/commands.md";
const DOC_EN: &str = "docs/en/commands.md";

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "commands-doc", args)
}

#[test]
fn a_generated_document_passes_and_one_changed_character_fails() {
    // Passing example: the document `--write` wrote. Failing example: one character of a body is changed, and the report names
    // the section and the first line that differs. After `--write` the check passes again, and a second `--write` changes
    // nothing.
    let scratch = Scratch::new("commands-doc-edit");
    let root = harness_repo(&scratch, &[]);
    let (out, _) = expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert!(out.contains("書き直した"), "{out}");
    let generated = fs::read_to_string(root.join(DOC)).unwrap();
    let (out, _) = expect_exit_with_stderr(&run(&root, &[]), 0);
    assert!(out.contains("節が -h の出力と一致"), "{out}");

    let from = "version — 固定したバージョン";
    assert!(generated.contains(from), "the generated document has no marker line");
    write(&root, DOC, &generated.replacen(from, "version — 固定したバージョソ", 1));
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("version の節"), "{err}");
    assert!(err.contains("固定したバージョソ"), "{err}");

    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert_eq!(fs::read_to_string(root.join(DOC)).unwrap(), generated);
    expect_exit_with_stderr(&run(&root, &[]), 0);
    let (out, _) = expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert!(out.contains("書き直す箇所は無い"), "{out}");
}

#[test]
fn a_missing_document_and_a_hand_edited_head_fail() {
    // Failing examples: no document, and the head (the only hand-readable prose) edited by hand. Passing example: `--write`
    // puts both back.
    let scratch = Scratch::new("commands-doc-missing");
    let root = harness_repo(&scratch, &[]);
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("文書が無い"), "{err}");
    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    let generated = fs::read_to_string(root.join(DOC)).unwrap();

    write(
        &root,
        DOC,
        &generated.replacen("# コマンドリファレンス", "# リファレンス", 1),
    );
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("（冒頭）"), "{err}");
    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert_eq!(fs::read_to_string(root.join(DOC)).unwrap(), generated);
}

#[test]
fn the_english_document_is_checked_like_the_japanese_one() {
    // Passing example: the English document `--write` wrote, which has no developer subcommands. Failing examples: one
    // character of a body changed, and no English document. The Japanese document still matches, so only the English one is
    // named.
    let scratch = Scratch::new("commands-doc-english");
    let root = harness_repo(&scratch, &[]);
    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    let generated = fs::read_to_string(root.join(DOC_EN)).unwrap();
    assert!(
        generated.contains("### sync") && !generated.contains("### commands-doc"),
        "{generated}"
    );
    expect_exit_with_stderr(&run(&root, &[]), 0);

    let from = "Usage: harness <subcommand>";
    assert!(generated.contains(from), "no marker line");
    write(&root, DOC_EN, &generated.replacen(from, "Usage: harness <command>", 1));
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(
        err.contains("docs/en/commands.md: -h の出力と違う") && err.contains("harness の節"),
        "{err}"
    );
    assert!(!err.contains("docs/commands.md:"), "{err}");

    fs::remove_file(root.join(DOC_EN)).unwrap();
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("docs/en/commands.md: 文書が無い"), "{err}");
}

#[test]
fn usage_errors_and_other_trees_exit_with_2() {
    let scratch = Scratch::new("commands-doc-usage");
    let root = harness_repo(&scratch, &[]);
    for args in [&["--bogus"][..], &["--write", "x"][..]] {
        let done = run(&root, args);
        expect_exit_with_stderr(&done, 2);
        assert!(text(&done.stderr).contains("使い方: commands-doc"), "{args:?}");
    }
    // Not a harness repository (no crate manifest).
    let other = non_harness_clone(&scratch);
    expect_exit_with_stderr(&run(&other, &[]), 2);
}

#[test]
fn the_real_repository_matches() {
    // The real clone passes in the check form, and `--write` is not needed.
    let scratch = Scratch::new("commands-doc-real");
    let done = run_in_real_repo(&scratch, &["commands-doc"]);
    let (out, _) = expect_exit_with_stderr(&done, 0);
    assert!(out.contains("節が -h の出力と一致"), "{out}");
}
