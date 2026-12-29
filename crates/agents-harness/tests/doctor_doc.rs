//! Decision table for doctor-doc (→ docs/decisions/doctor.md#doctor-の条件は項目ごとの宣言を-1-つの元にして実行時の文と文書を作る).
//!
//! In a temporary directory it builds a stand-in for the harness repository (a git clone that holds the crate's Cargo.toml and a
//! `docs/doctor.md` with hand-written lines) and launches doctor-doc of the built binary. It holds failing examples and passing
//! examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ). The generation and the comparison
//! themselves are checked by the crate's unit tests (crates/agents-harness/src/devtools/doctor_doc.rs).

mod common;

use std::fs;
use std::path::Path;
use std::process::Output;

use common::subcommand::{expect_exit_with_stderr, harness_repo, non_harness_clone, run_in_real_repo, run_subcommand};
use common::{Scratch, repo_root, text, write};

const DOC: &str = "docs/doctor.md";
const DOC_EN: &str = "docs/en/doctor.md";
const HEADS: [&str; 3] = ["- 設定:", "- 実体:", "- 動作:"];
const HEADS_EN: [&str; 3] = ["- configured:", "- installed:", "- invocation:"];

/// The section of an item that has no declarations, with lines that look like the block (the check must leave it as it is).
const UNDECLARED: &str = "### ZZ9 宣言を持たない項目

- 設定: 手書きのまま
  - 手書きの条件
- 状態: 手書き
";

/// A real document.
fn real_document(doc: &str) -> String {
    fs::read_to_string(repo_root().join(doc)).expect(doc)
}

/// The real document with the generated lines of every item that has declarations written by hand instead (a block of the three
/// heads with nothing under them), and the section of an item that has no declarations at the end. A block is generated when a line
/// `  - \`id\` — …` is under it, so the document follows the registry without naming an item here.
fn hand_written() -> String {
    hand_written_of(DOC, HEADS)
}

fn hand_written_of(doc: &str, heads: [&str; 3]) -> String {
    let real = real_document(doc);
    let lines: Vec<&str> = real.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        if !lines[at].starts_with(heads[0]) {
            out.push(lines[at].to_string());
            at += 1;
            continue;
        }
        let mut stop = at;
        while stop < lines.len()
            && (heads.iter().any(|head| lines[stop].starts_with(head)) || lines[stop].starts_with("  "))
        {
            stop += 1;
        }
        if lines[at..stop].iter().any(|line| line.starts_with("  - `")) {
            out.extend(heads.map(|head| format!("{head} 手書き")));
        } else {
            out.extend(lines[at..stop].iter().map(ToString::to_string));
        }
        at = stop;
    }
    format!("{}\n\n{UNDECLARED}", out.join("\n"))
}

/// A stand-in repository with both documents: `japanese` and the real English document.
fn repository(scratch: &Scratch, japanese: &str) -> std::path::PathBuf {
    harness_repo(scratch, &[(DOC, japanese), (DOC_EN, &real_document(DOC_EN))])
}

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "doctor-doc", args)
}

#[test]
fn hand_written_lines_fail_and_write_generates_them_from_the_declarations() {
    // Failing example: the cell lines of every item that has declarations are written by hand, so the check names the items and the
    // first line that differs. Passing example: after `--write` the check passes, the generated lines are the ones of the real
    // document (the conditions with their ids), the lines outside the blocks (and the whole section of the item that has no
    // declarations) are as they were, and a second `--write` changes nothing. Failing example again: one character of a generated
    // condition is changed.
    let scratch = Scratch::new("doctor-doc-write");
    let root = repository(&scratch, &hand_written());
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("T01 の節") && err.contains("T02 の節"), "{err}");
    assert!(err.contains("手書き"), "{err}");

    let (out, _) = expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert!(out.contains("書き直した"), "{out}");
    let generated = fs::read_to_string(root.join(DOC)).unwrap();
    assert_eq!(generated, format!("{}\n\n{UNDECLARED}", real_document(DOC).trim_end()));
    assert!(
        generated.contains("  - `log.exists` — log/ ディレクトリがある"),
        "{generated}"
    );
    assert!(generated.contains("  - `settings.tracked` — "), "{generated}");
    let (out, _) = expect_exit_with_stderr(&run(&root, &[]), 0);
    assert!(out.contains("項目の条件の行が宣言と一致"), "{out}");

    write(
        &root,
        DOC,
        &generated.replacen("log/ ディレクトリがある", "log/ ディレクトリがあり", 1),
    );
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(
        err.contains("T01 の節") && err.contains("log/ ディレクトリがあり"),
        "{err}"
    );
    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert_eq!(fs::read_to_string(root.join(DOC)).unwrap(), generated);
    let (out, _) = expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    assert!(out.contains("書き直す箇所は無い"), "{out}");
}

