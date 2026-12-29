//! Decision table for the tool that sweeps the ledger (`harness link-sweep`). Each form has a case that fails paired with one
//! that does not (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).

use std::fs;

use crate::common::{Scratch, run_isolated, text, write};
use crate::doc_tree::report;

const HEADER: &str = "id\tdepth\tsrc\tline\ttarget\tanchor\tnth\ttext";

/// Places the ledger and the clone, runs the tool, and returns the output (standard output and standard error output).
fn sweep(rows: &[(&str, usize, &str, &str, &str)], files: &[(&str, &str)]) -> String {
    let scratch = Scratch::new("link-sweep");
    for (rel, body) in files {
        write(&scratch.path, rel, body);
    }
    let body: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(index, (src, line, target, anchor, label))| {
            format!("L{:04}\t1\t{src}\t{line}\t{target}\t{anchor}\t1\t{label}", index + 1)
        })
        .collect();
    let path = scratch.path.join("ledger.tsv");
    fs::write(&path, format!("{HEADER}\n{}\n", body.join("\n"))).expect("ledger");
    let done = run_isolated(
        &scratch.path,
        &[
            "link-sweep",
            &path.display().to_string(),
            &scratch.path.display().to_string(),
        ],
        &[],
    );
    format!("{}{}", text(&done.stdout), text(&done.stderr))
}

/// The number of findings that form reported (the row format differs per form).
fn count(out: &str, form: &str) -> i64 {
    let links = regex::Regex::new(r"リンク (\d+) 本").unwrap();
    let plain = regex::Regex::new(r": (\d+) (?:件|本)").unwrap();
    out.split('\n')
        .filter(|line| line.starts_with(&format!("形 {form} ")))
        .find_map(|line| {
            links
                .captures(line)
                .or_else(|| plain.captures(line))
                .map(|found| found[1].parse().unwrap_or(-1))
        })
        .unwrap_or(-1)
}

