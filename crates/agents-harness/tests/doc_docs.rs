//! Decision table for the check that link destinations in documents exist (`harness docs`)
//! (→ docs/decisions/docs-checks.md#doc-の出力は文面終了コード--json-の形を判定表で固定する).
//!
//! Places config and documents in a temporary git clone, runs the whole checker, and looks at the findings. The cases
//! that look at functions directly (slug, headings, link extraction, the column where a comment starts, and the
//! replacement for the lookbehind of `ADR NNNN`) are covered by the crate's unit tests (the tests in
//! src/doc/check_docs/). Each case that fails is paired with one
//! that does not (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).

mod common;
mod doc_tree;

use std::fmt::Write as _;
use std::path::Path;

use common::parallel::failing_rows;
use common::{git, json_of, text, write};
use doc_tree::{Files, Tree, add_raw_name, field, report};
use serde_json::Value;

const HEAD: &str = "[docs]\nenabled = true\nrequire_index_coverage = false\n";
const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\nversion = \"0\"\n";

/// The clone for the decision table of the reference-existence check (also tracks the config file, and adds
/// `toml_extra` at the head of `[docs]`).
fn docs_tree(files: &[(&str, &str)], toml_extra: &str) -> Tree {
    Tree::with_tracked_config(files, &format!("{HEAD}{toml_extra}"))
}

trait Docs {
    /// Findings of `docs --json`. Fails if the checker exits with anything other than 0 or 1.
    fn rows(&self) -> Vec<Value>;
    /// The first line (the summary line) of the plain output.
    fn summary(&self) -> String;
}

impl Docs for Tree {
    fn rows(&self) -> Vec<Value> {
        let done = self.run("docs", &["--json"]);
        assert!(
            matches!(done.status.code(), Some(0 | 1)),
            "the checker failed: {}",
            text(&done.stderr)
        );
        json_of(&done).as_array().expect("array").clone()
    }

    fn summary(&self) -> String {
        self.stdout("docs", &[]).split('\n').next().unwrap_or("").to_string()
    }
}

fn with_reason<'a>(rows: &'a [Value], reason: &str) -> Vec<&'a Value> {
    rows.iter().filter(|row| field(row, "reason") == reason).collect()
}

// --- Place real files and run the whole checker --------------------------------------------------

#[test]
fn file_cases() {
    // (expected reason (None = does not fail), files to place, description)
    let cases: &[(Option<&str>, Files, &str)] = &[
        (
            None,
            &[("a.md", "# 節\n\n[b](./b.md#別の節)\n"), ("b.md", "# 別の節\n")],
            "existing file and heading",
        ),
        (
            Some("missing-file"),
            &[("a.md", "# 節\n\n[b](./missing.md#x)\n")],
            "the link target file is missing",
        ),
        (
            Some("missing-anchor"),
            &[("a.md", "# 節\n\n[b](./b.md#無い節)\n"), ("b.md", "# 別の節\n")],
            "the heading is missing",
        ),
        (
            Some("no-anchor"),
            &[("a.md", "# 節\n\n[b](./b.md)\n"), ("b.md", "# 別の節\n")],
            "a .md link without `#`",
        ),
        (
            None,
            &[("a.md", "# 節\n\n[s](./s.py)\n"), ("s.py", "x = 1\n")],
            "`#` is not required for files other than .md",
        ),
        (
            Some("anchor-on-non-markdown"),
            &[("a.md", "# 節\n\n[s](./s.py#x)\n"), ("s.py", "x = 1\n")],
            "`#` on a file without headings",
        ),
        (
            None,
            &[("a.md", "# 節\n\n[x](https://example.invalid/y)\n")],
            "external URLs are skipped",
        ),
        (
            None,
            &[("a.md", "# 節\n\n`[x](./missing.md)`\n")],
            "inline code is not checked",
        ),
        (
            None,
            &[("a.md", "# 節\n\n```\n[x](./missing.md)\n```\n")],
            "the inside of a fence is not checked",
        ),
        (
            Some("missing-anchor"),
            &[("a.md", "# 節\n\n[b](./b.md#git操作)\n"), ("b.md", "# Git 操作\n")],
            "candidates are shown",
        ),
        (
            None,
            &[("a.md", "# 節\n\n[整形](./.config/prettier.json)\n")],
            "link to a removed directory",
        ),
        (
            Some("no-anchor"),
            &[("a.md", "# 節\n\n[入口](./README.md)\n"), ("README.md", "# 見出し\n")],
            "link to an entry point",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, files, label) in cases {
        let rows = docs_tree(files, "").rows();
        let reasons: Vec<&str> = rows.iter().map(|row| field(row, "reason")).collect();
        match expected {
            None if !reasons.is_empty() => {
                failures.push(format!("expected=(does not fail) actual={reasons:?}  {label}"));
            }
            Some(reason) if !reasons.contains(reason) => {
                failures.push(format!("expected={reason} actual={reasons:?}  {label}"));
            }
            _ => {}
        }
        if *label == "candidates are shown"
            && rows
                .first()
                .is_some_and(|row| row["suggestions"].as_array().is_none_or(Vec::is_empty))
        {
            failures.push(format!("no candidates are shown: {rows:?}"));
        }
    }
    report(failures);
}

// --- Tables of exclusions from the targets (per file and per directory) --------------------------

const EXEMPT_FILES: &[(&str, &str)] = &[
    ("note/draft.md", "# 原稿\n\n[x](./missing.md#無い節)\n"),
    ("note-extra.md", "# 綴りが似ているだけ\n\n[y](./missing.md#無い節)\n"),
    ("keep.md", "# 残る\n\n[z](./missing.md#無い節)\n"),
];
const EXEMPT_KEEP: &str = "\n[docs.exempt]\n\"keep.md\" = \"この検査の対象にしない\"\n";
const EXEMPT_NOTE: &str = "\n[docs.exempt_dirs]\n\"note/\" = \"中身が毎日増減する置き場\"\n";

#[test]
fn exempt_cases() {
    let both = format!("{EXEMPT_KEEP}{EXEMPT_NOTE}");
    // (description, lines to add to TOML, files expected to fail)
    let cases: Vec<(&str, &str, Vec<&str>)> = vec![
        (
            "with empty exempt tables, all 3 fail",
            "",
            vec!["keep.md", "note-extra.md", "note/draft.md"],
        ),
        (
            "[docs.exempt] exempts by exact path match",
            EXEMPT_KEEP,
            vec!["note-extra.md", "note/draft.md"],
        ),
        (
            "[docs.exempt_dirs] exempts a whole directory",
            EXEMPT_NOTE,
            vec!["keep.md", "note-extra.md"],
        ),
        (
            "without the trailing `/`, other files that start with that spelling are exempted too",
            "\n[docs.exempt_dirs]\n\"note\" = \"末尾の / を書き忘れた形\"\n",
            vec!["keep.md"],
        ),
        ("the 2 tables apply together", &both, vec!["note-extra.md"]),
    ];
    let mut failures = Vec::new();
    for (label, extra, expected) in cases {
        let rows = docs_tree(EXEMPT_FILES, extra).rows();
        let mut actual: Vec<&str> = rows.iter().map(|row| field(row, "from")).collect();
        actual.sort_unstable();
        actual.dedup();
        if actual != expected {
            failures.push(format!("expected={expected:?} actual={actual:?}  {label}"));
        }
    }
    report(failures);
}

/// The "excluded N" in the summary line counts the 2 tables together.
#[test]
fn exempt_count_cases() {
    let both = format!("{EXEMPT_KEEP}{EXEMPT_NOTE}");
    let cases: Vec<(Option<&str>, &str, &str)> = vec![
        (None, "", "no count is shown when the exempt tables are empty"),
        (Some("・除外 1 件"), EXEMPT_KEEP, "the file table only"),
        (Some("・除外 1 件"), EXEMPT_NOTE, "the directory table only"),
        (Some("・除外 2 件"), &both, "the 2 tables are counted together"),
    ];
    let mut failures = Vec::new();
    for (expected, extra, label) in cases {
        let summary = docs_tree(EXEMPT_FILES, extra).summary();
        match expected {
            None if summary.contains("除外") => failures.push(format!("exclusions are shown: {summary:?}  {label}")),
            Some(want) if !summary.contains(want) => {
                failures.push(format!("expected={want:?} actual={summary:?}  {label}"));
            }
            _ => {}
        }
    }
    report(failures);
}

/// The harness repository reads its self-check values from its own `[docs]` and does not read the location of the separate file under .config/.
#[test]
fn self_check_cases() {
    let declaration = "\n[docs.path_placeholders]\n\"SKILL.md\" = \"skill のファイル名そのものの言及\"\n";
    let old = "[docs]\n\n[docs.path_placeholders]\n\"SKILL.md\" = \"skill のファイル名そのものの言及\"\n";
    let cases = [
        ("passes when declared in its own [docs]", declaration, "", false),
        ("fails when declared only in another file under .config/", "", old, true),
    ];
    let mut failures = Vec::new();
    for (label, own, old, should_fail) in cases {
        let tree = docs_tree(
            &[
                ("own.md", "# 節\n\n`SKILL.md` を読む。\n"),
                (common::HARNESS_MARKER, HARNESS_CARGO),
            ],
            own,
        );
        if !old.is_empty() {
            write(&tree.root, ".config/harness-checks.toml", old);
        }
        let rows = tree.rows();
        let hit = !with_reason(&rows, "missing-path").is_empty();
        if hit != should_fail {
            failures.push(format!("expected={should_fail} actual={hit}  {label}"));
        }
    }
    report(failures);
}

// --- ① File paths inside backticks ---------------------------------------------------------------

#[test]
fn path_cases() {
    // (expected count, files to place, lines to add to TOML, description)
    let cases: &[(usize, Files, &str, &str)] = &[
        (
            0,
            &[("a.md", "# 節\n\n`b.ts` を読む。\n"), ("b.ts", "x\n")],
            "",
            "existing path",
        ),
        (
            1,
            &[("a.md", "# 節\n\n`missing.ts` を読む。\n")],
            "",
            "nonexistent path",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`missing.xyz` は見ない。\n")],
            "",
            "the extension is not covered",
        ),
        (0, &[("a.md", "# 節\n\n`{a,b}.ts`\n")], "", "brace expansion"),
        (0, &[("a.md", "# 節\n\n`app/[id]/page.tsx`\n")], "", "dynamic segment"),
        (0, &[("a.md", "# 節\n\n`lib/*.ts`\n")], "", "glob"),
        (0, &[("a.md", "# 節\n\n`…/x.ts`\n")], "", "elided path"),
        (
            1,
            &[("a.md", "# 節\n\n`~/.claude/x.json`\n")],
            "",
            "a leading ~ (home) fails",
        ),
        (
            1,
            &[("a.md", "# 節\n\n`/etc/x.json`\n")],
            "",
            "a leading / (absolute path) fails",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`~/.claude/x.json`\n")],
            "[docs.path_placeholders]\n\"~/.claude/x.json\" = \"ユーザのホームの設定\"\n",
            "a leading ~ passes when declared",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`/etc/x.json`\n")],
            "[docs.path_placeholders]\n\"/etc/x.json\" = \"OS 側の設定\"\n",
            "a leading / passes when declared",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`~/.claude/sessions/<pid>.json`\n")],
            "",
            "skipped when it contains angle brackets",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`https://example.invalid/x.json`\n")],
            "",
            "a URL with a scheme is skipped",
        ),
        (
            1,
            &[("a.md", "# 節\n\n`example.invalid/x.json`\n")],
            "",
            "checked when there is no scheme",
        ),
        (
            0,
            &[("docs/a.md", "# 節\n\n`../b.ts`\n"), ("b.ts", "x\n")],
            "",
            "hits a tracked file once `..` is resolved",
        ),
        (
            0,
            &[("docs/x/a.md", "# 節\n\n`../../b.ts`\n"), ("b.ts", "x\n")],
            "",
            "`..` is resolved even 2 levels deep",
        ),
        (
            1,
            &[("docs/a.md", "# 節\n\n`../../outside.ts`\n"), ("b.ts", "x\n")],
            "",
            "fails when it leaves the clone after resolving",
        ),
        (
            1,
            &[("docs/a.md", "# 節\n\n`../b.ts`\n"), ("docs/b.ts", "x\n")],
            "",
            "the base is the directory of the document (not relative to the root)",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`@AGENTS.md`\n")],
            "",
            "import syntax (leading @)",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`.md` を編集したとき。\n")],
            "",
            "mention of an extension itself",
        ),
        (
            0,
            &[("a.md", "# 節\n\n```\n`missing.ts`\n```\n")],
            "",
            "the inside of a fence is not checked",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`package.json` は対象リポジトリのもの。\n")],
            "[docs.path_placeholders]\n\"package.json\" = \"対象リポジトリの manifest\"\n",
            "declared as a placeholder",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`src/agents_harness/code/check-exports.ts` を回す。\n")],
            "",
            "a Node path whose directory is gone entirely",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\n`src/agents_harness/code/check-exports.ts` を回す。\n"),
                ("src/agents_harness/code/repoScan.ts", "export {}\n"),
            ],
            "",
            "the directory exists but the file in it does not",
        ),
        (
            1,
            &[("a.md", "# 節\n\n`tsconfig.base.json` を読む。\n")],
            "",
            "a name similar to the directory is not excluded",
        ),
        (
            1,
            &[("a.md", "# 節\n\n`b.ts` を読む。\n"), ("sub/b.ts", "x\n")],
            "",
            "a suffix match does not pass by default",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`b.ts` を読む。\n"), ("sub/b.ts", "x\n")],
            "allow_suffix_match = true\n",
            "with allow_suffix_match = true a suffix match passes too",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, files, extra, label) in cases {
        let rows = docs_tree(files, extra).rows();
        let got = with_reason(&rows, "missing-path");
        if got.len() != *expected {
            failures.push(format!(
                "expected={expected} actual={}  path: {label}  {got:?}",
                got.len()
            ));
        }
    }
    report(failures);
}

/// A name that a document or a comment names for a Rust file must be defined in that file. Each case that fails is
/// paired with one that does not: the name is there or not, the file is there or not, the name moved to another file,
/// the form of the declaration of modules, the English form, and the form broken across lines.
#[test]
fn name_cases() {
    // (expected count of missing-name, files to place, description)
    let cases: &[(usize, Files, &str)] = &[
        (
            0,
            &[
                ("a.md", "# 節\n\n`src/x.rs` の `find_root`。\n"),
                ("src/x.rs", "pub fn find_root() {}\n"),
            ],
            "the name is in the file",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\n`src/x.rs` の `find_root`。\n"),
                ("src/x.rs", "pub fn other() {}\n"),
            ],
            "the name is not in the file",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\n`src/x.rs` の `find_root`。\n"),
                ("src/x.rs", "pub fn other() {}\n"),
                ("src/y.rs", "pub fn find_root() {}\n"),
            ],
            "the name moved to another file",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`src/missing.rs` の `find_root`。\n")],
            "the file is missing (the existence check reports it, so there is no name finding)",
        ),
        (
            0,
            &[
                ("a.md", "# 節\n\n`src/main.rs` の `mod`。\n"),
                ("src/main.rs", "mod a;\n"),
            ],
            "a phrase that refers to the list of mod declarations is not a name",
        ),
        (
            0,
            &[
                ("a.md", "# 節\n\n`find_root` in `src/x.rs`.\n"),
                ("src/x.rs", "pub fn find_root() {}\n"),
            ],
            "the name exists, in the English form",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\n`find_root` of `src/x.rs`.\n"),
                ("src/x.rs", "pub fn other() {}\n"),
            ],
            "the name is missing, in the English form",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\nsrc/x.rs の\n`find_root` を見る。\n"),
                ("src/x.rs", "pub fn other() {}\n"),
            ],
            "the name is missing, in the Japanese form across lines",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\nsee `find_root` in\nsrc/x.rs here.\n"),
                ("src/x.rs", "pub fn other() {}\n"),
            ],
            "the name is missing, in the English form across lines",
        ),
        (
            0,
            &[
                ("a.md", "# 節\n\n```\n`src/x.rs` の `find_root`\n```\n"),
                ("src/x.rs", "pub fn other() {}\n"),
            ],
            "the inside of a fence is not checked",
        ),
    ];
    for (expected, files, description) in cases {
        let rows = docs_tree(files, "").rows();
        let found = with_reason(&rows, "missing-name");
        assert_eq!(found.len(), *expected, "{description}: {rows:?}");
    }
}