#[test]
fn the_english_document_is_checked_like_the_japanese_one() {
    // Failing examples: the generated lines of the English document written by hand, one character of a generated condition
    // changed, and no English document. Passing example: `--write` restores the real document.
    let scratch = Scratch::new("doctor-doc-english");
    let real = real_document(DOC_EN);
    let by_hand = hand_written_of(DOC_EN, HEADS_EN);
    let root = harness_repo(&scratch, &[(DOC, &real_document(DOC)), (DOC_EN, &by_hand)]);
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("docs/en/doctor.md: T01 の節"), "{err}");
    expect_exit_with_stderr(&run(&root, &["--write"]), 0);
    let generated = fs::read_to_string(root.join(DOC_EN)).unwrap();
    assert_eq!(generated, format!("{}\n\n{UNDECLARED}", real.trim_end()));
    expect_exit_with_stderr(&run(&root, &[]), 0);

    let from = "  - `log.exists` — ";
    assert!(generated.contains(from), "no marker line");
    write(&root, DOC_EN, &generated.replacen(from, "  - `log.exists` — x ", 1));
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("docs/en/doctor.md: T01 の節"), "{err}");

    fs::remove_file(root.join(DOC_EN)).unwrap();
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("docs/en/doctor.md: 文書が無い"), "{err}");
}

#[test]
fn a_section_without_a_block_and_a_missing_document_fail() {
    // Failing examples: a section of an item that has declarations has no `- 設定:` line (nowhere to write, so `--write` refuses
    // too), and there is no document. Passing example: the document of the first test.
    let scratch = Scratch::new("doctor-doc-missing");
    let bare = hand_written().replacen("- 設定: 手書き\n- 実体: 手書き\n- 動作: 手書き\n", "", 1);
    let root = repository(&scratch, &bare);
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("T01 の節に `- 設定:` の行が無い"), "{err}");
    let (_, err) = expect_exit_with_stderr(&run(&root, &["--write"]), 1);
    assert!(err.contains("手動で追加する）"), "{err}");
    assert_eq!(fs::read_to_string(root.join(DOC)).unwrap(), bare);

    let other = Scratch::new("doctor-doc-nodoc");
    let root = repository(&other, &hand_written());
    fs::remove_file(root.join(DOC)).unwrap();
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    assert!(err.contains("文書が無い"), "{err}");
}

#[test]
fn usage_errors_and_other_trees_exit_with_2() {
    let scratch = Scratch::new("doctor-doc-usage");
    let root = repository(&scratch, &hand_written());
    for args in [&["--bogus"][..], &["--write", "x"][..]] {
        let done = run(&root, args);
        expect_exit_with_stderr(&done, 2);
        assert!(text(&done.stderr).contains("使い方: doctor-doc"), "{args:?}");
    }
    // Not a harness repository (no crate manifest).
    let other = non_harness_clone(&scratch);
    expect_exit_with_stderr(&run(&other, &[]), 2);
}

#[test]
fn the_real_repository_matches() {
    // The real clone passes in the check form, and `--write` is not needed.
    let scratch = Scratch::new("doctor-doc-real");
    let done = run_in_real_repo(&scratch, &["doctor-doc"]);
    let (out, _) = expect_exit_with_stderr(&done, 0);
    assert!(out.contains("項目の条件の行が宣言と一致"), "{out}");
}
