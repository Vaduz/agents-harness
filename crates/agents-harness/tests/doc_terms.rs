//! Decision table for the document terms check (`harness terms`), for the cases that launch the checker against a
//! temporary repository (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).
//!
//! The reading of the list of the terms and the matching of a word against prose are covered by the crate's unit tests
//! (the tests in src/doc/check_terms/list.rs and src/doc/check_terms/prose.rs). Here the words are the ones of the
//! bundled `src/agents_harness/docs/terms.md#用語`, so a case names a word that the list must keep: `起こし直` and
//! `版上げ` (checked in derived repositories too) and `出来事` (checked only in the harness repository). Each case that
//! fails is paired with one that does not.

mod common;
mod doc_tree;

use std::ffi::OsStr;

use doc_tree::{Files, Tree, note_exit_mismatch, quiet_git, report};

const DERIVED: &str = "[docs]\nenabled = true\n";
/// A file that makes a clone the harness repository (`[package] name` of `HARNESS_MARKER`).
const MARKER: (&str, &str) = (
    "crates/agents-harness/Cargo.toml",
    "[package]\nname = \"agents-harness\"\n",
);

const OLD_PROSE: &str = "# 節\n\nリリースの起こし直しをする。\n";
const OLD_CODE: &str = "# 節\n\nリリースの `起こし直` しをする。\n";
const OLD_FENCE: &str = "# 節\n\n```\n起こし直す\n```\n";
const CLEAN: &str = "# 節\n\n本文。\n";
const LAUNCH: &str = "# 節\n\nREADME を立ち上げます。\n";
const EVENT: &str = "# 節\n\n出来事を並べる。\n";
const VERSION_UP: &str = "# 節\n\n版上げをする。\n";

