//! Decision table for how the document tools share config reading, and for the range in which delivered files are
//! excluded from checks (→ docs/decisions/docs-checks.md#doc-の出力は文面終了コード--json-の形を判定表で固定する).
//!
//! The cases that run doctor's T07 are on the doctor side (tests/doctor.rs). Each case where the exclusion applies is
//! paired with one where it does not (→
//! src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).

mod common;
mod doc_tree;

use std::fmt::Write as _;

use common::{json_of, write};
use doc_tree::{Tree, report};

const HARNESS_TOML: &str = "[docs]\nroots = [\"docs\", \".agents/harness/docs\"]\ncount_units = [\"本\"]\n\
\n[docs.identifier_placeholders]\n\"O_NOFOLLOW\" = \"POSIX の open フラグ\"\n\
\n[docs.path_placeholders]\n\"SKILL.md\" = \"ハーネス側の理由\"\n\
\n[docs.markup_exempt]\n\"README.md\" = \"人間向けの唯一の入口\"\n\
\n[docs.exempt]\n\"a.md\" = \"ハーネス側の除外\"\n";
const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\nversion = \"0\"\n";

/// The harness repository reads its self-check values from its own `[docs]`, and does not read the location of the separate file under .config/. The config values are fetched with the hidden subcommand
/// `__config values`.
#[test]
fn self_check() {
    let mut failures = Vec::new();
    let tree = Tree::new(&[], HARNESS_TOML);
    write(&tree.root, common::HARNESS_MARKER, HARNESS_CARGO);
    let docs = json_of(&tree.run("__config", &["values"]))["values"]["docs"].clone();
    if docs["ROOTS"] != serde_json::json!(["docs", ".agents/harness/docs"]) {
        failures.push(format!("does not read its own [docs] values: {}", docs["ROOTS"]));
    }
    if docs["PATH_PLACEHOLDERS"].get("SKILL.md").is_none() {
        failures.push(format!(
            "cannot look up its own declaration: {}",
            docs["PATH_PLACEHOLDERS"]
        ));
    }
    let tree = Tree::new(&[], "");
    write(&tree.root, common::HARNESS_MARKER, HARNESS_CARGO);
    write(&tree.root, ".config/harness-checks.toml", HARNESS_TOML);
    let docs = json_of(&tree.run("__config", &["values"]))["values"]["docs"].clone();
    if docs["ROOTS"] != serde_json::json!(["docs"]) || docs["PATH_PLACEHOLDERS"] != serde_json::json!({}) {
        failures.push(format!(
            "reads the values from the location of the separate file: {} {}",
            docs["ROOTS"], docs["PATH_PLACEHOLDERS"]
        ));
    }
    report(failures);
}

const DELIVERED_DOC: &str = ".agents/harness/docs/guide.md";
const DELIVERED: &[(&str, &str)] = &[
    (
        DELIVERED_DOC,
        "# 案内\n\n# 見出し\n\n本文は `src/agents_harness/nowhere.py` を名指し、**強調**を使い、`NoSuchIdentifierProbe` を書く。\n\
         [置き場の外](../../../src/agents_harness/docs/nowhere.md#x)\n",
    ),
    (
        ".agents/skills/probe/SKILL.md",
        "# probe\n\n# 手順\n\n`src/agents_harness/skills/probe/tool.py` を起動する。\n",
    ),
    (
        ".agents/skills/tmp-workspace/tmp-owners.py",
        "# 道具（→ src/agents_harness/docs/nowhere.md#x）\n",
    ),
    (
        ".config/mise/conf.d/harness-tools.toml",
        "# 理由は src/agents_harness/docs/nowhere.md#x\n[tools]\n",
    ),
];

