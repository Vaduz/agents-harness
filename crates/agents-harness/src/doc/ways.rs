//! What `init` and `doctor` (C21 and T06) say about the findings of the document checks: the kind of a finding, the row to
//! write in a table of reasons, and the link lines that put missing headings into the table of contents (→
//! docs/decisions/docs-checks.md#自分の文書があるリポジトリでは指摘の種類ごとに直し方と確認のやめ方を出し確認は自動で切らない).

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::check_docs::reason;
use super::{common, slug};
use crate::config;
use crate::msg;

/// The kinds of findings of `harness docs` that have a way out of their own, in the order they are named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// There is no table of contents to check against. Doctor reads this as not set up (C21 `missing`), not as a
    /// failure.
    NoIndex,
    /// A heading that the table of contents does not link.
    NotInIndex,
    /// A link to a document without a heading.
    NoAnchor,
    /// A reference whose target does not exist.
    MissingTarget,
    /// Everything else (`harness docs` says how to fix it).
    Other,
}

pub fn kind_of(value: &str) -> Kind {
    match value {
        reason::MISSING_INDEX => Kind::NoIndex,
        reason::NOT_IN_INDEX => Kind::NotInIndex,
        reason::NO_ANCHOR => Kind::NoAnchor,
        reason::MISSING_ANCHOR
        | reason::MISSING_FILE
        | reason::MISSING_PATH
        | reason::MISSING_NAME
        | reason::UNKNOWN_DOC => Kind::MissingTarget,
        _ => Kind::Other,
    }
}

/// One finding of `harness docs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub kind: Kind,
    /// The file the finding is about: the file that holds the reference, and for `NotInIndex` the file of the heading.
    pub file: String,
    /// The anchor of the heading (`NotInIndex` only).
    pub anchor: String,
    /// The file the finding is reported in (for `NotInIndex`, the table of contents).
    pub from: String,
}

/// The findings in the output of `harness docs --json`. None if the output is not that list.
pub fn docs_findings(json: &str) -> Option<Vec<Finding>> {
    let rows: Vec<Value> = serde_json::from_str(json).ok()?;
    rows.iter()
        .map(|row| {
            let text = |key: &str| row.get(key).and_then(Value::as_str);
            let (from, kind) = (text("from")?, kind_of(text("reason")?));
            let (file, anchor) = match kind {
                Kind::NotInIndex => text("raw")?.split_once('#')?,
                _ => (from, ""),
            };
            Some(Finding {
                kind,
                file: file.to_string(),
                anchor: anchor.to_string(),
                from: from.to_string(),
            })
        })
        .collect()
}

/// The file of each finding in the output of `harness markup --json`. None if the output is not that list.
pub fn markup_files(json: &str) -> Option<Vec<String>> {
    let rows: Vec<Value> = serde_json::from_str(json).ok()?;
    rows.iter()
        .map(|row| row.get("from").and_then(Value::as_str).map(str::to_string))
        .collect()
}

/// The findings of one kind.
pub fn of_kind(findings: &[Finding], kind: Kind) -> impl Iterator<Item = &Finding> {
    findings.iter().filter(move |finding| finding.kind == kind)
}

/// Whether the header `[table]` is written (not as a comment) in the text of the settings.
fn header_written(settings: &str, table: &str) -> bool {
    let header = format!("[{table}]");
    settings.lines().any(|line| line.trim_start().starts_with(&header))
}

/// The row to write so that `file` is left out, the table it belongs under, and whether that header is there already (a
/// second header of the same table is a TOML error).
pub fn table_row(settings: &str, table: &str, file: &str) -> String {
    let reason = msg!("docs.way_reason", "<理由>");
    let row = format!("\"{file}\" = \"{reason}\"");
    let path = config::load::CONFIG_REL;
    if header_written(settings, table) {
        msg!(
            "docs.way_row_under",
            "{path} にある [{table}] の下に {row} を書く",
            path = path,
            table = table,
            row = row
        )
    } else {
        msg!(
            "docs.way_row_new",
            "{path} に [{table}] の見出しを足して {row} を書く",
            path = path,
            table = table,
            row = row
        )
    }
}

/// The line that leaves a whole directory out instead of one file, under `table` (a table of directories): the
/// directory at the root that holds the first of `files` that is in one. None when all of them are at the root.
pub fn directory_row<'a>(settings: &str, table: &str, files: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let directory = files.into_iter().find_map(|file| file.split_once('/'))?.0;
    let row = table_row(settings, table, &format!("{directory}/"));
    Some(msg!(
        "docs.way_directory",
        "ディレクトリごと外すなら、{row}（後で足す文書も確認しなくなる）",
        row = row
    ))
}

/// The text of the settings of the clone at `root` (empty if it cannot be read).
pub fn settings_text(root: &Path) -> String {
    common::read_text(&root.join(config::load::CONFIG_REL)).unwrap_or_default()
}

/// The path of `file` as a link written in `index` (both relative to the root of the repository).
fn link_path(index: &str, file: &str) -> String {
    let mut from: Vec<&str> = index.split('/').collect();
    from.pop();
    let to: Vec<&str> = file.split('/').collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = "../".repeat(from.len() - shared);
    let start = if up.is_empty() { "./" } else { &up };
    format!("{start}{}", to[shared..].join("/"))
}