#[test]
fn sweep_cases() {
    // (form, expected count, ledger rows, temporary clone, description)
    type Case<'a> = (
        &'a str,
        i64,
        Vec<(&'a str, usize, &'a str, &'a str, &'a str)>,
        Vec<(&'a str, &'a str)>,
        &'a str,
    );

    let adr_active = "# 決定\n\n- ステータス: 採用\n\n本文。\n";
    let adr_retracted = "# 決定\n\n- ステータス: 置き換え済み（0002 へ）\n\n本文。\n";
    let adr_replacer = "# 決定\n\n- ステータス: 採用。ADR 0001 を置き換える\n\n本文。\n";
    let adr_two_lines = "# 決定\n\n- ステータス: 採用\n  ただし 0005 により廃止\n\n本文。\n";
    let doc_with_sections = "# 題\n\n# 節の名前\n\n本文。\n\n# 追記 2026-09-21\n\n本文。\n";
    let doc_title_like_update = "# その後の扱いを決める\n\n本文。\n";
    // English words (both these and the Japanese are always accepted).
    let en_superseded = "# Decision\n\n- Status: Superseded by [ADR 0002](./0002-x.md)\n\nBody.\n";
    let en_deprecated = "# Decision\n\n- status: deprecated\n\nBody.\n";
    let en_rejected = "# Decision\n\n- Status: Rejected\n\nBody.\n";
    let en_active = "# Decision\n\n- Status: Accepted\n\nBody.\n";
    let en_replacer =
        "# Decision\n\n- Status: Accepted. Supersedes [ADR 0001](./0001-x.md), which is deprecated.\n\nBody.\n";
    let en_replaced_verb = "# Decision\n\n- Status: Accepted. Replaced the cron job with a hook.\n\nBody.\n";
    let en_two_lines = "# Decision\n\n- Status: Accepted\n  but withdrawn on 2026-05-01\n\nBody.\n";
    let en_doc_with_sections =
        "# Title\n\n# Section name\n\nBody.\n\n# Addendum 2026-09-21\n\nBody.\n\n# Update the pin\n\nBody.\n";
    let en_doc_title_like_update = "# Current state of the release flow\n\nBody.\n";
    let cases: Vec<Case> = vec![
        (
            "A",
            1,
            vec![("a.md", 3, "docs/other.md", "", "design.md の決定")],
            vec![],
            "the file named in the link text differs from the target",
        ),
        (
            "A",
            0,
            vec![("a.md", 3, "docs/design.md", "", "design.md の決定")],
            vec![],
            "the named file and the target are the same",
        ),
        (
            "B",
            1,
            vec![("a.md", 3, "docs/adr/0002-x.md", "", "ADR 0001")],
            vec![],
            "the number differs from the target",
        ),
        (
            "B",
            0,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![],
            "the number and the target are the same",
        ),
        (
            "B",
            0,
            vec![("a.md", 3, "docs/adr/0002-x.md", "", "ADR 0001 の次")],
            vec![],
            "text follows the number",
        ),
        (
            "C",
            1,
            vec![("a.md", 3, "b.md", "別の節", "b.md / 節の名前")],
            vec![],
            "the named section differs from the anchor",
        ),
        (
            "C",
            0,
            vec![("a.md", 3, "b.md", "節の名前", "b.md / 節の名前")],
            vec![],
            "the named section and the anchor are the same",
        ),
        (
            "C",
            0,
            vec![(
                "a.md",
                3,
                "b.md",
                "執筆ルールドラフトを書くときの指示",
                "b.md / 執筆ルール",
            )],
            vec![],
            "names only part of the heading",
        ),
        (
            "C",
            0,
            vec![("a.md", 3, "b.md", "6-記事", "b.md / 記事")],
            vec![],
            "names the heading without its number",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![("docs/adr/0001-x.md", adr_retracted)],
            "the target is retracted",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![("docs/adr/0001-x.md", adr_active)],
            "the target is accepted",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "docs/adr/0003-x.md", "", "ADR 0003")],
            vec![("docs/adr/0003-x.md", adr_replacer)],
            "the replacing record is active",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0004-x.md", "", "ADR 0004")],
            vec![("docs/adr/0004-x.md", adr_two_lines)],
            "the status spans 2 lines",
        ),
        (
            "E",
            1,
            vec![("doc.md", 7, "b.md", "", "b")],
            vec![("doc.md", doc_with_sections), ("b.md", "# 節\n")],
            "a link inside an addendum section",
        ),
        (
            "E",
            0,
            vec![("doc.md", 5, "b.md", "", "b")],
            vec![("doc.md", doc_with_sections), ("b.md", "# 節\n")],
            "a link inside a section that is not an addendum",
        ),
        (
            "E",
            0,
            vec![("doc.md", 3, "b.md", "", "b")],
            vec![("doc.md", doc_title_like_update), ("b.md", "# 節\n")],
            "the title contains a word that marks an addendum",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![("docs/adr/0001-x.md", en_superseded)],
            "English: the target is superseded",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![("docs/adr/0001-x.md", en_deprecated)],
            "English: the target is deprecated (label and word in lower case)",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![("docs/adr/0001-x.md", en_rejected)],
            "English: the target is rejected",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![("docs/adr/0001-x.md", en_active)],
            "English: the target is accepted",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "notes/adr/0001-x.md", "", "ADR 0001")],
            vec![
                (".config/agent-harness.toml", "[docs]\nadr_dir = \"notes/adr\"\n"),
                ("notes/adr/0001-x.md", adr_retracted),
            ],
            "reads the ADR target in the configured location (previously only under docs/adr/)",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "notes/adr/0001-x.md", "", "ADR 0001")],
            vec![("notes/adr/0001-x.md", adr_retracted)],
            "without settings, ADRs outside the location are not checked",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![
                (".config/agent-harness.toml", "[docs]\nadr_dir = \"notes/adr\"\n"),
                ("docs/adr/0001-x.md", adr_retracted),
            ],
            "ADRs outside the configured location are not checked",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            vec![(
                "docs/adr/0001-x.md",
                "# 決定\n\n- ステータス: 取り下げ（0002 へ）\n\n本文。\n",
            )],
            "the target is `取り下げ`",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0001-Some.md", "", "ADR 0001")],
            vec![("docs/adr/0001-Some.md", adr_retracted)],
            "an ADR with an uppercase letter in its name also counts as an ADR",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/sub/0001-x.md", "", "ADR 0001")],
            vec![("docs/adr/sub/0001-x.md", adr_retracted)],
            "an ADR in a subdirectory of the location also counts (same as the docs check)",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "docs/adr/0001-x/y.md", "", "ADR 0001")],
            vec![("docs/adr/0001-x/y.md", adr_retracted)],
            "a file whose directory, not its own name, has the form of an ADR name does not count",
        ),
        (
            "B",
            0,
            vec![("a.md", 3, "docs/adr/0001-Some.md", "", "ADR 0001")],
            vec![],
            "form B: the number of an ADR with an uppercase letter in its name matches the named one",
        ),
        (
            "B",
            1,
            vec![("a.md", 3, "docs/adr/0001-x.txt", "", "ADR 0001")],
            vec![],
            "form B: a target that is not .md is not an ADR",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "docs/adr/0003-x.md", "", "ADR 0003")],
            vec![("docs/adr/0003-x.md", en_replacer)],
            "English: the replacing record is active (deprecated inside the supersedes sentence is ignored)",
        ),
        (
            "D",
            0,
            vec![("a.md", 3, "docs/adr/0003-x.md", "", "ADR 0003")],
            vec![("docs/adr/0003-x.md", en_replaced_verb)],
            "English: replaced is not a retraction word",
        ),
        (
            "D",
            1,
            vec![("a.md", 3, "docs/adr/0004-x.md", "", "ADR 0004")],
            vec![("docs/adr/0004-x.md", en_two_lines)],
            "English: the status spans 2 lines (withdrawn)",
        ),
        (
            "E",
            1,
            vec![("doc.md", 7, "b.md", "", "b")],
            vec![("doc.md", en_doc_with_sections), ("b.md", "# Section\n")],
            "English: a link inside an addendum section",
        ),
        (
            "E",
            0,
            vec![("doc.md", 5, "b.md", "", "b")],
            vec![("doc.md", en_doc_with_sections), ("b.md", "# Section\n")],
            "English: a link inside a section that is not an addendum",
        ),
        (
            "E",
            0,
            vec![("doc.md", 11, "b.md", "", "b")],
            vec![("doc.md", en_doc_with_sections), ("b.md", "# Section\n")],
            "English: a heading that says update is not an addendum section",
        ),
        (
            "E",
            0,
            vec![("doc.md", 3, "b.md", "", "b")],
            vec![("doc.md", en_doc_title_like_update), ("b.md", "# Section\n")],
            "English: the title contains a word that marks an addendum",
        ),
    ];
    let mut failures = Vec::new();
    for (form, expected, rows, files, note) in &cases {
        let actual = count(&sweep(rows, files), form);
        if actual != *expected {
            failures.push(format!("form {form} {note}: expected={expected} actual={actual}"));
        }
    }
    report(failures);
}

/// The number of "ADRs without a status line" for form D. English labels are also read as status lines.
#[test]
fn sweep_status_line_cases() {
    let without = regex::Regex::new(r"ステータス行を持たない ADR: (\d+) 本").unwrap();
    // (expected count, destination ADR, description)
    let cases: Vec<(i64, &str, &str)> = vec![
        (
            1,
            "# Decision\n\n- Date: 2026-01-01\n\nBody.\n",
            "English: there is no status line",
        ),
        (
            0,
            "# Decision\n\n- Status: Accepted\n\nBody.\n",
            "English: there is a status line",
        ),
        (
            0,
            "# 決定\n\n- ステータス: 採用\n\n本文。\n",
            "Japanese: there is a status line",
        ),
    ];
    let mut failures = Vec::new();
    for (expected, adr, note) in &cases {
        let out = sweep(
            &[("a.md", 3, "docs/adr/0001-x.md", "", "ADR 0001")],
            &[("docs/adr/0001-x.md", adr)],
        );
        let actual = without
            .captures(&out)
            .map_or(-1, |found| found[1].parse().unwrap_or(-1));
        if actual != *expected {
            failures.push(format!("{note}: expected={expected} actual={actual}"));
        }
    }
    report(failures);
}
