//! Decision table for the inter-document link ledger (`harness link-inventory`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::common::{Scratch, run_isolated, text, write};
use crate::doc_tree::{Files, report};

type Row = BTreeMap<String, String>;

/// Runs the tool and returns (ledger rows, standard error output).
fn ledger(root: &Path) -> (Vec<Row>, String) {
    let out_path = root.join("ledger.tsv");
    let out = out_path.display().to_string();
    let base = root.display().to_string();
    let done = run_isolated(root, &["link-inventory", &out, &base], &[]);
    let stderr = text(&done.stderr);
    if !done.status.success() || !out_path.is_file() {
        return (Vec::new(), stderr);
    }
    let body = fs::read_to_string(&out_path).expect("ledger");
    let lines: Vec<&str> = body.trim().split('\n').collect();
    let names: Vec<&str> = lines[0].split('\t').collect();
    let rows = lines[1..]
        .iter()
        .map(|line| {
            names
                .iter()
                .zip(line.split('\t'))
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect()
        })
        .collect();
    (rows, stderr)
}

fn col<'a>(rows: &'a [Row], name: &str) -> Vec<&'a str> {
    rows.iter()
        .map(|row| row.get(name).map_or("", String::as_str))
        .collect()
}

#[test]
fn inventory_cases() {
    type Check = fn(&[Row], &str) -> bool;
    let cases: &[(&str, Files, Check)] = &[
        (
            "depth is assigned breadth-first from the root",
            &[
                ("AGENTS.md", "# 目次\n\n[a](./a.md#節)\n"),
                ("a.md", "# 節\n\n[b](./b.md#節)\n"),
                ("b.md", "# 節\n"),
            ],
            |rows, _| col(rows, "src") == ["AGENTS.md", "a.md"] && col(rows, "depth") == ["0", "1"],
        ),
        (
            "a non-`.md` file stays in a row but is not followed",
            &[
                ("AGENTS.md", "# 目次\n\n[s](./s.py)\n[a](./a.md#節)\n"),
                ("s.py", "x = 1\n"),
                ("a.md", "# 節\n"),
            ],
            |rows, _| {
                let mut targets = col(rows, "target");
                targets.sort_unstable();
                targets == ["a.md", "s.py"]
            },
        ),
        (
            "a link with a missing target is also kept as a row",
            &[("AGENTS.md", "# 目次\n\n[x](./missing.md#節)\n")],
            |rows, err| rows.len() == 1 && err.contains("リンク先が無い 1"),
        ),
        (
            "links inside fences and inline code are collected too (unlike the checker)",
            &[
                ("AGENTS.md", "# 目次\n\n`[a](./a.md#節)`\n\n```\n[b](./b.md#節)\n```\n"),
                ("a.md", "# 節\n"),
                ("b.md", "# 節\n"),
            ],
            |rows, _| rows.len() == 2,
        ),
        (
            "external URLs, mailto and anchors within the same document are not collected",
            &[(
                "AGENTS.md",
                "# 目次\n\n[x](https://example.invalid/y) [y](mailto:a@example.invalid) [z](#節)\n",
            )],
            |rows, _| rows.is_empty(),
        ),
        (
            "identical (target, anchor, text) entries are numbered with nth",
            &[
                ("AGENTS.md", "# 目次\n\n[a](./a.md#節)\n\n[a](./a.md#節)\n"),
                ("a.md", "# 節\n"),
            ],
            |rows, _| col(rows, "nth") == ["1", "2"],
        ),
        (
            "whitespace in the link text is collapsed to one space",
            &[("AGENTS.md", "# 目次\n\n[a   b](./a.md#節)\n"), ("a.md", "# 節\n")],
            |rows, _| col(rows, "text").first() == Some(&"a b"),
        ),
        (
            "referrers are ordered case-insensitively (so that ids do not change between versions)",
            &[
                (
                    "AGENTS.md",
                    "# 目次\n\n[r](./README.md#節)\n[a](./admin/README.md#節)\n",
                ),
                ("README.md", "# 節\n\n[x](./x.md#節)\n"),
                ("admin/README.md", "# 節\n\n[x](../x.md#節)\n"),
                ("x.md", "# 節\n"),
            ],
            |rows, _| {
                rows.iter()
                    .filter(|row| row["depth"] == "1")
                    .map(|row| row["src"].as_str())
                    .collect::<Vec<_>>()
                    == ["admin/README.md", "README.md"]
            },
        ),
        ("fails when there is no root", &[("a.md", "# 節\n")], |rows, err| {
            rows.is_empty() && err.contains("AGENTS.md")
        }),
        (
            "the presence of an anchor is split into a column",
            &[
                ("AGENTS.md", "# 目次\n\n[a](./a.md#節)\n[b](./a.md)\n"),
                ("a.md", "# 節\n"),
            ],
            |rows, _| {
                let mut anchors = col(rows, "anchor");
                anchors.sort_unstable();
                anchors == ["", "節"]
            },
        ),
    ];
    let mut failures = Vec::new();
    for (note, files, check) in cases {
        let scratch = Scratch::new("link-inventory");
        for (rel, body) in *files {
            write(&scratch.path, rel, body);
        }
        let (rows, err) = ledger(&scratch.path);
        if !check(&rows, &err) {
            failures.push(format!("{note}: rows={rows:?} err={err}"));
        }
    }
    report(failures);
}