/// The list items that link the headings of the `NotInIndex` findings in the files that `wanted` accepts, as they are
/// written into the table of contents. A heading that cannot be read back is left out.
pub fn link_lines(root: &Path, findings: &[Finding], wanted: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut titles: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut lines = Vec::new();
    for finding in of_kind(findings, Kind::NotInIndex).filter(|finding| wanted(&finding.file)) {
        let of_file = titles.entry(finding.file.clone()).or_insert_with(|| {
            let body = common::read_text(&root.join(&finding.file)).unwrap_or_default();
            slug::heading_entries(&body, usize::MAX)
                .into_iter()
                .map(|(_, title, anchor)| (anchor, title))
                .collect()
        });
        if let Some(title) = of_file.get(&finding.anchor) {
            lines.push(format!(
                "- [{title}]({}#{})",
                link_path(&finding.from, &finding.file),
                finding.anchor
            ));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn kinds_tell_the_three_cases_apart_from_the_rest() {
        assert_eq!(kind_of("not-in-index"), Kind::NotInIndex);
        assert_eq!(kind_of("missing-index"), Kind::NoIndex);
        assert_eq!(kind_of("no-anchor"), Kind::NoAnchor);
        for value in [
            "missing-path",
            "missing-file",
            "missing-anchor",
            "missing-name",
            "unknown-doc",
        ] {
            assert_eq!(kind_of(value), Kind::MissingTarget, "{value}");
        }
        for value in ["adr-unlisted", "missing-script", "label-doc"] {
            assert_eq!(kind_of(value), Kind::Other, "{value}");
        }
    }

    #[test]
    fn docs_findings_read_the_list_and_nothing_else() {
        // Passing example: the file of a missing heading is the one in `raw`, and of the others the one that holds it.
        let json = r#"[{"from":"AGENTS.md","line":0,"raw":"docs/a.md#top","reason":"not-in-index","detail":"d"},
            {"from":"docs/b.md","line":3,"raw":"[x](c.md)","reason":"no-anchor","detail":"d"}]"#;
        let found = docs_findings(json).expect("list");
        assert_eq!((found[0].file.as_str(), found[0].anchor.as_str()), ("docs/a.md", "top"));
        assert_eq!(found[0].from, "AGENTS.md");
        assert_eq!((found[1].file.as_str(), found[1].kind), ("docs/b.md", Kind::NoAnchor));
        // Failing example: a message that is not the list, and a row without a reason.
        assert_eq!(docs_findings("[docs] enabled = false"), None);
        assert_eq!(docs_findings(r#"[{"from":"a.md"}]"#), None);
        assert_eq!(
            markup_files(r#"[{"from":"a.md"},{"from":"a.md"}]"#).map(|f| f.len()),
            Some(2)
        );
        assert_eq!(markup_files("not json"), None);
    }

    #[test]
    fn table_row_says_whether_the_header_is_already_there() {
        let written = "[docs.markup_exempt]\n\"README.md\" = \"r\"\n";
        let commented = "# [docs.markup_exempt]\n";
        assert!(table_row(written, "docs.markup_exempt", "a.md").contains("にある [docs.markup_exempt] の下に"));
        assert!(table_row(commented, "docs.markup_exempt", "a.md").contains("の見出しを足して \"a.md\""));
        // The header of another table with the same beginning does not count.
        assert!(!header_written("[docs.markup_exempt_dirs]\n", "docs.markup_exempt"));
    }

    #[test]
    fn directory_row_names_the_directory_and_says_whether_its_header_is_there() {
        let line = directory_row(
            "[docs.markup_exempt_dirs]\n",
            "docs.markup_exempt_dirs",
            ["a.md", "docs/x/b.md"],
        )
        .expect("a file in a directory");
        assert!(
            line.contains("にある [docs.markup_exempt_dirs] の下に \"docs/\" = "),
            "{line}"
        );
        let line = directory_row("", "docs.exempt_dirs", ["docs/b.md"]).expect("a file in a directory");
        assert!(line.contains("[docs.exempt_dirs] の見出しを足して \"docs/\""), "{line}");
        // Only files at the root: there is no directory to name.
        assert_eq!(directory_row("", "docs.exempt_dirs", ["README.md", "AGENTS.md"]), None);
    }

    #[test]
    fn link_lines_link_only_the_wanted_files_from_the_place_of_the_table_of_contents() {
        let dir = TempDir::new("agents-harness-ways-").expect("temp dir");
        std::fs::create_dir_all(dir.path.join("docs")).expect("dir");
        std::fs::write(dir.path.join("docs/a.md"), "# Top\n\n# Next one\n").expect("write");
        std::fs::write(dir.path.join("docs/b.md"), "# Other\n").expect("write");
        let finding = |file: &str, anchor: &str, from: &str| Finding {
            kind: Kind::NotInIndex,
            file: file.to_string(),
            anchor: anchor.to_string(),
            from: from.to_string(),
        };
        let findings = [
            finding("docs/a.md", "next-one", "AGENTS.md"),
            finding("docs/b.md", "other", "AGENTS.md"),
            finding("docs/a.md", "gone", "AGENTS.md"),
        ];
        let lines = link_lines(&dir.path, &findings, &|file| file == "docs/a.md");
        assert_eq!(lines, ["- [Next one](./docs/a.md#next-one)"]);
        assert!(link_lines(&dir.path, &findings, &|_| false).is_empty());
        assert_eq!(link_path("docs/index.md", "docs/a.md"), "./a.md");
        assert_eq!(link_path("meta/index.md", "docs/a.md"), "../docs/a.md");
    }
}
