//! Decision table for the development subcommand translations. It is launched on a temporary clone in the form of the
//! harness repository and on this repository's clone.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::common::{self, Scratch, repo_root, run_in, run_isolated, text, write};

const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\nversion = \"0\"\n";

const ORIGINAL: &str = "# 頭\n\n本文。\n\n# 次\n\n[a](./other.md#節)\n";
const TRANSLATION: &str = "# Head\n\nBody.\n\n# Next\n\n[a](../../../docs/other.md#節)\n";

/// A temporary clone in the form of the harness repository (the source docs/x.md, the translation, and the link target
/// docs/other.md).
fn harness_tree(scratch: &Scratch) -> PathBuf {
    let root = scratch.path.join("repo");
    fs::create_dir_all(&root).expect("clone");
    common::git(&root, &["init", "-q", "."]);
    write(&root, "crates/agents-harness/Cargo.toml", HARNESS_CARGO);
    write(&root, "src/agents_harness/docs/x.md", ORIGINAL);
    write(&root, "src/agents_harness/docs/other.md", "# 節\n");
    write(&root, "src/agents_harness/locales/en/docs/x.md", TRANSLATION);
    root
}

fn translations(root: &Path, args: &[&str]) -> Output {
    let mut full = vec!["translations"];
    full.extend_from_slice(args);
    run_isolated(root, &full, &[])
}