/// Code comments are scanned for names when the language is in `[docs] code_extensions` (the default has no Rust).
#[test]
fn name_cases_in_code_comments() {
    let count = |defined: &str, extra: &str| {
        let files: Files = &[
            ("src/y.rs", "//! `src/x.rs` の `find_root`。\nfn y() {}\n"),
            ("src/x.rs", defined),
        ];
        with_reason(&docs_tree(files, extra).rows(), "missing-name").len()
    };
    let rust = "code_extensions = [\"rs\"]\n";
    assert_eq!(count("pub fn other() {}\n", rust), 1, "the name is missing");
    assert_eq!(count("pub fn find_root() {}\n", rust), 0, "the name exists");
    assert_eq!(
        count("pub fn other() {}\n", ""),
        0,
        "not checked when the language is not in code_extensions"
    );
}

/// The message of a missing name says where the name is now and how to fix it, and the summary line counts the names.
#[test]
fn name_message_and_summary() {
    let moved = docs_tree(
        &[
            ("a.md", "# 節\n\n`src/x.rs` の `find_root`。\n"),
            ("src/x.rs", "pub fn other() {}\n"),
            ("src/y.rs", "pub fn find_root() {}\n"),
        ],
        "",
    );
    let rows = moved.rows();
    let detail = field(with_reason(&rows, "missing-name")[0], "detail").to_string();
    assert!(detail.contains("src/y.rs"), "{detail}");
    assert!(
        moved.summary().contains("1 names（チェックしなかった名前 0 件）"),
        "{}",
        moved.summary()
    );
    let gone = docs_tree(
        &[
            ("a.md", "# 節\n\n`src/x.rs` の `find_root`。\n"),
            ("src/x.rs", "pub fn other() {}\n"),
        ],
        "",
    );
    let rows = gone.rows();
    let detail = field(with_reason(&rows, "missing-name")[0], "detail").to_string();
    assert!(!detail.contains("定義があるのは"), "{detail}");
    assert!(detail.contains("この記述を直す"), "{detail}");
}

/// Targets under gitignore need not exist. A candidate pointing outside the clone does not cut short the judgment of the
/// rest. The gitignore judgment matches candidates even for paths containing non-ASCII characters.
#[test]
fn path_ignore_cases() {
    let raws = |files: &[(&str, &str)]| -> Vec<String> {
        with_reason(&docs_tree(files, "").rows(), "missing-path")
            .iter()
            .map(|row| field(row, "raw").to_string())
            .collect()
    };
    let mut failures = Vec::new();
    let got = raws(&[
        ("a.md", "# 節\n\n`build/out.js` は生成物。\n"),
        (".gitignore", "build/\n"),
    ]);
    if !got.is_empty() {
        failures.push(format!("flags gitignored targets: {got:?}"));
    }
    let got = raws(&[
        (
            "a.md",
            "# 節\n\n`../../outside.mjs` は clone の外。`build/out.js` は生成物。\n",
        ),
        (".gitignore", "build/\n"),
    ]);
    if got.iter().any(|raw| raw == "build/out.js") {
        failures.push(format!(
            "a candidate that points outside the clone cuts off the gitignore check: {got:?}"
        ));
    }
    if !got.iter().any(|raw| raw == "../../outside.mjs") {
        failures.push(format!(
            "candidates that point outside the clone no longer fail: {got:?}"
        ));
    }
    let got = raws(&[
        (
            "a.md",
            "# 節\n\n`build/日本語.js` は生成物。`src/日本語.js` は実在しない。\n",
        ),
        (".gitignore", "build/\n"),
    ]);
    if got.iter().any(|raw| raw == "build/日本語.js") {
        failures.push(format!("flags gitignored targets that contain non-ASCII: {got:?}"));
    }
    if !got.iter().any(|raw| raw == "src/日本語.js") {
        failures.push(format!("lets a nonexistent path that contains non-ASCII pass: {got:?}"));
    }
    report(failures);
}

// --- ③ References from code comments to documents ------------------------------------------------

const DOC: &str = "# 節\n\n本文。\n\n# 別の節\n\n本文。\n";

