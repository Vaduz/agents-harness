//! Decision table for the reason of the tables of `[docs]`: for each table, one entry with a reason applies and one
//! with an empty reason does not and is named in the output, by the command that applies the table (→
//! src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).

mod common;
mod doc_tree;

use doc_tree::{Tree, report};

const DOC: (&str, &str) = (
    "docs/a.md",
    "# a\n\n**太字** `docs/nothing.md` `SOME_GONE_NAME` `npm run nosuch` 版上げ\n",
);
const INDEX: (&str, &str) = ("AGENTS.md", "# 目次\n\n- [a](docs/a.md#a)\n");
const PACKAGE: (&str, &str) = ("package.json", "{\"scripts\": {}}\n");
const SOURCE: (&str, &str) = ("src/b.ts", "// See docs/elsewhere.md for the form.\n");

/// (table header, the entry without its reason, command, what the finding the entry leaves out names)
const TABLES: &[(&str, &str, &str, &str)] = &[
    ("exempt", "\"docs/a.md\"", "docs", "docs/nothing.md"),
    ("exempt", "\"docs/a.md\"", "claims", "SOME_GONE_NAME"),
    ("exempt", "\"docs/a.md\"", "terms", "docs/a.md:3"),
    ("exempt_dirs", "\"docs/\"", "docs", "docs/nothing.md"),
    ("exempt_dirs", "\"docs/\"", "claims", "SOME_GONE_NAME"),
    ("path_placeholders", "\"docs/nothing.md\"", "docs", "docs/nothing.md"),
    ("path_placeholders", "\"docs/elsewhere.md\"", "docs", "src/b.ts:1"),
    (
        "script_placeholders.\"docs/a.md\"",
        "\"nosuch\"",
        "docs",
        "[missing-script]",
    ),
    ("identifier_placeholders", "\"SOME_GONE_NAME\"", "claims", "docs/a.md:3"),
    ("claims_exempt", "\"docs/a.md\"", "claims", "docs/a.md:3"),
    ("claims_exempt_dirs", "\"docs/\"", "claims", "docs/a.md:3"),
    ("markup_exempt", "\"docs/a.md\"", "markup", "[bold]"),
    ("markup_exempt_dirs", "\"docs/\"", "markup", "[bold]"),
    ("terms_exempt", "\"版上げ\"", "terms", "docs/a.md:3"),
    ("terms_exempt_dirs", "\"docs/\"", "terms", "docs/a.md:3"),
];

#[test]
fn a_reason_applies_and_an_empty_one_is_named() {
    let mut failures = Vec::new();
    for (table, entry, command, finding) in TABLES {
        for (why, applies) in [("理由", true), ("", false), ("  ", false)] {
            let settings = format!("[docs]\nenabled = true\n\n[docs.{table}]\n{entry} = \"{why}\"\n");
            let tree = Tree::new(&[INDEX, DOC, PACKAGE, SOURCE], &settings);
            let stdout = tree.stdout(command, &[]);
            let found = stdout
                .lines()
                .any(|line| line.starts_with("  ") && line.contains(finding));
            let named = stdout.contains(&format!("[docs.{table}] の「{}」は理由が空", entry.trim_matches('"')));
            if found == applies || named == applies {
                failures.push(format!(
                    "{table} {command} {why:?}: found {found}, named {named}\n{stdout}"
                ));
            }
        }
    }
    report(failures);
}