#[test]
fn translations_writes_and_checks_the_table() {
    let scratch = Scratch::new("translations-cli");
    let root = harness_tree(&scratch);
    // A translation not listed in the table fails. Adding it makes it pass.
    let done = translations(&root, &["--check"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    assert!(text(&done.stdout).contains("対応表に載っていない（translations src/agents_harness/docs/x.md で足す）"));
    let done = translations(&root, &["src/agents_harness/docs/x.md"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    let table = fs::read_to_string(root.join("src/agents_harness/locales/en/sections.toml")).unwrap();
    assert!(
        table.contains("[[section]]\nfile = \"src/agents_harness/docs/x.md\"\nja = \"頭\"\nen = \"head\"\n"),
        "{table}"
    );
    assert_eq!(translations(&root, &["--check"]).status.code(), Some(0));
    // Fixing only the source text fails as the translation being outdated, and rewriting lists the sections where only
    // the source text changed.
    write(
        &root,
        "src/agents_harness/docs/x.md",
        &ORIGINAL.replace("本文。", "本文を直した。"),
    );
    let done = translations(&root, &["--check"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(
        text(&done.stdout).contains("訳の節 #head が古い（原文の節 #頭 が"),
        "{}",
        text(&done.stdout)
    );
    let done = translations(&root, &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    assert!(
        text(&done.stdout)
            .contains("原文だけが変わった節（訳を直さなくてよいかを確認する）:\n  src/agents_harness/docs/x.md#頭\n")
    );
    assert_eq!(translations(&root, &["--check"]).status.code(), Some(0));
    // A translation whose heading order does not match gives 1 without writing the table.
    write(&root, "src/agents_harness/locales/en/docs/x.md", "# Head\n\nBody.\n");
    let before = fs::read_to_string(root.join("src/agents_harness/locales/en/sections.toml")).unwrap();
    assert_eq!(translations(&root, &[]).status.code(), Some(1));
    let after = fs::read_to_string(root.join("src/agents_harness/locales/en/sections.toml")).unwrap();
    assert_eq!(before, after, "wrote the table although the structure does not match");
}

// Every .md listed in the delivery list (harness-delivery.toml) must have a translation. It fails
// on docs/other.md, which has no translation, and passes once the translation is placed and added to the table.
#[test]
fn translations_requires_delivered_documents() {
    let scratch = Scratch::new("translations-required");
    let root = harness_tree(&scratch);
    write(
        &root,
        "src/agents_harness/harness-delivery.toml",
        "[[deliver]]\nfrom = \"docs/\"\nto = \".agents/harness/docs/\"\n",
    );
    assert_eq!(
        translations(&root, &["src/agents_harness/docs/x.md"]).status.code(),
        Some(1),
        "passed although a delivered document has no translation"
    );
    let done = translations(&root, &["--check"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(
        text(&done.stdout).contains(
            "src/agents_harness/docs/other.md: 訳が無い（src/agents_harness/locales/en/docs/other.md に訳を置き"
        ),
        "{}",
        text(&done.stdout)
    );
    write(&root, "src/agents_harness/locales/en/docs/other.md", "# Section\n");
    // The destination now has a translation, so links inside the translation are also rewritten to point to the
    // translation (the check of link correspondence).
    write(
        &root,
        "src/agents_harness/locales/en/docs/x.md",
        &TRANSLATION.replace("../../../docs/other.md#節", "./other.md#section"),
    );
    assert_eq!(
        translations(&root, &["src/agents_harness/docs/other.md"]).status.code(),
        Some(0)
    );
    assert_eq!(translations(&root, &["--check"]).status.code(), Some(0));
}

#[test]
fn translations_runs_only_in_the_harness_repository() {
    let scratch = Scratch::new("translations-derived");
    let root = scratch.path.join("tree");
    fs::create_dir_all(&root).unwrap();
    common::git(&root, &["init", "-q", "."]);
    for args in [&[][..], &["--check"][..]] {
        let done = translations(&root, args);
        assert_eq!(done.status.code(), Some(2), "{args:?}");
        assert!(text(&done.stderr).contains("ハーネスのリポジトリ"), "{args:?}");
    }
    assert!(
        !root.join("src").exists(),
        "wrote to a clone that is not the harness repository"
    );
    let scratch = Scratch::new("translations-usage");
    let root = harness_tree(&scratch);
    assert_eq!(translations(&root, &["--check", "x"]).status.code(), Some(2));
    // The source text's path is written relative to the repository root (a path inside the package is a usage error).
    assert_eq!(translations(&root, &["docs/x.md"]).status.code(), Some(2));
}

// This repository's translations and mapping table match (the same as the check --harness step).
#[test]
fn this_repository_passes() {
    let done = run_in(&repo_root(), &["translations", "--check"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
}

#[test]
fn translations_reports_a_delivery_list_that_cannot_be_read() {
    let scratch = Scratch::new("translations-broken-list");
    let root = harness_tree(&scratch);
    let list = "src/agents_harness/harness-delivery.toml";
    write(&root, "src/agents_harness/locales/en/docs/other.md", "# Section\n");
    write(
        &root,
        "src/agents_harness/locales/en/docs/x.md",
        &TRANSLATION.replace("../../../docs/other.md#節", "./other.md#section"),
    );
    write(
        &root,
        "src/agents_harness/template/README.md.seed",
        "# 説明\n\n[x](./docs/other.md)\n",
    );
    write(
        &root,
        "src/agents_harness/locales/en/template/README.md.seed",
        "# Readme\n\n[x](./docs/other.md)\n",
    );
    let readable = "[[deliver]]\nfrom = \"docs/\"\nto = \"docs/\"\n";
    write(&root, list, readable);
    for added in ["docs/x.md", "template/README.md.seed", "docs/other.md"] {
        translations(&root, &[&format!("src/agents_harness/{added}")]);
    }
    assert_eq!(
        translations(&root, &["--check"]).status.code(),
        Some(0),
        "failed with a readable list"
    );

    for (label, body, why) in [
        ("missing field (to)", "[[deliver]]\nfrom = \"docs/\"\n", "'to'"),
        ("missing field (from)", "[[deliver]]\nto = \"docs/\"\n", "'from'"),
        ("empty file", "", "1 つも無い"),
        ("no items", "executable = []\n", "1 つも無い"),
        (
            "syntax error",
            "[[deliver\nfrom = \"docs/\"\n",
            "TOML の書き方が合わない（1 行 ",
        ),
    ] {
        write(&root, list, body);
        for args in [&["--check"][..], &[][..]] {
            let done = translations(&root, args);
            assert_eq!(done.status.code(), Some(1), "{label} {args:?}");
            let (out, err) = (text(&done.stdout), text(&done.stderr));
            assert!(
                err.starts_with("src/agents_harness/harness-delivery.toml が読めない: ") && err.contains(why),
                "{label}: {err}"
            );
            assert!(
                !out.contains("食い違い"),
                "{label}: ran the check although the list is broken: {out}"
            );
        }
    }

    fs::remove_file(root.join(list)).expect("remove the list");
    assert_eq!(
        translations(&root, &["--check"]).status.code(),
        Some(0),
        "a clone without the list requires no translation"
    );
}

// The documents that people read (docs/development.md#人向けの文書は日本語が原文で英語の訳を持つ): their table is written
// next to the delivered one, a change in one language stops the check naming the section, and a missing English file
// stops it.
#[test]
fn translations_checks_the_documents_that_people_read() {
    let scratch = Scratch::new("translations-human");
    let root = harness_tree(&scratch);
    assert_eq!(
        translations(&root, &["src/agents_harness/docs/x.md"]).status.code(),
        Some(0)
    );
    let ja = "# 頭\n\n[English](./README.md#head)\n\n本文。\n";
    let en = "# Head\n\n[日本語](./README.ja.md#頭)\n\nBody.\n";
    write(&root, "README.ja.md", ja);
    write(&root, "README.md", en);
    // Before the table is written, the pair has no rows.
    let done = translations(&root, &["--check"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    let done = translations(&root, &[]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert!(
        text(&done.stdout).contains("docs/en/sections.toml を書いた"),
        "{}",
        text(&done.stdout)
    );
    let done = translations(&root, &["--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    assert!(text(&done.stdout).contains("人向けの文書の訳と対応表は合っている"));
    // A rewrite that changes nothing says so, and adding a delivered document leaves the table alone.
    assert!(text(&translations(&root, &[]).stdout).contains("docs/en/sections.toml は変わらない"));
    assert_eq!(
        translations(&root, &["src/agents_harness/docs/x.md"]).status.code(),
        Some(0)
    );

    write(&root, "README.ja.md", &ja.replace("本文。", "本文を直した。"));
    let done = translations(&root, &["--check"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(
        text(&done.stdout).contains("節 #head が古い（原文の節 #頭 "),
        "{}",
        text(&done.stdout)
    );
    let done = translations(&root, &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    assert!(text(&done.stdout).contains("README.ja.md#頭"), "{}", text(&done.stdout));

    fs::remove_file(root.join("README.md")).expect("remove the English file");
    for args in [&["--check"][..], &[][..]] {
        let done = translations(&root, args);
        assert_eq!(done.status.code(), Some(1), "{args:?}");
        assert!(
            text(&done.stdout).contains("訳 README.md が無い"),
            "{}",
            text(&done.stdout)
        );
    }
}