#[test]
fn code_cases() {
    // (failing count, files to place, description, additional TOML)
    let cases: &[(usize, Files, &str, &str)] = &[
        (
            0,
            &[("a.md", DOC), ("s.py", "# → a.md#別の節\nx = 1\n")],
            "existing document#heading",
            "",
        ),
        (
            1,
            &[("a.md", DOC), ("s.py", "# → a.md#無い節\nx = 1\n")],
            "nonexistent heading",
            "",
        ),
        (1, &[("a.md", DOC), ("s.py", "# → a.md\nx = 1\n")], "no anchor", ""),
        (
            1,
            &[("a.md", DOC), ("s.py", "# → missing.md#節\nx = 1\n")],
            "an undeclared external document fails",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s.py", "# → missing.md#節\nx = 1\n")],
            "what is declared in [docs.path_placeholders] passes",
            "[docs.path_placeholders]\n\"missing.md\" = \"外部の文書\"\n",
        ),
        (
            0,
            &[("a.md", DOC), ("s.rb", "# → a.md\n")],
            "a file extension that is not covered",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s_test.py", "# → a.md\n")],
            "*_test.py is skipped",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("test_s.py", "# → a.md\n")],
            "test_*.py is skipped",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s.test.ts", "// → a.md\n")],
            "*.test.ts is skipped",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s-cases.py", "# → a.md\n")],
            "decision tables (*-cases.py) are skipped",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s.py", "# 生成物は web/a.md に出る\n")],
            "a part of a path is not picked up",
            "[docs.path_placeholders]\n\"web/a.md\" = \"生成物のパス\"\n",
        ),
        (
            0,
            &[("a.md", DOC), ("s.py", "# → a.md#別の節）と書いてある。\n")],
            "a full-width parenthesis after the anchor",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s.py", "# → a.md#別の節、そのあと\n")],
            "a Japanese comma after the anchor",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s.py", "INDEX = \"a.md\"\n")],
            "a setting default value requires no anchor",
            "",
        ),
        (
            0,
            &[
                ("a.md", DOC),
                ("README.md", "# 見出し\n"),
                ("s.py", "# 人間向けの入口は README.md\nx = 1\n"),
            ],
            "naming an entry point (for people)",
            "",
        ),
        (
            0,
            &[
                ("a.md", DOC),
                ("AGENTS.md", "# 目次\n"),
                ("s.py", "# 共通指示の入口は AGENTS.md\nx = 1\n"),
            ],
            "naming an entry point ([docs] index)",
            "",
        ),
        (
            0,
            &[
                ("a.md", DOC),
                ("CLAUDE.md", "@AGENTS.md\n"),
                ("s.py", "# Claude の入口は CLAUDE.md\nx = 1\n"),
            ],
            "naming an entry point (for Claude)",
            "",
        ),
        (
            1,
            &[
                ("a.md", DOC),
                ("CLAUDE.md", "@AGENTS.md\n"),
                ("s.py", "# → CLAUDE.md#無い節\nx = 1\n"),
            ],
            "a nonexistent heading fails even in an entry point (CLAUDE.md)",
            "",
        ),
        (
            1,
            &[
                ("a.md", DOC),
                ("README.md", "# 見出し\n"),
                ("s.py", "# → README.md#無い節\nx = 1\n"),
            ],
            "a nonexistent heading fails even in an entry point",
            "",
        ),
        (
            1,
            &[
                ("a.md", DOC),
                ("AGENTS.md", "# 目次\n"),
                ("s.py", "# 入口は AGENTS.md\nx = 1\n"),
            ],
            "after index is moved, the former entry point cannot be named this way",
            "index = \"a.md\"\n",
        ),
        (
            1,
            &[("a.md", DOC), ("s.py", "HINT = \"a.md#無い節 を見る\"\n")],
            "a nonexistent heading inside a string fails",
            "",
        ),
        (
            1,
            &[("a.md", DOC), ("s.ts", "const HINT = \"a.md#無い節\";\n")],
            "existence is checked even in a string on a line without any comment",
            "",
        ),
        (
            1,
            &[("sub/a.md", DOC), ("s.py", "# 名前だけで書いた a.md を見る\nx = 1\n")],
            "by default a .md given by file name only fails",
            "",
        ),
        (
            0,
            &[("sub/a.md", DOC), ("s.py", "# 名前だけで書いた a.md を見る\nx = 1\n")],
            "with allow_suffix_match = true a .md given by file name only passes too",
            "allow_suffix_match = true\n",
        ),
        (
            1,
            &[("sub/a.md", DOC), ("s.py", "# 名前だけで書いた b.md を見る\nx = 1\n")],
            "even with allow_suffix_match = true a nonexistent .md fails",
            "allow_suffix_match = true\n",
        ),
        (
            0,
            &[("a.md", DOC), ("docs/s.py", "# → ../a.md#別の節\nx = 1\n")],
            "a .md that hits once `..` is resolved",
            "",
        ),
        (
            1,
            &[("a.md", DOC), ("docs/s.py", "# → ../../outside.md#節\nx = 1\n")],
            "a .md that leaves the clone after resolving fails",
            "",
        ),
        (
            1,
            &[("a.md", DOC), ("s.py", "# 実体は /etc/x.md にある\nx = 1\n")],
            "a .md with a leading / fails",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s.py", "# 一覧は `<置き場>/README.md`\nx = 1\n")],
            "not picked up from the / after angle brackets",
            "",
        ),
        (
            0,
            &[
                ("a.md", DOC),
                ("s.py", "# 全部見る: `.agents/skills/*/SKILL.md`\nx = 1\n"),
            ],
            "not picked up from the / after a glob",
            "",
        ),
        (
            0,
            &[
                ("a.md", DOC),
                ("s.py", "# 出典は https://example.invalid/x.md\nx = 1\n"),
            ],
            "not picked up from what follows a URL scheme",
            "",
        ),
        (
            0,
            &[
                ("a.md", DOC),
                ("s.py", "\"\"\"説明。\n\n→ a.md#別の節\n\"\"\"\nx = 1\n"),
            ],
            "docstrings are checked",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("s.ts", "/* → a.md#別の節 */\nconst x = 1;\n")],
            "block comments are checked",
            "",
        ),
        (
            1,
            &[
                ("docs/adr/0001-x.md", DOC),
                ("s.py", "# 判定の順序は ADR 0067 に書いてある\n"),
            ],
            "an ADR number that is not in this repository fails",
            "",
        ),
        (
            0,
            &[
                ("docs/adr/0001-x.md", DOC),
                ("s.py", "# 判定の順序は example-repo の ADR 0067 に書いてある\n"),
            ],
            "passes with the repository name added",
            "",
        ),
        (
            0,
            &[
                ("docs/adr/0001-x.md", DOC),
                ("s.py", "# 判定の順序は ADR 0001 に書いてある\n"),
            ],
            "an ADR number of this repository passes",
            "",
        ),
        (
            0,
            &[
                ("docs/adr/0001-x.md", DOC),
                ("s.py", "REASON = \"ADR 0067: これは表示文字列\"\n"),
            ],
            "writing conventions are not applied to display strings",
            "",
        ),
        (
            0,
            &[
                ("docs/adr/0001-x.md", DOC),
                ("s.py", "# 判定の順序は ADR 0067 に書いてある\n"),
            ],
            "turned off with require_adr_qualifier = false",
            "require_adr_qualifier = false\n",
        ),
        (
            1,
            &[("a.md", DOC), ("tools/t.sh", "# 手順は work/rules.md に書く\n")],
            "a nonexistent document in a comment of a .sh in a non-exempt directory fails",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("tools/t.sh", "# 手順は work/rules.md に書く\n")],
            ".sh comments in a directory exempted by [docs.exempt_dirs] are not checked",
            "\n[docs.exempt_dirs]\n\"tools/\" = \"テストのデータ\"\n",
        ),
        (
            0,
            &[("a.md", DOC), ("tools/t.sh", "# 手順は work/rules.md に書く\n")],
            ".sh comments exempted by [docs.exempt] are not checked",
            "\n[docs.exempt]\n\"tools/t.sh\" = \"テストのデータ\"\n",
        ),
        (
            1,
            &[("a.md", DOC), ("tools-extra/t.sh", "# 手順は work/rules.md に書く\n")],
            "a .sh in a directory that is only spelled like an exempt one is not exempted",
            "\n[docs.exempt_dirs]\n\"tools/\" = \"テストのデータ\"\n",
        ),
        (
            1,
            &[("a.md", DOC), ("conf/c.toml", "# 手順は work/rules.md に書く\n")],
            "a nonexistent document in a comment of a settings file in a non-exempt directory fails",
            "",
        ),
        (
            0,
            &[("a.md", DOC), ("conf/c.toml", "# 手順は work/rules.md に書く\n")],
            "settings file comments in a directory exempted by [docs.exempt_dirs] are not checked",
            "\n[docs.exempt_dirs]\n\"conf/\" = \"外部の設定\"\n",
        ),
    ];
    report(failing_rows(cases, |(expected, files, label, extra)| {
        let rows = docs_tree(files, extra).rows();
        let got: Vec<&Value> = rows.iter().filter(|row| !field(row, "from").ends_with(".md")).collect();
        let wrong = (got.len() != *expected)
            .then(|| format!("expected={expected} actual={}  code: {label}  {got:?}", got.len()));
        wrong.into_iter().collect()
    }));
}

/// A token pointing outside the clone does not pass even if a file with the same name exists outside.
#[test]
fn code_outside_tree() {
    let tree = docs_tree(&[("s.py", "# → ../outside.md\nx = 1\n")], "");
    write(&tree.scratch.path, "outside.md", "# 節\n");
    let rows = tree.rows();
    assert_eq!(
        with_reason(&rows, "unknown-doc").len(),
        1,
        "lets a .md token that points outside the clone pass: {rows:?}"
    );
}

// --- ⑥ Paths in backticks inside code comments ---------------------------------------------------