/// A clone shaped like a derived repository with delivered files in place. If `delivered` is None, no pinned files are
/// placed. The config file is tracked too.
fn delivered_tree(index: &str, delivered: Option<&[&str]>) -> Tree {
    let mut files: Vec<(&str, String)> = DELIVERED.iter().map(|(rel, body)| (*rel, body.to_string())).collect();
    files.push(("AGENTS.md", index.to_string()));
    if let Some(delivered) = delivered {
        let mut rows = String::new();
        for rel in delivered {
            let _ = writeln!(rows, "  \"{rel}\",");
        }
        files.push((
            ".agents/harness/harness-pin.toml",
            format!("# sync が書く、届けたファイルの一覧\ndelivered = [\n{rows}]\n"),
        ));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(rel, body)| (*rel, body.as_str())).collect();
    Tree::with_tracked_config(&files, "[docs]\nenabled = true\n")
}

/// (description, table of contents, delivered list, expected exit per tool, words that must be in the docs output,
/// words that must not be)
type DeliveredCase<'a> = (
    &'a str,
    &'a str,
    Option<&'a [&'a str]>,
    Vec<(&'a str, i32)>,
    Vec<&'a str>,
    Vec<&'a str>,
);

/// The document checks (docs, markup, claims) do not look inside delivered files. Checked in pairs
/// with the cases where they do fail.
#[test]
fn delivered_files_are_excluded() {
    let everything: Vec<&str> = DELIVERED.iter().map(|(rel, _)| *rel).collect();
    let without_doc: Vec<&str> = everything.iter().copied().filter(|rel| *rel != DELIVERED_DOC).collect();
    let index_ok = format!("# 目次\n\n- [見出し](./{DELIVERED_DOC}#見出し)\n");
    let index_bad_path = format!("{index_ok}\n`src/agents_harness/nowhere.py`\n");
    let index_bad_anchor = format!("# 目次\n\n- [無い](./{DELIVERED_DOC}#無い見出し)\n");
    // (description, table of contents, delivered list, expected exit per tool, words that must be in the docs output,
    // words that must not be)
    let cases: Vec<DeliveredCase> = vec![
        (
            "delivered files are not checked",
            &index_ok,
            Some(&everything),
            vec![("docs", 0), ("markup", 0), ("claims", 0)],
            vec!["ハーネスが配ったファイル 4 件はチェックしない"],
            vec![],
        ),
        (
            "errors in files owned by the derived repository fail",
            &index_bad_path,
            Some(&everything),
            vec![("docs", 1)],
            vec!["AGENTS.md"],
            vec![],
        ),
        (
            "a link to a missing heading of a delivered document fails",
            &index_bad_anchor,
            Some(&everything),
            vec![("docs", 1)],
            vec!["missing-anchor"],
            vec![],
        ),
        (
            "files not on the list are checked",
            &index_ok,
            Some(&without_doc),
            vec![("docs", 1), ("markup", 1), ("claims", 1)],
            vec![DELIVERED_DOC, "ハーネスが配ったファイル 3 件はチェックしない"],
            vec![],
        ),
        (
            "nothing is excluded in a clone without the pin file",
            &index_ok,
            None,
            vec![("docs", 1), ("markup", 1), ("claims", 1)],
            vec![DELIVERED_DOC],
            vec!["ハーネスが配ったファイル"],
        ),
    ];
    let mut failures = Vec::new();
    for (label, index, delivered, codes, present, absent) in &cases {
        let tree = delivered_tree(index, *delivered);
        for (name, want) in codes {
            let done = tree.run(name, &[]);
            let said = format!("{}{}", common::text(&done.stdout), common::text(&done.stderr));
            if done.status.code() != Some(*want) {
                failures.push(format!(
                    "{label}: {name} is {:?} (expected {want})\n{said}",
                    done.status.code()
                ));
                continue;
            }
            if *name == "docs" {
                failures.extend(
                    present
                        .iter()
                        .filter(|word| !said.contains(*word))
                        .map(|word| format!("{label}: {word:?} is missing from the docs output\n{said}")),
                );
                failures.extend(
                    absent
                        .iter()
                        .filter(|word| said.contains(*word))
                        .map(|word| format!("{label}: {word:?} is present in the docs output\n{said}")),
                );
            }
        }
    }
    report(failures);
}