/// How targets are selected, the words, and the config.
#[test]
fn word_and_target_cases() {
    type Case<'a> = (&'a str, Vec<(&'a str, &'a str)>, &'a str, &'a [&'a str], i32);

    // (description, files to place, TOML, arguments, expected exit)
    let harness: Vec<(&str, &str)> = vec![MARKER];
    let cases: Vec<Case> = vec![
        (
            "derived: prose with an old term fails",
            vec![("a.md", OLD_PROSE)],
            DERIVED,
            &[],
            1,
        ),
        (
            "derived: the same word inside inline code passes",
            vec![("a.md", OLD_CODE)],
            DERIVED,
            &[],
            0,
        ),
        (
            "derived: the same word inside a code block passes",
            vec![("a.md", OLD_FENCE)],
            DERIVED,
            &[],
            0,
        ),
        (
            "derived: prose without old terms passes",
            vec![("a.md", CLEAN)],
            DERIVED,
            &[],
            0,
        ),
        ("derived: `立ち上げ` passes", vec![("a.md", LAUNCH)], DERIVED, &[], 0),
        (
            "derived: `出来事` passes (it is not one of the words that are also checked in a derived repository)",
            vec![("a.md", EVENT)],
            DERIVED,
            &[],
            0,
        ),
        (
            "harness: `出来事` fails (all words not to be used are checked)",
            [harness.clone(), vec![("a.md", EVENT)]].concat(),
            DERIVED,
            &[],
            1,
        ),
        (
            "harness: `立ち上げ` passes",
            [harness.clone(), vec![("a.md", LAUNCH)]].concat(),
            DERIVED,
            &[],
            0,
        ),
        (
            "harness: prose without old terms passes",
            [harness.clone(), vec![("a.md", CLEAN)]].concat(),
            DERIVED,
            &[],
            0,
        ),
        (
            "terms are checked even when a document for people is in [docs.markup_exempt]",
            vec![("README.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.markup_exempt]\n\"README.md\" = \"人間向けの入口\"\n",
            &[],
            1,
        ),
        (
            "documents in [docs.exempt] are not checked",
            vec![("a.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.exempt]\n\"a.md\" = \"履歴\"\n",
            &[],
            0,
        ),
        (
            "a word listed in [docs.terms_exempt] with a reason passes",
            vec![("a.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.terms_exempt]\n\"起こし直\" = \"別の意味で使う\"\n",
            &[],
            0,
        ),
        (
            "an empty reason in [docs.terms_exempt] does not count as a declaration, and it fails",
            vec![("a.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.terms_exempt]\n\"起こし直\" = \"\"\n",
            &[],
            1,
        ),
        (
            "only the words listed in [docs.terms_exempt] are excluded (another word fails)",
            vec![("a.md", VERSION_UP)],
            "[docs]\nenabled = true\n\n[docs.terms_exempt]\n\"起こし直\" = \"別の意味で使う\"\n",
            &[],
            1,
        ),
        (
            "excluded by a prefix in [docs.terms_exempt_dirs]",
            vec![("hist/a.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.terms_exempt_dirs]\n\"hist/\" = \"履歴\"\n",
            &[],
            0,
        ),
        (
            "not excluded when the prefix differs (no exclusion by partial match)",
            vec![("history/a.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.terms_exempt_dirs]\n\"hist/\" = \"履歴\"\n",
            &[],
            1,
        ),
        (
            "not excluded when the reason in [docs.terms_exempt_dirs] is empty",
            vec![("hist/a.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.terms_exempt_dirs]\n\"hist/\" = \"\"\n",
            &[],
            1,
        ),
        (
            "files named in arguments: fails on an old term in a named file",
            vec![("a.md", OLD_PROSE), ("b.md", CLEAN)],
            DERIVED,
            &["a.md"],
            1,
        ),
        (
            "files named in arguments: old terms in files that are not named are not checked",
            vec![("a.md", OLD_PROSE), ("b.md", CLEAN)],
            DERIVED,
            &["b.md"],
            0,
        ),
        (
            "files named in arguments bypass the exemption tables (naming them is intentional)",
            vec![("hist/a.md", OLD_PROSE)],
            "[docs]\nenabled = true\n\n[docs.terms_exempt_dirs]\n\"hist/\" = \"履歴\"\n",
            &["hist/a.md"],
            1,
        ),
        (
            "not run when [docs] enabled = false",
            vec![("a.md", OLD_PROSE)],
            "[docs]\nenabled = false\n",
            &[],
            0,
        ),
        (
            "--staged and file arguments cannot be used together",
            vec![("a.md", CLEAN)],
            DERIVED,
            &["--staged", "a.md"],
            2,
        ),
    ];
    let mut failures = Vec::new();
    for (label, files, toml, args, expected) in &cases {
        let done = Tree::new(files, toml).run("terms", args);
        note_exit_mismatch(&mut failures, label, &done, *expected);
    }
    report(failures);
}

/// Commits what is placed, so that the index holds only what the case stages afterwards.
fn commit_all(tree: &Tree) {
    quiet_git(
        &tree.root,
        &[
            OsStr::new("-c"),
            OsStr::new("user.name=t"),
            OsStr::new("-c"),
            OsStr::new("user.email=t@example.com"),
            OsStr::new("commit"),
            OsStr::new("-q"),
            OsStr::new("-m"),
            OsStr::new("base"),
        ],
    );
}

fn stage(tree: &Tree, rel: &str) {
    quiet_git(&tree.root, &[OsStr::new("add"), OsStr::new("--"), OsStr::new(rel)]);
}

/// `--staged` looks at the .md files going into the commit, and not at the old terms that remain in the others.
#[test]
fn staged_cases() {
    // (description, files placed and committed, files changed and staged, files changed and not staged, TOML, expected exit)
    type Case<'a> = (&'a str, Files<'a>, Files<'a>, Files<'a>, &'a str, i32);
    let cases: Vec<Case> = vec![
        (
            "passes when the old term is already committed and only a .md without old terms is staged",
            &[("a.md", OLD_PROSE), ("b.md", CLEAN)],
            &[("b.md", "# 節\n\n本文を足す。\n")],
            &[],
            DERIVED,
            0,
        ),
        (
            "fails when a .md with an old term is staged",
            &[("a.md", CLEAN), ("b.md", CLEAN)],
            &[("a.md", OLD_PROSE)],
            &[],
            DERIVED,
            1,
        ),
        (
            "old terms in changes that are not staged are not checked",
            &[("a.md", CLEAN), ("b.md", CLEAN)],
            &[("b.md", "# 節\n\n本文を足す。\n")],
            &[("a.md", OLD_PROSE)],
            DERIVED,
            0,
        ),
        (
            "passes without checking anything when no .md is staged",
            &[("a.md", OLD_PROSE)],
            &[],
            &[],
            DERIVED,
            0,
        ),
        (
            "a staged .md under [docs.terms_exempt_dirs] is not checked",
            &[("hist/a.md", CLEAN)],
            &[("hist/a.md", OLD_PROSE)],
            &[],
            "[docs]\nenabled = true\n\n[docs.terms_exempt_dirs]\n\"hist/\" = \"履歴\"\n",
            0,
        ),
    ];
    let mut failures = Vec::new();
    for (label, committed, staged, unstaged, toml, expected) in &cases {
        let tree = Tree::new(committed, toml);
        commit_all(&tree);
        for (rel, body) in staged.iter().chain(unstaged.iter()) {
            common::write(&tree.root, rel, body);
        }
        for (rel, _) in *staged {
            stage(&tree, rel);
        }
        let done = tree.run("terms", &["--staged"]);
        note_exit_mismatch(&mut failures, label, &done, *expected);
    }
    report(failures);
}

/// The output format (the summary line, the finding lines with the word to use, `--json`).
#[test]
fn output_shape() {
    let tree = Tree::new(&[("a.md", OLD_PROSE), ("b.md", CLEAN)], DERIVED);
    let stdout = tree.stdout("terms", &[]);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.first().copied(), Some("2 docs, 1 problems"), "{stdout}");
    let second = lines.get(1).copied().unwrap_or("");
    assert!(
        second.starts_with("  a.md:3  [term] 「起こし直」は使わない。「再起動」を使う: "),
        "{stdout}"
    );
    assert!(second.ends_with("リリースの起こし直しをする。"), "{stdout}");
    let rows = tree.json("terms", &["--json"]);
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
    assert_eq!(rows[0]["from"], "a.md");
    assert_eq!(rows[0]["rule"], "term");
    assert_eq!(rows[0]["line"], 3);
    let done = tree.run("terms", &["b.md"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(common::text(&done.stdout), "1 docs, 0 problems\n");
}

/// A declaration with an empty reason is reported, and the word is still checked.
#[test]
fn empty_reason_is_reported() {
    let tree = Tree::new(
        &[("a.md", OLD_PROSE)],
        "[docs]\nenabled = true\n\n[docs.terms_exempt]\n\"起こし直\" = \"\"\n",
    );
    let stdout = tree.stdout("terms", &[]);
    assert!(
        stdout.contains("[docs.terms_exempt] の「起こし直」は理由が空"),
        "{stdout}"
    );
    assert!(stdout.contains("a.md:3"), "{stdout}");
}