#[test]
fn comment_path_cases() {
    let string_with_slash_star = "const files = ['**/*.test.ts'];\nconst p = `lib/missing.ts`;\n";
    // (expected count, files to place, additional TOML, description)
    let cases: &[(usize, Files, &str, &str)] = &[
        (
            1,
            &[("s.py", "# `lib/missing.ts` を読む\nx = 1\n")],
            "",
            "a nonexistent path in a comment",
        ),
        (
            0,
            &[("s.py", "# `lib/there.ts` を読む\nx = 1\n"), ("lib/there.ts", "x\n")],
            "",
            "an existing path in a comment",
        ),
        (
            1,
            &[("s.py", "\"\"\"説明。\n\n`lib/missing.ts` を読む。\n\"\"\"\nx = 1\n")],
            "",
            "inside a docstring",
        ),
        (
            1,
            &[("s.ts", "// `lib/missing.ts` を読む\nconst x = 1;\n")],
            "",
            "inside a line comment",
        ),
        (
            1,
            &[("s.ts", "/* `lib/missing.ts` を読む */\nconst x = 1;\n")],
            "",
            "inside a block comment",
        ),
        (
            0,
            &[("s.ts", "const p = `lib/missing.ts`;\n")],
            "",
            "the inside of a template literal is not checked",
        ),
        (
            0,
            &[("s.py", "PATH = \"`lib/missing.ts`\"\n")],
            "",
            "the inside of a string is not checked",
        ),
        (
            0,
            &[("s.ts", string_with_slash_star)],
            "",
            "/* inside a string does not swallow the code after it",
        ),
        (
            0,
            &[
                ("s.py", "# `build/out.js` は生成物\nx = 1\n"),
                (".gitignore", "build/\n"),
            ],
            "",
            "a gitignored target passes",
        ),
        (
            0,
            &[("s.py", "# `package.json` は対象リポジトリのもの\nx = 1\n")],
            "[docs.path_placeholders]\n\"package.json\" = \"対象リポジトリの manifest\"\n",
            "a placeholder passes",
        ),
        (
            0,
            &[("s.py", "# `src/agents_harness/code/check-exports.ts` を回す\nx = 1\n")],
            "",
            "a Node path whose directory is gone entirely passes",
        ),
        (
            0,
            &[("docs/s.py", "# `../b.ts` を読む\nx = 1\n"), ("b.ts", "x\n")],
            "",
            "`..` in a comment hits once resolved",
        ),
        (
            1,
            &[("docs/s.py", "# `../../outside.ts` を読む\nx = 1\n"), ("b.ts", "x\n")],
            "",
            "fails when `..` in a comment leaves the clone",
        ),
        (
            1,
            &[("s.py", "# `/etc/x.json` を見る\nx = 1\n")],
            "",
            "a leading / in a comment fails",
        ),
        (
            0,
            &[("s.py", "# `https://example.invalid/x.json` を見る\nx = 1\n")],
            "",
            "a URL with a scheme in a comment is skipped",
        ),
        (
            0,
            &[("s.py", "# `~/.claude/x.json` を見る\nx = 1\n")],
            "[docs.path_placeholders]\n\"~/.claude/x.json\" = \"ユーザのホームの設定\"\n",
            "a leading ~ in a comment passes too when declared",
        ),
        (
            1,
            &[("s.py", "# `there.ts` を読む\nx = 1\n"), ("lib/there.ts", "x\n")],
            "",
            "by default a suffix match does not pass",
        ),
        (
            0,
            &[("s.py", "# `there.ts` を読む\nx = 1\n"), ("lib/there.ts", "x\n")],
            "allow_suffix_match = true\n",
            "with allow_suffix_match = true a suffix match passes too",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, files, extra, label) in cases {
        let rows = docs_tree(files, extra).rows();
        let got: Vec<&Value> = with_reason(&rows, "missing-path")
            .into_iter()
            .filter(|row| !field(row, "from").ends_with(".md"))
            .collect();
        if got.len() != *expected {
            failures.push(format!(
                "expected={expected} actual={}  comment-path: {label}  {got:?}",
                got.len()
            ));
        }
    }
    report(failures);
}

// --- Coverage of the table of contents, and settings that turn the check off ---------------------

#[test]
fn coverage_cases() {
    let files: &[(&str, &str)] = &[
        ("AGENTS.md", "# 目次\n\n- [原則](./docs/rules.md#原則)\n"),
        ("docs/rules.md", "# 原則\n\n本文\n\n# 取りこぼした節\n\n本文\n"),
    ];
    let tree = docs_tree(files, "");
    let done = tree.run("docs", &[]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "failed although coverage is turned off: {}",
        text(&done.stdout)
    );
    let tree = docs_tree(files, "");
    tree.config("[docs]\nenabled = true\nrequire_index_coverage = true\nindex = \"AGENTS.md\"\nroots = [\"docs\"]\n");
    let done = tree.run("docs", &[]);
    assert!(
        done.status.code() == Some(1) && text(&done.stdout).contains("not-in-index"),
        "does not catch the omission from the table of contents: {}",
        text(&done.stdout)
    );
}

#[test]
fn coverage_at_depth_1_asks_for_level_1_only() {
    const SETTINGS: &str = "[docs]\nrequire_index_coverage = true\nroots = [\"docs\"]\nindex_heading_depth = 1\n";
    const INDEX: (&str, &str) = ("AGENTS.md", "# 目次\n\n- [原則](./docs/rules.md#原則)\n");
    // Passing example: a heading of level 2 without a row.
    let tree = docs_tree(&[INDEX, ("docs/rules.md", "# 原則\n\n## 細目\n\n本文\n")], "");
    tree.config(SETTINGS);
    let done = tree.run("docs", &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    // Failing example: a heading of level 1 without a row.
    let tree = docs_tree(&[INDEX, ("docs/rules.md", "# 原則\n\n# 行の無い節\n\n本文\n")], "");
    tree.config(SETTINGS);
    let done = tree.run("docs", &[]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(1) && out.contains("not-in-index") && out.contains("行の無い節"),
        "does not catch a level-1 heading without a row: {out}"
    );
}

#[test]
fn disabled_case() {
    let tree = docs_tree(&[("a.md", "# 節\n\n[x](./missing.md)\n")], "");
    tree.config("[docs]\nenabled = false\n");
    let done = tree.run("docs", &[]);
    assert!(
        done.status.code() == Some(0) && text(&done.stdout).contains("enabled = false"),
        "ran with enabled = false: {}",
        text(&done.stdout)
    );
}

// --- ⑧ Whether a link label names its destination ------------------------------------------------

const LABEL_TARGET: &str = "# 行き先の見出し\n\n# 節の名前\n\n本文。\n\n# バッククォートを含む `名前` の節\n\n本文。\n\n\
# ふるまいのオン / オフ\n\n本文。\n\n# write-article [1] 記事執筆\n\n本文。\n";
const ADR_TARGET: &str = "docs/adr/0007-decide-something.md";
const CODE_BEFORE_LINK: &str = "代替画面バッファ（`ESC [?1049h`）は使わない。\n\n本文が続く。\n\n";

/// (expected count, label, anchor, description, destination, body placed before the link, finding line)
type LabelCase<'a> = (usize, &'a str, &'a str, &'a str, &'a str, &'a str, Option<u64>);

#[test]
fn label_cases() {
    let target = "docs/target.md";
    // (expected count, label, anchor, description, destination, body placed before the link, finding line)
    let cases: &[LabelCase] = &[
        (
            0,
            "行き先の見出し / 節の名前",
            "節の名前",
            "A is the H1",
            target,
            "",
            None,
        ),
        (
            0,
            "target.md / 節の名前",
            "節の名前",
            "A is the file name",
            target,
            "",
            None,
        ),
        (
            0,
            "docs/target.md / 節の名前",
            "節の名前",
            "A is the path relative to the repository root",
            target,
            "",
            None,
        ),
        (
            0,
            "行き先の見出し / バッククォートを含む 名前 の節",
            "バッククォートを含む-名前-の節",
            "the label drops the inline code of the heading",
            target,
            "",
            None,
        ),
        (
            0,
            "ふるまいのオン / オフ",
            "ふるまいのオン--オフ",
            "the whole label is the heading (the heading contains /)",
            target,
            "",
            None,
        ),
        (
            0,
            "節の名前",
            "節の名前",
            "not covered because it is not in the A / B form",
            target,
            "",
            None,
        ),
        (
            1,
            "別の文書の名前 / 節の名前",
            "節の名前",
            "A does not name the destination",
            target,
            "",
            None,
        ),
        (
            1,
            "行き先の見出し / 別の節",
            "節の名前",
            "B does not match the heading of the anchor",
            target,
            "",
            None,
        ),
        (
            1,
            "行き先 / 節の名前",
            "節の名前",
            "A is a short form of the H1",
            target,
            "",
            None,
        ),
        (
            1,
            "行き先の見出し / 節",
            "節の名前",
            "B is a short form of the heading",
            target,
            "",
            None,
        ),
        (
            0,
            "ADR 0007 / 節の名前",
            "節の名前",
            "A is an ADR number",
            ADR_TARGET,
            "",
            None,
        ),
        (
            0,
            "行き先の見出し / 節の名前",
            "節の名前",
            "an ADR can also be named by its H1",
            ADR_TARGET,
            "",
            None,
        ),
        (
            1,
            "ADR 0008 / 節の名前",
            "節の名前",
            "the ADR number differs from the destination",
            ADR_TARGET,
            "",
            None,
        ),
        (
            1,
            "ADR / 節の名前",
            "節の名前",
            "an ADR without a number does not count as naming the destination",
            ADR_TARGET,
            "",
            None,
        ),
        (
            0,
            "行き先の見出し / 節の名前",
            "節の名前",
            "inline code containing [ comes before",
            target,
            CODE_BEFORE_LINK,
            None,
        ),
        (
            1,
            "別の文書の名前 / 節の名前",
            "節の名前",
            "a mismatch after inline code containing [",
            target,
            CODE_BEFORE_LINK,
            Some(7),
        ),
        (
            0,
            "write-article [1] 記事執筆",
            "write-article-1-記事執筆",
            "the whole label is a heading that contains square brackets",
            target,
            "",
            None,
        ),
        (
            0,
            "行き先の見出し / write-article [1] 記事執筆",
            "write-article-1-記事執筆",
            "B matches a heading that contains square brackets",
            target,
            "",
            None,
        ),
        (
            1,
            "行き先の見出し / write-article [2] 記事執筆",
            "write-article-1-記事執筆",
            "B contains square brackets and does not match the heading of the anchor",
            target,
            "",
            None,
        ),
        (
            1,
            "別の文書の名前 / write-article [1] 記事執筆",
            "write-article-1-記事執筆",
            "A does not name the destination (the label has square brackets)",
            target,
            "",
            None,
        ),
        (
            0,
            "行き先の見出し / 節の名前",
            "節の名前",
            "an unclosed [ comes before",
            target,
            "文中に [ が 1 つ在る。\n\n",
            None,
        ),
    ];
    let mut failures = Vec::new();
    for (expected, label, anchor, note, target, before, line) in cases {
        let path = Path::new(target);
        let name = path.file_name().unwrap().to_string_lossy();
        let source = path.parent().unwrap().join("from.md").display().to_string();
        let body = format!("# 参照元\n\n{before}[{label}](./{name}#{anchor})\n");
        let rows = docs_tree(&[(target, LABEL_TARGET), (&source, &body)], "").rows();
        let got: Vec<&Value> = rows
            .iter()
            .filter(|row| field(row, "reason").starts_with("label-"))
            .collect();
        if got.len() != *expected {
            failures.push(format!(
                "expected={expected} actual={}  label: {note}  {got:?}",
                got.len()
            ));
        } else if let (Some(line), Some(first)) = (line, got.first())
            && first["line"].as_u64() != Some(*line)
        {
            failures.push(format!(
                "the line of the finding differs expected={line} actual={}  label: {note}",
                first["line"]
            ));
        }
    }
    report(failures);
}

/// The wording when the heading side does not match (the heading is looked up with Python's repr).
#[test]
fn label_heading_detail() {
    let body = "# 参照元\n\n[行き先の見出し / 別の節](./target.md#節の名前)\n";
    let rows = docs_tree(&[("docs/target.md", LABEL_TARGET), ("docs/from.md", body)], "").rows();
    let details: Vec<&str> = with_reason(&rows, "label-heading")
        .iter()
        .map(|row| field(row, "detail"))
        .collect();
    assert_eq!(
        details,
        vec!["リンクの文字列の見出し名が `#節の名前` と一致しない（見出しは '節の名前'）"]
    );
}

// --- References inside config files (.toml) ------------------------------------------------------

/// The form of guard's own decision table (.config/agent-harness-cases.toml). Commands
/// contain fictitious paths.
const CASES_TOML: &str = "[[config]]\nexpect = \"deny\"\ncommand = \"printf x >> /tmp/x.md\"\n";
/// The form of the record of applying the template (.config/agent-harness-template.toml). Keeps, as keys, the seed
/// paths that the derived repository deleted.
const RECORD_TOML: &str =
    "applied = [\"agents-md\"]\n\n[files]\n\"docs/gone-seed.md\" = \"2222222222222222222222222222222222222222\"\n";

#[test]
fn toml_ref_cases() {
    // (expected count, reason to look at, lines to add to TOML, files to place, description)
    let cases: &[(usize, &str, &str, Files, &str)] = &[
        (
            1,
            "foreign-adr",
            "[docs.path_placeholders]\n\"x.py\" = \"ADR 0003 が経緯として言及する\"\n",
            &[],
            "a nonexistent ADR number in a reason field of the settings",
        ),
        (
            1,
            "foreign-adr",
            "# ADR 0009 の出典\n",
            &[],
            "a nonexistent ADR number in a comment of the settings",
        ),
        (
            0,
            "foreign-adr",
            "[docs.path_placeholders]\n\"x.py\" = \"example-repo の ADR 0003 が言及する\"\n",
            &[],
            "qualified as an external ADR",
        ),
        (
            0,
            "foreign-adr",
            "[docs.path_placeholders]\n\"x.py\" = \"ADR 0003 が経緯として言及する\"\n",
            &[("docs/adr/0003-decide-something.md", "# 決定\n\n本文。\n")],
            "the ADR with that number exists",
        ),
        (
            0,
            "foreign-adr",
            "[docs.path_placeholders]\n\"x.py\" = \"ADR 0003 が経緯として言及する\"\n",
            &[("docs/adr/0003-Decide-Something.md", "# 決定\n\n本文。\n")],
            "the ADR with that number exists (its name has uppercase letters; it counts as an ADR, as in adr-next)",
        ),
        (
            0,
            "foreign-adr",
            "[docs.path_placeholders]\n\"x.py\" = \"ADR 0003 が経緯として言及する\"\n",
            &[("docs/adr/0003-決定.md", "# 決定\n\n本文。\n")],
            "the ADR with that number exists (its name is in Japanese)",
        ),
        (
            1,
            "foreign-adr",
            "[docs.path_placeholders]\n\"x.py\" = \"ADR 0003 が経緯として言及する\"\n",
            &[("docs/adr/003-decide-something.md", "# 決定\n\n本文。\n")],
            "a name with a 3-digit number does not count as an ADR",
        ),
        (
            1,
            "unknown-doc",
            "[docs.path_placeholders]\n\"x.py\" = \"理由は docs/gone.md#節 にある\"\n",
            &[],
            "the reason field points to a nonexistent document",
        ),
        (
            1,
            "missing-anchor",
            "[docs.path_placeholders]\n\"x.py\" = \"理由は docs/doc.md#無い節 にある\"\n",
            &[],
            "the heading in the reason field does not exist",
        ),
        (
            0,
            "missing-anchor",
            "[docs.path_placeholders]\n\"x.py\" = \"理由は docs/doc.md#別の節 にある\"\n",
            &[],
            "both the document and the heading in the reason field exist",
        ),
        (
            0,
            "no-anchor",
            "[docs]\nindex = \"docs/doc.md\"\n",
            &[],
            "naming without a heading does not fail",
        ),
        // Decision tables (*-cases.toml) are not looked at. Commands in the tables contain fictitious paths.
        (
            0,
            "unknown-doc",
            "",
            &[(".config/agent-harness-cases.toml", CASES_TOML)],
            "fictitious paths in commands of a decision table are not checked",
        ),
        (
            1,
            "unknown-doc",
            "",
            &[(".config/other.toml", CASES_TOML)],
            "the same path in a .toml that is not a decision table is checked",
        ),
        // The record of applying the template is not looked at. Deleted seed paths are also kept so that they are not
        // placed again.
        (
            0,
            "unknown-doc",
            "",
            &[(".config/agent-harness-template.toml", RECORD_TOML)],
            "deleted seed paths in the record of applying the template are not checked",
        ),
        (
            1,
            "unknown-doc",
            "",
            &[(".config/agent-harness-templates.toml", RECORD_TOML)],
            "the same path in a .toml that is not the record is checked",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, reason, extra, files, note) in cases {
        let mut all: Vec<(&str, &str)> = vec![("docs/doc.md", DOC)];
        all.extend_from_slice(files);
        let rows = docs_tree(&all, extra).rows();
        let got: Vec<&Value> = with_reason(&rows, reason)
            .into_iter()
            .filter(|row| field(row, "from").ends_with(".toml"))
            .collect();
        if got.len() != *expected {
            failures.push(format!(
                "expected={expected} actual={}  toml-ref: {note}  {rows:?}",
                got.len()
            ));
        }
    }
    report(failures);
}

// --- ADR conventions (status, list, and back links from referrers) -------------------------------

fn adr_index(mark: &str) -> String {
    format!("# ADR\n\n- [0001](./0001-a.md) — 決定 A{mark}\n- [0002](./0002-b.md) — 決定 B\n")
}

fn adr(number: &str, status: &str, extra: &str) -> String {
    format!("# ADR {number}: 決定\n\n- ステータス: {status}\n{extra}\n# 決定\n\n本文。\n")
}

/// A list and ADRs written in English (both English and Japanese are always accepted).
fn adr_index_en(mark: &str) -> String {
    format!("# ADR\n\n- [0001](./0001-a.md) — Decision A{mark}\n- [0002](./0002-b.md) — Decision B\n")
}

fn adr_en(number: &str, status: &str, extra: &str) -> String {
    format!("# ADR {number}: Decision\n\n- Status: {status}\n{extra}\n# Decision\n\nBody.\n")
}

/// (expected count, reason to look at, files, description, additional TOML)
type AdrCase<'a> = (usize, &'a str, Vec<(&'a str, String)>, &'a str, &'a str);

#[test]
fn adr_cases() {
    let plain = adr_index("");
    let marked = adr_index("（置き換え → 0002）");
    let marked_retracted = adr_index("（取り下げ → 0002）");
    let retracted1 = adr("0001", "取り下げ（→ 0002）", "");
    let rejected1 = adr("0001", "却下（→ 0002）", "");
    let adopted1 = adr("0001", "採用", "");
    let adopted2 = adr("0002", "採用", "");
    let replaced1 = adr("0001", "置き換え（→ [ADR 0002](./0002-b.md)）", "");
    let replaced1_short = adr("0001", "置き換え（→ 0002）", "");
    let source_line = "- 参照元: [docs/x.md](../x.md)\n";
    let partly_replaced1 = adr("0001", "採用（一部置き換え → 0002）", source_line);
    let x_plain = "# X\n\n本文。\n";
    let madr = "---\nstatus: accepted\n---\n# 0003 例の決定\n\n本文。\n";
    let madr_index = "# ADR\n\n| 番号 | 題 | 状態 |\n| [0003](./0003-m.md) | 例の決定 | accepted |\n";
    // An English clone, and a clone mixing Japanese and English.
    let plain_en = adr_index_en("");
    let marked_en = adr_index_en(" (superseded → 0002)");
    let marked_en_link = adr_index_en(" (superseded → [ADR 0002](./0002-b.md))");
    let adopted1_en = adr_en("0001", "Accepted", "");
    let adopted2_en = adr_en("0002", "Accepted", "");
    let superseded1_en = adr_en("0001", "Superseded by [ADR 0002](./0002-b.md)", "");
    let withdrawn1_en = adr_en("0001", "Withdrawn (→ 0002)", "");
    let marked_withdrawn_en = adr_index_en(" (withdrawn → 0002)");
    let source_line_en = "- Referenced by: [docs/x.md](../x.md)\n";
    // (expected count, reason to look at, files, description, additional TOML)
    let cases: Vec<AdrCase> = vec![
        (
            1,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", plain.clone()),
                (
                    "docs/adr/0001-a.md",
                    "# ADR 0001: 決定\n\n- 日付: 2026-01-01\n\n# 決定\n\n本文。\n".into(),
                ),
            ],
            "no status field",
            "",
        ),
        (
            0,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", adopted1.clone()),
            ],
            "has a status field",
            "",
        ),
        (
            0,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", plain.clone()),
                (
                    "docs/adr/0001-a.md",
                    "# ADR 0001: 決定\n\n- 状態: 採用\n\n# 決定\n\n本文。\n".into(),
                ),
            ],
            "the field is spelled `状態`",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", replaced1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "withdrawn but not marked in the index",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked.clone()),
                ("docs/adr/0001-a.md", replaced1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "withdrawn and also marked in the index",
            "",
        ),
        (
            1,
            "adr-wrongly-marked",
            vec![
                ("docs/adr/README.md", marked.clone()),
                ("docs/adr/0001-a.md", adopted1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "in force but marked in the index",
            "",
        ),
        (
            0,
            "adr-wrongly-marked",
            vec![
                (
                    "docs/adr/README.md",
                    "# ADR\n\n- [0001](./0001-a.md) — 旧方式の廃止を決める\n".into(),
                ),
                ("docs/adr/0001-a.md", adopted1.clone()),
            ],
            "the title contains a withdrawal word",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain.clone()),
                (
                    "docs/adr/0001-a.md",
                    "# ADR 0001: 決定\n\n- ステータス: 採用だったが\n  いまは置き換え（→ 0002）\n\n# 決定\n\n本文。\n"
                        .into(),
                ),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "the withdrawal is written on a continuation line",
            "",
        ),
        (
            1,
            "adr-dead-pointer",
            vec![
                ("docs/adr/README.md", marked.clone()),
                ("docs/adr/0001-a.md", replaced1_short.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr("0002", "採用（いまの答えは [ADR 0001](./0001-a.md)）", ""),
                ),
            ],
            "the status refers to a decision that is no longer in force",
            "",
        ),
        (
            0,
            "adr-dead-pointer",
            vec![
                ("docs/adr/README.md", plain.clone()),
                (
                    "docs/adr/0001-a.md",
                    adr("0001", "採用（関連は [ADR 0002](./0002-b.md)）", ""),
                ),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "the status refers to a decision in force",
            "",
        ),
        (
            0,
            "adr-dead-pointer",
            vec![
                ("docs/adr/README.md", marked.clone()),
                ("docs/adr/0001-a.md", replaced1_short.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr("0002", "採用。[ADR 0001](./0001-a.md) を置き換える", ""),
                ),
            ],
            "the replacing side names the other one",
            "",
        ),
        (
            1,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", adr("0001", "採用", source_line)),
                ("docs/x.md", x_plain.into()),
            ],
            "the referrer has no backlink",
            "",
        ),
        (
            0,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", adr("0001", "採用", source_line)),
                ("docs/x.md", "# X\n\n[ADR 0001](./adr/0001-a.md) を参照。\n".into()),
            ],
            "the referrer has a backlink",
            "",
        ),
        (
            0,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", marked.clone()),
                ("docs/adr/0001-a.md", adr("0001", "置き換え（→ 0002）", source_line)),
                ("docs/adr/0002-b.md", adopted2.clone()),
                ("docs/x.md", x_plain.into()),
            ],
            "referrers of a replaced decision are not checked",
            "",
        ),
        (
            0,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", adr("0001", "却下（→ 0002）", source_line)),
                ("docs/adr/0002-b.md", adopted2.clone()),
                ("docs/x.md", x_plain.into()),
            ],
            "referrers of a rejected decision are not checked (the withdrawal words are one set, and the backlink check also reads `却下`)",
            "",
        ),
        (
            1,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", partly_replaced1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
                ("docs/x.md", x_plain.into()),
            ],
            "referrers of an ADR in force that was only partly replaced are still checked (the backlink check looks for the word only at the start)",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", retracted1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "the status is `取り下げ` and there is no mark in the index",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked_retracted.clone()),
                ("docs/adr/0001-a.md", retracted1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "the status is `取り下げ` and the index line has the `（取り下げ → …）` mark",
            "",
        ),
        (
            1,
            "adr-wrongly-marked",
            vec![
                ("docs/adr/README.md", marked_retracted.clone()),
                ("docs/adr/0001-a.md", adopted1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "in force but the index has the `（取り下げ → …）` mark",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", rejected1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "the status is `却下` and there is no mark in the index",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", adr_index_en("")),
                ("docs/adr/0001-a.md", withdrawn1_en.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "English: Withdrawn and there is no mark in the index",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked_withdrawn_en.clone()),
                ("docs/adr/0001-a.md", withdrawn1_en.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "English: Withdrawn and the index line has the (withdrawn → …) mark",
            "",
        ),
        (
            1,
            "adr-dead-pointer",
            vec![
                ("docs/adr/README.md", marked_retracted.clone()),
                ("docs/adr/0001-a.md", retracted1.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr("0002", "採用（いまの答えは [ADR 0001](./0001-a.md)）", ""),
                ),
            ],
            "refers to a decision whose status is `取り下げ`",
            "",
        ),
        (
            1,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", "# ADR\n\n- [0001](./0001-a.md) — 決定 A\n".into()),
                ("docs/adr/0001-a.md", adopted1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "an ADR that is not in the index",
            "",
        ),
        (
            0,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", adopted1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "an ADR listed in the index",
            "",
        ),
        (
            1,
            "adr-no-index",
            vec![("docs/adr/0001-a.md", adopted1.clone())],
            "there are ADRs but no index",
            "",
        ),
        (
            0,
            "adr-no-index",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", adopted1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "there are ADRs and also an index",
            "",
        ),
        (
            0,
            "adr-no-index",
            vec![("docs/adr/README.md", "# ADR\n\nテンプレートの時点では 0 本。\n".into())],
            "0 ADRs and an index (initial state of the template)",
            "",
        ),
        (
            0,
            "adr-no-index",
            vec![("docs/other.md", "# 節\n\n本文。\n".into())],
            "0 ADRs and no index",
            "",
        ),
        (
            1,
            "adr-no-index",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", adopted1.clone()),
            ],
            "adr_index points to a nonexistent path",
            "adr_index = \"docs/adr/INDEX.md\"\n",
        ),
        (
            1,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", "# ADR\n\n- [0002](./0002-b.md) — 決定 B\n".into()),
                ("docs/adr/0001-a.md", replaced1.clone()),
                ("docs/adr/0002-b.md", adopted2.clone()),
            ],
            "fails when not in the index, even if withdrawn",
            "",
        ),
        (
            0,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain.clone()),
                (
                    "docs/adr/0001-a.md",
                    adr(
                        "0001",
                        "採用",
                        "- 参照元: `cli/x.ts`（詳しくは [docs/x.md](../x.md)）\n",
                    ),
                ),
                ("docs/x.md", x_plain.into()),
            ],
            "links inside supplementary parentheses are not taken",
            "",
        ),
        (
            1,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                (
                    "docs/adr/0001-a.md",
                    "# ADR 0001: Decision\n\n- Date: 2026-01-01\n\n# Decision\n\nBody.\n".into(),
                ),
            ],
            "English: no status field",
            "",
        ),
        (
            0,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", adopted1_en.clone()),
            ],
            "English: has a Status field",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "English: superseded but not marked in the index",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", adr_en("0001", "deprecated", "")),
            ],
            "English: deprecated (lowercase) but not marked in the index",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", adr_en("0001", "Rejected", "")),
            ],
            "English: rejected but not marked in the index",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                (
                    "docs/adr/0001-a.md",
                    adr_en("0001", "Accepted. Replaced the cron job with a hook.", ""),
                ),
            ],
            "English: replaced is not a withdrawal word",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked_en.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "English: superseded and the index has a mark with ASCII parentheses",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked_en_link.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "English: the parentheses of the mark contain a link",
            "",
        ),
        (
            1,
            "adr-wrongly-marked",
            vec![
                ("docs/adr/README.md", marked_en.clone()),
                ("docs/adr/0001-a.md", adopted1_en.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "English: in force but marked in the index",
            "",
        ),
        (
            0,
            "adr-wrongly-marked",
            vec![
                (
                    "docs/adr/README.md",
                    "# ADR\n\n- [0001](./0001-a.md) — Decision A (rejected options are listed)\n".into(),
                ),
                ("docs/adr/0001-a.md", adopted1_en.clone()),
            ],
            "English: a withdrawal word in parentheses in the title is not a mark without an arrow",
            "",
        ),
        (
            1,
            "adr-dead-pointer",
            vec![
                ("docs/adr/README.md", marked_en.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr_en("0002", "Accepted (the current answer is [ADR 0001](./0001-a.md))", ""),
                ),
            ],
            "English: the status refers to a decision that is no longer in force",
            "",
        ),
        (
            0,
            "adr-dead-pointer",
            vec![
                ("docs/adr/README.md", marked_en.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr_en(
                        "0002",
                        "Accepted. Supersedes [ADR 0001](./0001-a.md), which is deprecated.",
                        "",
                    ),
                ),
            ],
            "English: the replacing side names the other one",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked_en.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr_en(
                        "0002",
                        "Accepted. Supersedes [ADR 0001](./0001-a.md), which is deprecated.",
                        "",
                    ),
                ),
            ],
            "English: deprecated inside a supersedes sentence does not make the replacing side read as withdrawn",
            "",
        ),
        (
            1,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", adr_en("0001", "Accepted", source_line_en)),
                ("docs/x.md", "# X\n\nBody.\n".into()),
            ],
            "English: the `Referenced by` document has no backlink",
            "",
        ),
        (
            0,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", adr_en("0001", "Accepted", source_line_en)),
                ("docs/x.md", "# X\n\nSee [ADR 0001](./adr/0001-a.md).\n".into()),
            ],
            "English: the `Referenced by` document has a backlink",
            "",
        ),
        (
            0,
            "adr-no-backlink",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", adr_en("0001", "Withdrawn", source_line_en)),
                ("docs/x.md", "# X\n\nBody.\n".into()),
            ],
            "English: referrers of a withdrawn decision are not checked",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr("0002", "採用。[ADR 0001](./0001-a.md) を置き換える", ""),
                ),
            ],
            "mixed: an English withdrawal without the Japanese mark in the index",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked.clone()),
                ("docs/adr/0001-a.md", superseded1_en.clone()),
                (
                    "docs/adr/0002-b.md",
                    adr("0002", "採用。[ADR 0001](./0001-a.md) を置き換える", ""),
                ),
            ],
            "mixed: an English withdrawal with the Japanese mark in the index",
            "",
        ),
        (
            1,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", plain_en.clone()),
                ("docs/adr/0001-a.md", replaced1.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "mixed: a Japanese withdrawal without the English mark in the index",
            "",
        ),
        (
            0,
            "adr-unmarked",
            vec![
                ("docs/adr/README.md", marked_en.clone()),
                ("docs/adr/0001-a.md", replaced1.clone()),
                ("docs/adr/0002-b.md", adopted2_en.clone()),
            ],
            "mixed: a Japanese withdrawal with the English mark in the index",
            "",
        ),
        // ADRs left out by `[docs.exempt]` and `[docs.exempt_dirs]` (the MADR form: the status is in front matter and the
        // list is a table, so neither is read).
        (
            1,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", madr_index.to_string()),
                ("docs/adr/0003-m.md", madr.to_string()),
            ],
            "an ADR in the MADR form fails without a status unless exempted",
            "",
        ),
        (
            1,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", madr_index.to_string()),
                ("docs/adr/0003-m.md", madr.to_string()),
            ],
            "an ADR in the MADR form fails when not in the index unless exempted",
            "",
        ),
        (
            0,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", madr_index.to_string()),
                ("docs/adr/0003-m.md", madr.to_string()),
            ],
            "exempting the ADR directory with [docs.exempt_dirs] also removes the status check",
            "\n[docs.exempt_dirs]\n\"docs/adr/\" = \"MADR の形\"\n",
        ),
        (
            0,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", madr_index.to_string()),
                ("docs/adr/0003-m.md", madr.to_string()),
            ],
            "exempting the ADR directory with [docs.exempt_dirs] also removes the matching against the index",
            "\n[docs.exempt_dirs]\n\"docs/adr/\" = \"MADR の形\"\n",
        ),
        (
            1,
            "adr-no-status",
            vec![
                ("docs/adr/README.md", madr_index.to_string()),
                ("docs/adr/0003-m.md", madr.to_string()),
                ("docs/adr/0004-n.md", madr.to_string()),
            ],
            "exempting only one ADR with [docs.exempt] still checks the other ADRs",
            "\n[docs.exempt]\n\"docs/adr/0003-m.md\" = \"MADR の形\"\n",
        ),
        (
            0,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", madr_index.to_string()),
                ("docs/adr/0003-m.md", madr.to_string()),
            ],
            "when only one ADR is exempted with [docs.exempt], that ADR does not fail even when not in the index",
            "\n[docs.exempt]\n\"docs/adr/0003-m.md\" = \"MADR の形\"\n",
        ),
        (
            0,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", "# ADR\n\n表は読まない。\n".to_string()),
                ("docs/adr/0001-a.md", adopted1.clone()),
            ],
            "exempting the index file with [docs.exempt] removes the matching against the index",
            "\n[docs.exempt]\n\"docs/adr/README.md\" = \"表の形の一覧\"\n",
        ),
        (
            1,
            "adr-unlisted",
            vec![
                ("docs/adr/README.md", "# ADR\n\n表は読まない。\n".to_string()),
                ("docs/adr/0001-a.md", adopted1.clone()),
            ],
            "without exempting the index file, an ADR not in the index fails",
            "",
        ),
    ];
    let mut failures = failing_rows(&cases, |(expected, reason, files, label, extra)| {
        let files: Vec<(&str, &str)> = files.iter().map(|(rel, body)| (*rel, body.as_str())).collect();
        let rows = docs_tree(&files, extra).rows();
        let got = with_reason(&rows, reason);
        let wrong = (got.len() != *expected)
            .then(|| format!("expected={expected} actual={}  adr: {label}  {got:?}", got.len()));
        wrong.into_iter().collect()
    });
    // Check even which ADR a finding points at (swapping the side not in the list with the side in the list would still
    // leave the count at 1).
    let adopted = [adr("0001", "採用", ""), adr("0002", "採用", "")];
    let rows = docs_tree(
        &[
            ("docs/adr/README.md", "# ADR\n\n- [0001](./0001-a.md) — 決定 A\n"),
            ("docs/adr/0001-a.md", &adopted[0]),
            ("docs/adr/0002-b.md", &adopted[1]),
        ],
        "",
    )
    .rows();
    let numbers: Vec<&str> = with_reason(&rows, "adr-unlisted")
        .iter()
        .map(|row| field(row, "raw"))
        .collect();
    if numbers != ["0002"] {
        failures.push(format!(
            "the numbers of ADRs not in the index differ expected=['0002'] actual={numbers:?}"
        ));
    }
    report(failures);
}

