//! Decision table for the document markup check (`harness markup`), for the cases that launch the checker against a
//! temporary repository (→ docs/decisions/docs-checks.md#doc-の出力は文面終了コード--json-の形を判定表で固定する).
//!
//! The 14 rules, the symbol sets, the forms that must not be falsely detected, and the pairs replacing lookahead and
//! lookbehind are covered by the crate's unit tests (the tests in src/doc/check_markup.rs and
//! src/doc/check_markup/line.rs). Each case that fails is paired with one that does not (→
//! src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).

mod common;
mod doc_tree;

use doc_tree::{Files, Tree, note_exit_mismatch, report};

const BAD_DOC: &str = "# 節\n\n| a | b |\n";
const DEGREE_DOC: &str = "# 節\n\n気温は 25℃ まで上がる。\n";
const STAR_DOC: &str = "# 節\n\n★ の印を付ける。\n";

/// How targets are selected, and the config.
#[test]
fn target_cases() {
    // (description, files to place, TOML, expected exit)
    let cases: &[(&str, Files, &str, i32)] = &[
        (
            "checked by default: a tracked .md fails without being registered",
            &[("human.md", BAD_DOC)],
            "[docs]\nenabled = true\n",
            1,
        ),
        (
            "listing it in [docs.markup_exempt] excludes it",
            &[("human.md", BAD_DOC)],
            "[docs]\nenabled = true\n\n[docs.markup_exempt]\n\"human.md\" = \"人間向けの入口\"\n",
            0,
        ),
        (
            "when several documents for people are listed, every listed one is excluded",
            &[
                ("README.md", BAD_DOC),
                ("docs/install.md", BAD_DOC),
                ("docs/upgrade.md", BAD_DOC),
            ],
            "[docs]\nenabled = true\n\n[docs.markup_exempt]\n\"README.md\" = \"人間向けの入口\"\n\
             \"docs/install.md\" = \"人間向けの導入の手順\"\n\"docs/upgrade.md\" = \"人間向けのバージョンアップの手順\"\n",
            0,
        ),
        (
            "a document that is not listed is not excluded, even under the same docs/",
            &[
                ("README.md", BAD_DOC),
                ("docs/install.md", BAD_DOC),
                ("docs/other.md", BAD_DOC),
            ],
            "[docs]\nenabled = true\n\n[docs.markup_exempt]\n\"README.md\" = \"人間向けの入口\"\n\
             \"docs/install.md\" = \"人間向けの導入の手順\"\n",
            1,
        ),
        (
            "excluded by a prefix in [docs.markup_exempt_dirs]",
            &[("note/a.md", BAD_DOC)],
            "[docs]\nenabled = true\n\n[docs.markup_exempt_dirs]\n\"note/\" = \"外部に出す散文\"\n",
            0,
        ),
        (
            "not excluded when the prefix differs (no exclusion by partial match)",
            &[("notebook/a.md", BAD_DOC)],
            "[docs]\nenabled = true\n\n[docs.markup_exempt_dirs]\n\"note/\" = \"外部に出す散文\"\n",
            1,
        ),
        (
            "not run when [docs] enabled = false",
            &[("human.md", BAD_DOC)],
            "[docs]\nenabled = false\n",
            0,
        ),
        (
            "a symbol listed in markup_allow_symbols passes",
            &[("a.md", DEGREE_DOC)],
            "[docs]\nenabled = true\nmarkup_allow_symbols = [\"℃\"]\n",
            0,
        ),
        (
            "fails when not listed (the default stays the current set)",
            &[("a.md", DEGREE_DOC)],
            "[docs]\nenabled = true\n",
            1,
        ),
        (
            "a symbol that is not allowed fails",
            &[("a.md", STAR_DOC)],
            "[docs]\nenabled = true\nmarkup_allow_symbols = [\"℃\"]\n",
            1,
        ),
        (
            "allowing a symbol keeps the other rules for the same file",
            &[("a.md", "# 節\n\n気温は 25℃ まで上がる。\n\n| a | b |\n")],
            "[docs]\nenabled = true\nmarkup_allow_symbols = [\"℃\"]\n",
            1,
        ),
    ];
    let mut failures = Vec::new();
    for (label, files, toml, expected) in cases {
        let done = Tree::new(files, toml).run("markup", &[]);
        note_exit_mismatch(&mut failures, label, &done, *expected);
    }
    report(failures);
}

/// The output format (the summary line, the finding lines, `--json`, and narrowing the files to check with positional
/// arguments).
#[test]
fn output_shape() {
    let tree = Tree::new(
        &[("a.md", BAD_DOC), ("b.md", "# 節\n\n本文。\n")],
        "[docs]\nenabled = true\n",
    );
    let stdout = tree.stdout("markup", &[]);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.first().copied(), Some("2 docs, 1 problems"), "{stdout}");
    assert_eq!(
        lines.get(1).copied(),
        Some("  a.md:3  [table] 表は使わない（list で書く）"),
        "{stdout}"
    );
    let rows = tree.json("markup", &["--json"]);
    assert_eq!(
        rows,
        serde_json::json!([{"from": "a.md", "rule": "table", "line": 3, "message": "表は使わない（list で書く）"}])
    );
    let done = tree.run("markup", &["b.md"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(common::text(&done.stdout), "1 docs, 0 problems\n");
}