/// (expected count, files, additional TOML, files written without tracking, files added with `git add -N`, description)
type NumberCase<'a> = (
    usize,
    Vec<(&'a str, String)>,
    &'a str,
    Vec<&'a str>,
    Vec<&'a str>,
    &'a str,
);

#[test]
fn adr_number_cases() {
    let readme = (
        "docs/adr/README.md",
        "# ADR

表は読まない。
"
        .to_string(),
    );
    let body = |number: &str| adr(number, "採用", "");
    let cases: Vec<NumberCase> = vec![
        (
            1,
            vec![
                readme.clone(),
                ("docs/adr/0279-first.md", body("0279")),
                ("docs/adr/0279-second.md", body("0279")),
            ],
            "",
            vec![],
            vec![],
            "the same number appears twice",
        ),
        (
            0,
            vec![
                readme.clone(),
                ("docs/adr/0278-first.md", body("0278")),
                ("docs/adr/0279-second.md", body("0279")),
            ],
            "",
            vec![],
            vec![],
            "all numbers differ",
        ),
        (
            1,
            vec![
                readme.clone(),
                ("docs/adr/0001-a.md", body("0001")),
                ("docs/adr/0001-日本語の題.md", body("0001")),
            ],
            "",
            vec![],
            vec![],
            "numbers collide even when the form of the name after the number differs",
        ),
        (
            0,
            vec![
                readme.clone(),
                ("docs/adr/notes.md", "# メモ\n".to_string()),
                ("docs/adr/draft.md", "# 下書き\n".to_string()),
            ],
            "",
            vec![],
            vec![],
            "files not in the numbered form are not covered",
        ),
        (
            0,
            vec![
                readme.clone(),
                ("docs/adr/0001-a.md", body("0001")),
                ("docs/adr/0001-b.md", body("0001")),
            ],
            "\n[docs.exempt]\n\"docs/adr/0001-b.md\" = \"外す\"\n",
            vec![],
            vec![],
            "not counted when one is exempted with [docs.exempt]",
        ),
        (
            1,
            vec![readme.clone(), ("docs/adr/0001-a.md", body("0001"))],
            "",
            vec![],
            vec!["docs/adr/0001-b.md"],
            "a file added with git add -N is counted",
        ),
        (
            0,
            vec![readme.clone(), ("docs/adr/0001-a.md", body("0001"))],
            "",
            vec!["docs/adr/0001-b.md"],
            vec![],
            "untracked files are not counted",
        ),
        (
            1,
            vec![
                ("docs/records/README.md", "# ADR\n\n表は読まない。\n".to_string()),
                ("docs/records/0003-a.md", body("0003")),
                ("docs/records/0003-b.md", body("0003")),
            ],
            "adr_dir = \"docs/records\"\n",
            vec![],
            vec![],
            "looks inside the configured directory",
        ),
        (
            0,
            vec![
                readme.clone(),
                ("docs/adr/0001-a.md", body("0001")),
                ("docs/other/0001-b.md", body("0001")),
            ],
            "",
            vec![],
            vec![],
            "the same number outside the directory is not counted",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, files, extra, untracked, intent_to_add, label) in &cases {
        let files: Vec<(&str, &str)> = files.iter().map(|(rel, body)| (*rel, body.as_str())).collect();
        let tree = docs_tree(&files, extra);
        let late = body("0001");
        for rel in untracked {
            write(&tree.root, rel, &late);
        }
        for rel in intent_to_add {
            write(&tree.root, rel, &late);
            git(&tree.root, &["add", "-N", "--", rel]);
        }
        let rows = tree.rows();
        let got = with_reason(&rows, "adr-duplicate-number");
        if got.len() != *expected {
            failures.push(format!(
                "expected={expected} actual={}  adr number: {label}  {got:?}",
                got.len()
            ));
        }
    }
    // The finding names every path, the number, and how to fix it, and the run fails (exit code 1).
    let one = body("0279");
    let tree = docs_tree(
        &[
            ("docs/adr/README.md", "# ADR\n\n表は読まない。\n"),
            ("docs/adr/0279-first.md", &one),
            ("docs/adr/0279-second.md", &one),
            ("docs/adr/0280-third.md", &body("0280")),
        ],
        "",
    );
    let rows = tree.rows();
    let got = with_reason(&rows, "adr-duplicate-number");
    if got.len() == 1 {
        let detail = field(got[0], "detail");
        for needle in [
            "docs/adr/0279-first.md",
            "docs/adr/0279-second.md",
            "harness adr-next",
            "0279",
        ] {
            if !detail.contains(needle) {
                failures.push(format!("{needle} is missing from the finding text: {detail}"));
            }
        }
        if detail.contains("0280") {
            failures.push(format!(
                "a number that is not duplicated appears in the finding text: {detail}"
            ));
        }
        if field(got[0], "raw") != "0279" {
            failures.push(format!("raw is not the number: {}", field(got[0], "raw")));
        }
    } else {
        failures.push(format!("there is not exactly 1 finding: {got:?}"));
    }
    if tree.run("docs", &[]).status.code() != Some(1) {
        failures.push("the exit code is not 1 although numbers collide".to_string());
    }
    // Naming a document narrows the run to that document, and the check of the repository as a whole is not run.
    let narrowed = tree.run("docs", &["--json", "docs/adr/0279-first.md"]);
    if text(&narrowed.stdout).contains("adr-duplicate-number") {
        failures.push("the duplicate number check ran although a document was named".to_string());
    }
    report(failures);
}

// --- Script names in procedure documents (inside the language guard) -----------------------------

#[test]
fn script_cases() {
    let cases: &[(usize, Files, &str, &str)] = &[
        (
            1,
            &[
                ("a.md", "# 節\n\n`bun run missing` を回す。\n"),
                ("package.json", "{\"scripts\": {\"lint\": \"x\"}}\n"),
            ],
            "",
            "nonexistent script name",
        ),
        (
            0,
            &[
                ("a.md", "# 節\n\n`bun run lint` を回す。\n"),
                ("package.json", "{\"scripts\": {\"lint\": \"x\"}}\n"),
            ],
            "",
            "existing script name",
        ),
        (
            0,
            &[("a.md", "# 節\n\n`bun run missing` を回す。\n")],
            "",
            "no package.json (outside the language guard)",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\n`npm run gone` を回す。\n"),
                ("package.json", "{\"scripts\": {}}\n"),
            ],
            "",
            "npm run is checked too",
        ),
        (
            0,
            &[
                ("a.md", "# 節\n\n`bun run gone` は消えたコマンド。\n"),
                ("package.json", "{\"scripts\": {}}\n"),
            ],
            "\n[docs.script_placeholders.\"a.md\"]\n\"gone\" = \"消えたことを書いている行\"\n",
            "put on the allowlist with a reason",
        ),
        (
            1,
            &[
                ("a.md", "# 節\n\n`bun run gone` は消えたコマンド。\n"),
                ("package.json", "{\"scripts\": {}}\n"),
            ],
            "\n[docs.script_placeholders.\"a.md\"]\n\"gone\" = \"\"\n",
            "not allowed when the reason is empty",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, files, extra, label) in cases {
        let rows = docs_tree(files, extra).rows();
        let got = with_reason(&rows, "missing-script");
        if got.len() != *expected {
            failures.push(format!(
                "expected={expected} actual={}  script: {label}  {got:?}",
                got.len()
            ));
        }
    }
    report(failures);
}

// --- References to seeds that the harness repository does not have -------------------------------

const SEED_DOC: &str = "# 節\n\n決定の一覧は [ADR / 一覧](docs/adr/README.md#一覧) にある。\n";
const SEED_LEDGER: &str = "[[unit]]\nname = \"adr\"\ndescription = \"ADR\"\npaths = [\"docs/adr/\"]\n";
const SEED_LEDGER_REL: &str = "src/agents_harness/harness-template.toml";

fn seed_tree(files: &[(&str, &str)], harness: bool, ledger: &str) -> Tree {
    let mut all = files.to_vec();
    if harness {
        all.push((common::HARNESS_MARKER, HARNESS_CARGO));
    }
    let tree = docs_tree(&all, "");
    if !ledger.is_empty() {
        write(&tree.root, SEED_LEDGER_REL, ledger);
    }
    tree
}

#[test]
fn seed_cases() {
    let cases = [
        (
            0,
            true,
            SEED_LEDGER,
            "in the harness repository, a path listed in the seed and absent from the clone does not fail",
        ),
        (
            1,
            true,
            "[[unit]]\nname = \"other\"\ndescription = \"other\"\npaths = [\"docs/other/\"]\n",
            "fails when not listed in the seed",
        ),
        (1, true, "", "fails when there is no ledger"),
        (1, true, "[[unit]\n", "fails when the ledger cannot be read"),
        (
            1,
            true,
            "seed = [\"docs/adr/\"]\n",
            "the former manifest form (a seed list) is not read as a ledger, so it fails",
        ),
        (
            1,
            false,
            SEED_LEDGER,
            "a clone that is not the harness repository does not read the ledger at the package location, so it fails",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, harness, ledger, label) in cases {
        let rows = seed_tree(&[("a.md", SEED_DOC)], harness, ledger).rows();
        let got = with_reason(&rows, "missing-file");
        if got.len() != expected {
            failures.push(format!(
                "expected={expected} actual={}  seed: {label}  {got:?}",
                got.len()
            ));
        }
    }
    // Exclude only paths that are not in the clone. Those in the same clone are checked as before.
    let body = format!("{SEED_DOC}\n`docs/adr/typo.md` も見る。\n");
    let rows = seed_tree(
        &[("a.md", &body), ("docs/adr/README.md", "# 一覧\n")],
        true,
        SEED_LEDGER,
    )
    .rows();
    if !rows.iter().any(|row| field(row, "raw") == "docs/adr/typo.md") {
        failures.push("misses a wrong path inside although the directory remains".to_string());
    }
    // The location (docs/adr/) is in this clone, and only the template's ADR files are missing (the form where the
    // harness repository has its own docs/adr/). Files listed in the ledger's [history.ja] are excluded, and
    // files not listed are checked as before.
    let history = format!(
        "{SEED_LEDGER}\n[history.ja]\n\"docs/adr/0001-x.md\" = [\"{}\"]\n",
        "a".repeat(40)
    );
    let body = "# 節\n\n`docs/adr/0001-x.md` と `docs/adr/0002-y.md` を見る。\n";
    let rows = seed_tree(&[("a.md", body), ("docs/adr/README.md", "# 一覧\n")], true, &history).rows();
    let raws: Vec<&str> = rows.iter().map(|row| field(row, "raw")).collect();
    if raws.contains(&"docs/adr/0001-x.md") {
        failures.push(format!(
            "flagged a seed file listed in [history.ja] of the ledger: {raws:?}"
        ));
    }
    if !raws.contains(&"docs/adr/0002-y.md") {
        failures.push(format!("misses an error in a file not listed in the ledger: {raws:?}"));
    }
    report(failures);
}

// --- References to the location used in the copy form (v0.1.x) --------------

const RETIRED_REFS: &[&str] = &[
    ".agents/hooks/guard-bash.py",
    ".agents/harness/harness-manifest.toml",
    ".agents/harness/HARNESS_VERSION",
    "guard-cases.py",
    "guard/common.py",
    "update.py",
];
const RETIRED_LINK: &str = "./.agents/hooks/README.md#系統";
const RETIRED_CODE: (&str, &str) = ("lib/x.py", "# 当時の説明は hooks/README.md にあった。\nx = 1\n");
const RESIDUE_IGNORE: (&str, &str) = (".gitignore", "__pycache__/\n");
const RESIDUE: (&str, &str) = (".agents/hooks/__pycache__/guard-bash.cpython-312.pyc", "");

fn retired_doc() -> String {
    let mut refs = String::new();
    for rel in RETIRED_REFS {
        let _ = writeln!(refs, "当時は `{rel}` が在った。");
    }
    format!("# 節\n\n{refs}説明は [hooks / 系統](./.agents/hooks/README.md#系統) にあった。\n")
}

/// (expected count, body to add, whether to place the version's pinned files, additional files to place, files to
/// place without tracking, description)
type RetiredCase<'a> = (
    usize,
    &'a str,
    bool,
    Vec<(&'a str, &'a str)>,
    Vec<(&'a str, &'a str)>,
    &'a str,
);

#[test]
fn retired_cases() {
    let mut watched: Vec<&str> = RETIRED_REFS.to_vec();
    watched.extend([RETIRED_LINK, "hooks/README.md", "scripts/typo.py", "no-such-hook.py"]);
    let other = (".agents/hooks/other.py", "x = 1\n");
    let mine = (".agents/hooks/mine.py", "x = 1\n");
    let harness = (common::HARNESS_MARKER, HARNESS_CARGO);
    // (expected count, body to add, whether to place the version's pinned files, additional files to place, files to
    // place without tracking, description)
    let cases: Vec<RetiredCase> = vec![
        (
            0,
            "",
            true,
            vec![RETIRED_CODE],
            vec![],
            "in a derived repository, full paths, bare file names and links of the old-form directory do not fail",
        ),
        (
            1,
            "`scripts/typo.py` も見る。\n",
            true,
            vec![RETIRED_CODE],
            vec![],
            "a nonexistent path outside the old-form directory fails",
        ),
        (
            1,
            "`no-such-hook.py` も見る。\n",
            true,
            vec![RETIRED_CODE],
            vec![],
            "a file name that was not in that directory in v0.1.0 fails",
        ),
        (
            5,
            "",
            true,
            vec![RETIRED_CODE, other],
            vec![],
            "when the directory remains in the clone, the 5 references into it fail as before",
        ),
        (
            0,
            "",
            true,
            vec![RETIRED_CODE, RESIDUE_IGNORE],
            vec![RESIDUE],
            "does not fail when the directory holds only ignored leftovers",
        ),
        (
            5,
            "",
            true,
            vec![RETIRED_CODE, RESIDUE_IGNORE],
            vec![RESIDUE, mine],
            "fails as before when the same directory has a not-yet-tracked file that is not ignored",
        ),
        (
            7,
            "",
            false,
            vec![RETIRED_CODE],
            vec![],
            "in a clone without the version pin file, all of them fail as before",
        ),
        (
            7,
            "",
            true,
            vec![RETIRED_CODE, harness],
            vec![],
            "in the harness repository, all of them fail as before",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, extra, pinned, files, untracked, label) in &cases {
        let body = format!("{}{extra}", retired_doc());
        let mut all: Vec<(&str, &str)> = vec![("a.md", &body)];
        all.extend(files.iter().copied());
        let tree = docs_tree(&all, "allow_suffix_match = true\n");
        for (rel, body) in untracked {
            write(&tree.root, rel, body);
        }
        if *pinned {
            write(&tree.root, ".agents/harness/harness-pin.toml", "delivered = []\n");
        }
        let rows = tree.rows();
        let got: Vec<(&str, &str)> = rows
            .iter()
            .filter(|row| watched.contains(&field(row, "raw")))
            .map(|row| (field(row, "raw"), field(row, "reason")))
            .collect();
        if got.len() != *expected {
            failures.push(format!(
                "expected={expected} actual={}  old-form directory: {label}  {got:?}",
                got.len()
            ));
        }
    }
    // Show in the summary line that it is in effect.
    let body = retired_doc();
    let tree = docs_tree(&[("a.md", &body), RETIRED_CODE], "allow_suffix_match = true\n");
    write(&tree.root, ".agents/harness/harness-pin.toml", "delivered = []\n");
    let places = json_of(&tree.run("__delivery", &["tables"]))["retired_places"]
        .as_array()
        .map_or(0, Vec::len);
    let line = tree.summary();
    if !line.contains(&format!("以前の構成のディレクトリ {places} 件")) || !line.contains("チェックしなかった参照 7 件")
    {
        failures.push(format!(
            "the summary line lacks the old-form directories and the excluded count: {line}"
        ));
    }
    report(failures);
}

// --- Seeds of the units this clone does not take ---------------------------

/// (reasons expected, files to place, the record's body (None for no record), whether to place the version's pinned
/// files, description)
type WithheldCase<'a> = (Vec<&'a str>, Vec<(&'a str, &'a str)>, Option<&'a str>, bool, &'a str);

/// Whether, in a clone that does not take a unit (declined in the record, or the condition for applying is not met), the
/// references to the seeds of that unit that are absent are left out of the existence check, and whether everything else
/// is checked as before (a file the clone placed itself, a file that is not a seed, a unit that is taken, a clone without
/// the pinned file).
#[test]
fn withheld_seed_cases() {
    let adr_link = ("a.md", "# 節\n\n説明は [adr](./docs/adr/README.md#なぜ) にある。\n");
    let own_adr = |heading: &'static str| -> (&'static str, &'static str) {
        (
            "docs/adr/README.md",
            if heading == "ok" { "# なぜ\n" } else { "# 別\n" },
        )
    };
    let declined_adr = Some("declined = [\"adr\"]\n");
    let seed_link = (
        "a.md",
        "# 節\n\n[0002](./docs/adr/0002-permissions-live-in-the-project.md#決定)\n",
    );
    let own_link = ("a.md", "# 節\n\n[0009](./docs/adr/0009-own.md#決定)\n");
    let directories = ("a.md", "# 節\n\n地図は `docs/directories.md` にある。\n");
    let harness_dir = ("a.md", "# 節\n\n説明は [docs/harness/](./docs/harness/) にある。\n");
    let readme = ("a.md", "# 節\n\n入口は `README.md` にある。\n");
    let cases: Vec<WithheldCase> = vec![
        (
            vec![],
            vec![adr_link],
            declined_adr,
            true,
            "a link to a seed of the declined adr does not fail",
        ),
        (
            vec!["missing-file"],
            vec![adr_link],
            None,
            true,
            "without declining, the same link fails as before",
        ),
        (
            vec!["missing-file"],
            vec![adr_link],
            Some("applied = [\"adr\"]\n"),
            true,
            "a file that a taken unit placed and the clone deleted fails as before",
        ),
        (
            vec!["missing-file"],
            vec![adr_link],
            declined_adr,
            false,
            "in a clone without the version pin file, the record is not read and it fails as before",
        ),
        (
            vec!["missing-anchor"],
            vec![adr_link, own_adr("bad")],
            declined_adr,
            true,
            "even when declined, a file the clone placed itself exists, so a heading mismatch fails as before",
        ),
        (
            vec![],
            vec![adr_link, own_adr("ok")],
            declined_adr,
            true,
            "even when declined, reaching the heading of a file the clone placed itself does not fail",
        ),
        (
            vec![],
            vec![seed_link, own_adr("ok")],
            declined_adr,
            true,
            "even with its own docs/adr/, a link to a missing file of a declined seed does not fail",
        ),
        (
            vec!["missing-file"],
            vec![own_link, own_adr("ok")],
            declined_adr,
            true,
            "a link to a file that is not a seed fails as before, even inside the directory of a declined unit",
        ),
        (
            vec![],
            vec![directories],
            Some("declined = [\"directories\"]\n"),
            true,
            "a path to a seed of the declined directories does not fail",
        ),
        (
            vec!["missing-path"],
            vec![directories],
            None,
            true,
            "without declining, the same path fails as before",
        ),
        (
            vec![],
            vec![harness_dir],
            Some("declined = [\"harness-docs\"]\n"),
            true,
            "a link to a seed directory of the declined harness-docs does not fail",
        ),
        (
            vec!["missing-file"],
            vec![harness_dir],
            None,
            true,
            "without declining, the link to the same directory fails as before",
        ),
        (
            vec![],
            vec![readme, ("README.rst", "x\n")],
            None,
            true,
            "in a clone with README.rst at the root where the readme unit is not touched, a path to README.md does not fail",
        ),
        (
            vec!["missing-path"],
            vec![readme],
            None,
            true,
            "without a README at the root, a path to README.md fails as before",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, files, record, pinned, label) in &cases {
        let tree = docs_tree(files, "");
        if let Some(record) = record {
            write(&tree.root, ".config/agent-harness-template.toml", record);
        }
        if *pinned {
            write(&tree.root, ".agents/harness/harness-pin.toml", "delivered = []\n");
        }
        let rows = tree.rows();
        let mut got: Vec<&str> = rows.iter().map(|row| field(row, "reason")).collect();
        got.sort_unstable();
        if got != *expected {
            failures.push(format!(
                "expected={expected:?} actual={got:?}  seed of a unit not taken: {label}"
            ));
        }
    }
    // Show in the summary line that it is in effect.
    let tree = docs_tree(&[adr_link], "");
    write(
        &tree.root,
        ".config/agent-harness-template.toml",
        "declined = [\"adr\"]\n",
    );
    write(&tree.root, ".agents/harness/harness-pin.toml", "delivered = []\n");
    let line = tree.summary();
    if !line.contains("チェックしなかった参照 1 件") || !line.contains("削除済みの seed ") {
        failures.push(format!(
            "the summary line lacks the deleted seed and the excluded count: {line}"
        ));
    }
    report(failures);
}

// --- Files that a setting keeps the harness from delivering ---------------------------

const WORKFLOWS_OFF: &str = "[github]\nworkflows = false\n";

/// (expected reasons, files, settings, has a pin file, label)
type SwitchedCase<'a> = (Vec<&'a str>, Vec<(&'a str, &'a str)>, &'a str, bool, &'a str);

// A file that `[github] workflows = false` keeps out of the clone is not required to exist. Only that exact path, and only
// in a derived clone: a mistyped name, another workflow, and the same reference with the setting on still fail.
#[test]
fn switched_off_file_cases() {
    let named = (
        "a.md",
        "# 節\n\nCI は `.github/workflows/harness-checks.yml` が実行する。\n",
    );
    let linked = (
        "a.md",
        "# 節\n\n[CI](./.github/workflows/harness-checks.yml) が実行する。\n",
    );
    let mistyped = (
        "a.md",
        "# 節\n\nCI は `.github/workflows/harness-check.yml` が実行する。\n",
    );
    let another = ("a.md", "# 節\n\n公開は `.github/workflows/release.yml` が実行する。\n");
    let placed = (".github/workflows/harness-checks.yml", "on: workflow_dispatch\n");
    let harness_marker = (common::HARNESS_MARKER, HARNESS_CARGO);
    let cases: Vec<SwitchedCase> = vec![
        (
            vec![],
            vec![named],
            WORKFLOWS_OFF,
            true,
            "off: the path of the workflow does not fail",
        ),
        (
            vec![],
            vec![linked],
            WORKFLOWS_OFF,
            true,
            "off: the link to the workflow does not fail",
        ),
        (
            vec!["missing-path"],
            vec![named],
            "",
            true,
            "unwritten setting: it fails as before",
        ),
        (
            vec!["missing-path"],
            vec![named],
            "[github]\nworkflows = true\n",
            true,
            "on: it fails as before",
        ),
        (
            vec!["missing-path"],
            vec![mistyped],
            WORKFLOWS_OFF,
            true,
            "off: a mistyped name fails",
        ),
        (
            vec!["missing-path"],
            vec![mistyped],
            "",
            true,
            "on: a mistyped name fails",
        ),
        (
            vec!["missing-path"],
            vec![another],
            WORKFLOWS_OFF,
            true,
            "off: another workflow fails",
        ),
        (
            vec!["missing-path"],
            vec![named],
            WORKFLOWS_OFF,
            false,
            "off without a pin file: it fails",
        ),
        (
            vec!["missing-path"],
            vec![named, harness_marker],
            WORKFLOWS_OFF,
            true,
            "off in the harness repository: it fails",
        ),
        (
            vec![],
            vec![named, placed],
            WORKFLOWS_OFF,
            true,
            "off with a file of its own at the path",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, files, settings, pinned, label) in &cases {
        let tree = docs_tree(files, settings);
        if *pinned {
            write(&tree.root, ".agents/harness/harness-pin.toml", "delivered = []\n");
        }
        let rows = tree.rows();
        let got: Vec<&str> = rows.iter().map(|row| field(row, "reason")).collect();
        if got != *expected {
            failures.push(format!("expected={expected:?} actual={got:?}  switched off: {label}"));
        }
    }
    // The summary line counts the file and the reference, and says nothing about it when the file is there.
    for (files, shown, label) in [(vec![named], true, "absent"), (vec![named, placed], false, "present")] {
        let tree = docs_tree(&files, WORKFLOWS_OFF);
        write(&tree.root, ".agents/harness/harness-pin.toml", "delivered = []\n");
        let line = tree.summary();
        if line.contains("設定で配布しないファイル 1 件") != shown {
            failures.push(format!("summary line with the file {label}: {line}"));
        }
    }
    report(failures);
}

// --- Names that are not UTF-8 ----------------------------------------------

const UNREADABLE_NOTE: &str = "・名前が UTF-8 でないファイル 1 件はチェックしない";

/// Whether, in a clone that tracks a .md with a non-UTF-8 name, the 3 document checks keep running and add a notice to
/// the summary line. The summary line of a clone with correct names does not change.
#[test]
fn unreadable_names() {
    let mut failures = Vec::new();
    for bad in [true, false] {
        let tree = docs_tree(&[("README.md", "# 見出し\n")], "");
        if bad {
            add_raw_name(&tree.root, b"bad\xff.md", "# 節\n");
        }
        for name in ["docs", "markup", "claims"] {
            let done = tree.run(name, &[]);
            let stdout = text(&done.stdout);
            let said = stdout.contains(UNREADABLE_NOTE);
            if said != bad || done.status.code() != Some(0) || !stdout.starts_with("1 docs") {
                failures.push(format!(
                    "{name} (unreadable name: {}): notice {said}, exit code {:?}: {stdout:?}{:?}",
                    if bad { "present" } else { "absent" },
                    done.status.code(),
                    text(&done.stderr)
                ));
            }
        }
    }
    // Also for the table-of-contents coverage (walking directly under docs/ on the file system), a .md whose name
    // cannot be represented in UTF-8 is excluded and counted in the same notice, and raw bytes are not output.
    let tree = docs_tree(
        &[
            ("AGENTS.md", "# 目次\n\n- [原則](./docs/rules.md#原則)\n"),
            ("docs/rules.md", "# 原則\n"),
        ],
        "",
    );
    tree.config("[docs]\nenabled = true\nrequire_index_coverage = true\nindex = \"AGENTS.md\"\nroots = [\"docs\"]\n");
    add_raw_name(&tree.root, b"docs/bad\xfc.md", "# 取りこぼした節\n");
    let done = tree.run("docs", &[]);
    match String::from_utf8(done.stdout.clone()) {
        Ok(stdout)
            if done.status.code() == Some(0)
                && !stdout.contains("not-in-index")
                && stdout.contains(UNREADABLE_NOTE) => {}
        _ => failures.push(format!(
            "the table of contents coverage does not leave out and count a .md whose name cannot be written in UTF-8, or prints raw bytes: {:?} {:?}",
            done.status.code(),
            text(&done.stdout)
        )),
    }
    report(failures);
}
