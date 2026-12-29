//! Forms D and E, the sortings of what to read (they are not judgments). Form D lists the ADRs that the links point to
//! and whose status holds a word of withdrawal (candidates to read), and form E lists the links inside the sections
//! added later as updates (how to read them).

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::{Entry, re};
use crate::doc::{adr_rules, common};
use crate::msg;
use crate::pytext;

// The words of form D and form E always accept both Japanese and English. They are not switched by the language of the
// config (→ docs/decisions/docs-checks.md#文書の検査は日本語と英語の語を設定の言語によらず両方受け付ける).
/// Form D — the status line (3 spellings. It may continue over several lines).
static STATUS_HEAD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^- (?:ステータス|状態|(?i:status))\s*[:：]"));
/// The section of the side that replaced. In English, from `supersedes` to the end of the sentence (the `.` of `./` in
/// a link target is not treated as the end).
static REPLACES_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"[^。）)]*を置き換え(?:る|た)|(?i:\bsupersedes\b)(?:[^.。]|\.[^\s])*"));
/// The words of withdrawal (`adr_rules::RETIRED_WORDS`), anywhere in the status.
static RETRACTED_RE: LazyLock<Regex> = LazyLock::new(|| re(&format!("({})", adr_rules::RETIRED_WORDS)));
/// Form E — a heading that claims to be an addendum. In English too, `update` is not included (it is common in headings
/// of procedure documents).
static UPDATE_HEADING_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(追記|その後|後日|現在の形|いまの形|(?i:\b(?:addendum|postscript|afterwards|subsequently|later|current\s+form|current\s+state)\b))",
    )
});
static HEADING_LINE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^#+\s"));
static SPACES_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));

/// The status of the target ADR (the text, whether it is withdrawn, and whether there is no status line).
#[derive(Clone)]
pub struct Status {
    pub text: String,
    pub retracted: bool,
    pub none: bool,
}

/// The status of the target ADR. None if it cannot be read. First drops the section "replaces …" and then looks for the
/// withdrawal words.
fn status_of(root: &Path, target: &str, cache: &mut HashMap<String, Option<Status>>) -> Option<Status> {
    if let Some(found) = cache.get(target) {
        return found.clone();
    }
    let status = common::read_text(&root.join(target)).map(|body| {
        let lines: Vec<&str> = body.split('\n').collect();
        let Some(index) = lines.iter().position(|line| STATUS_HEAD_RE.is_match(line)) else {
            return Status {
                text: msg!("link_sweep.no_status", "(ステータス行なし)"),
                retracted: false,
                none: true,
            };
        };
        let mut block = vec![lines[index]];
        let mut cursor = index + 1;
        while cursor < lines.len() && !lines[cursor].starts_with("- ") && !pytext::strip(lines[cursor]).is_empty() {
            block.push(lines[cursor]);
            cursor += 1;
        }
        let text = pytext::strip(&SPACES_RE.replace_all(&block.join(" "), " ")).to_string();
        let passive = REPLACES_RE.replace_all(&text, "");
        Status {
            retracted: RETRACTED_RE.is_match(&passive),
            text,
            none: false,
        }
    });
    cache.insert(target.to_string(), status.clone());
    status
}

/// Form D — the status of the target ADR holds a word of withdrawal (a candidate to read). Returns (for each ADR, (status, the lines pointing
/// to it), in the order of appearance, and the number of ADRs without a status line).
pub(super) fn form_d(rows: &[Entry], root: &Path) -> (Vec<(String, Status, Vec<Entry>)>, usize) {
    let mut cache = HashMap::new();
    let adr_dir = adr_rules::adr_dir(&common::settings());
    let mut by_adr: Vec<(String, Status, Vec<Entry>)> = Vec::new();
    let mut no_status: Vec<String> = Vec::new();
    for row in rows {
        if !adr_rules::is_adr_in(&adr_dir, &row.target) {
            continue;
        }
        let Some(status) = status_of(root, &row.target, &mut cache) else {
            continue;
        };
        if status.none && !no_status.contains(&row.target) {
            no_status.push(row.target.clone());
        }
        if !status.retracted {
            continue;
        }
        match by_adr.iter_mut().find(|(target, _, _)| *target == row.target) {
            Some((_, _, entries)) => entries.push(row.clone()),
            None => by_adr.push((row.target.clone(), status, vec![row.clone()])),
        }
    }
    (by_adr, no_status.len())
}

/// The nearest heading above that line. The first heading (= the title of that document) is not a section.
fn heading_at(root: &Path, src: &str, line: i64, cache: &mut HashMap<String, Vec<(i64, String)>>) -> Option<String> {
    let headings = cache.entry(src.to_string()).or_insert_with(|| {
        common::read_text(&root.join(src)).map_or_default(|body| {
            body.split('\n')
                .enumerate()
                .filter(|(_, text)| HEADING_LINE_RE.is_match(text))
                .map(|(index, text)| (index as i64 + 1, text.to_string()))
                .collect()
        })
    });
    let current = headings.iter().take_while(|(number, _)| *number <= line).last()?;
    if Some(current) == headings.first() {
        return None;
    }
    Some(current.1.clone())
}

/// For each referrer, (the row of the ledger, the heading). In the order of appearance.
type BySource = Vec<(String, Vec<(Entry, String)>)>;

/// Form E — links inside sections added later as updates (a sorting of how to read). Returns, for each referrer, (the
/// row, the heading). In the order of appearance.
/// If the line number is not a number, returns that string.
fn form_e(rows: &[Entry], root: &Path) -> Result<BySource, String> {
    let mut cache = HashMap::new();
    let mut by_src: Vec<(String, Vec<(Entry, String)>)> = Vec::new();
    for row in rows {
        let line: i64 = row.line.trim().parse().map_err(|_| row.line.clone())?;
        let Some(heading) = heading_at(root, &row.src, line, &mut cache) else {
            continue;
        };
        if !UPDATE_HEADING_RE.is_match(&heading) {
            continue;
        }
        match by_src.iter_mut().find(|(src, _)| *src == row.src) {
            Some((_, found)) => found.push((row.clone(), heading)),
            None => by_src.push((row.src.clone(), vec![(row.clone(), heading)])),
        }
    }
    Ok(by_src)
}

fn head(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// The lines of the report of form D. The ADRs are ordered by the number of links pointing to them, most first (the
/// order of appearance among equal numbers).
pub(super) fn form_d_lines(mut by_adr: Vec<(String, Status, Vec<Entry>)>, no_status: usize) -> Vec<String> {
    let links: usize = by_adr.iter().map(|(_, _, entries)| entries.len()).sum();
    let mut lines = vec![
        String::new(),
        msg!(
            "link_sweep.form_d",
            "形 D リンク先の ADR に取り下げを示す語がある: ADR {adrs} 本 / それを指すリンク {links} 本",
            adrs = by_adr.len(),
            links = links
        ),
        format!(
            "  {}",
            msg!(
                "link_sweep.form_d_note",
                "（判定ではなく、取り下げを確認して読む候補。経緯として参照していると文に書いてあれば問題ない）"
            )
        ),
    ];
    by_adr.sort_by_key(|(_, _, entries)| std::cmp::Reverse(entries.len()));
    for (target, status, entries) in &by_adr {
        lines.push(format!("  {target}  {}", head(&status.text, 90)));
        for row in entries {
            lines.push(format!("      {}\t{}:{}\t{}", row.id, row.src, row.line, row.text));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "  {}",
        msg!(
            "link_sweep.no_status_count",
            "ステータス行が無い ADR: {count} 本（新しい書式。取り下げではない）",
            count = no_status
        )
    ));
    lines
}

/// The lines of the report of form E. The files are ordered by the number of links in them, most first (the order of
/// appearance among equal numbers).
fn form_e_lines(mut by_src: BySource) -> Vec<String> {
    let links: usize = by_src.iter().map(|(_, found)| found.len()).sum();
    let mut lines = vec![
        String::new(),
        msg!(
            "link_sweep.form_e",
            "形 E 後から追加した更新の節の中のリンク: {links} 本 / {files} ファイル",
            links = links,
            files = by_src.len()
        ),
        format!(
            "  {}",
            msg!(
                "link_sweep.form_e_note",
                "（判定ではなく、読み方の区分。手順の文書と同じように読む）"
            )
        ),
    ];
    by_src.sort_by_key(|(_, found)| std::cmp::Reverse(found.len()));
    for (src, found) in &by_src {
        lines.push(format!(
            "  {}",
            msg!(
                "link_sweep.links_in_file",
                "{src}  {count} 本",
                src = src,
                count = found.len()
            )
        ));
        for (row, heading) in found {
            lines.push(format!(
                "      {}\t:{}\t{}\t→ {}",
                row.id,
                row.line,
                head(heading, 50),
                row.target
            ));
        }
    }
    lines
}

/// The lines of the report of form E, or the text of the error when a line number of the ledger is not a number.
pub(super) fn form_e_report(rows: &[Entry], root: &Path) -> Result<Vec<String>, String> {
    form_e(rows, root).map(form_e_lines).map_err(|line| {
        msg!(
            "link_sweep.line_not_number",
            "一覧の行番号が数でない: {line}",
            line = pytext::py_repr_str(&line)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::super::entry;
    use super::*;

    fn status(text: &str) -> Status {
        Status {
            text: text.to_string(),
            retracted: true,
            none: false,
        }
    }

    #[test]
    fn form_d_lines_put_the_adr_with_more_links_first_and_keep_the_order_of_equals() {
        let by_adr = vec![
            (
                "docs/adr/0001-a.md".to_string(),
                status("s1"),
                vec![entry("L1", "a.md", "1")],
            ),
            (
                "docs/adr/0002-b.md".to_string(),
                status("s2"),
                vec![entry("L2", "a.md", "2"), entry("L3", "a.md", "3")],
            ),
            (
                "docs/adr/0003-c.md".to_string(),
                status("s3"),
                vec![entry("L4", "a.md", "4")],
            ),
        ];
        let lines = form_d_lines(by_adr, 2);
        let heads: Vec<&String> = lines.iter().filter(|line| line.starts_with("  docs/")).collect();
        assert_eq!(
            heads,
            vec![
                "  docs/adr/0002-b.md  s2",
                "  docs/adr/0001-a.md  s1",
                "  docs/adr/0003-c.md  s3"
            ]
        );
        assert_eq!(
            lines[1],
            "形 D リンク先の ADR に取り下げを示す語がある: ADR 3 本 / それを指すリンク 4 本"
        );
        assert_eq!(lines[lines.len() - 2], "");
        assert!(lines[lines.len() - 1].starts_with("  ステータス行が無い ADR: 2 本"));
    }

    #[test]
    fn form_d_lines_cut_the_status_at_90_characters_and_show_zero_adrs() {
        let long = "あ".repeat(100);
        let lines = form_d_lines(vec![("t.md".to_string(), status(&long), vec![])], 0);
        assert_eq!(lines[3], format!("  t.md  {}", "あ".repeat(90)));
        let none = form_d_lines(vec![], 0);
        assert_eq!(
            none[1],
            "形 D リンク先の ADR に取り下げを示す語がある: ADR 0 本 / それを指すリンク 0 本"
        );
        assert_eq!(none.len(), 5);
    }

    #[test]
    fn form_e_lines_put_the_file_with_more_links_first_and_cut_the_heading_at_50() {
        let long = format!("## {}", "い".repeat(60));
        let by_src: BySource = vec![
            (
                "one.md".to_string(),
                vec![(entry("L1", "one.md", "5"), "## 追記".to_string())],
            ),
            (
                "two.md".to_string(),
                vec![
                    (entry("L2", "two.md", "6"), long.clone()),
                    (entry("L3", "two.md", "7"), "## 追記".to_string()),
                ],
            ),
        ];
        let lines = form_e_lines(by_src);
        assert_eq!(lines[1], "形 E 後から追加した更新の節の中のリンク: 3 本 / 2 ファイル");
        assert_eq!(lines[3], "  two.md  2 本");
        assert_eq!(
            lines[4],
            format!(
                "      L2\t:6\t{}\t→ docs/a.md",
                long.chars().take(50).collect::<String>()
            )
        );
        assert_eq!(lines[6], "  one.md  1 本");
    }

    #[test]
    fn form_e_report_returns_the_error_only_for_a_line_number_that_is_not_a_number() {
        let root = Path::new(".");
        assert_eq!(form_e_report(&[], root), Ok(form_e_lines(vec![])));
        assert_eq!(
            form_e_report(&[entry("L1", "a.md", "abc")], root),
            Err("一覧の行番号が数でない: 'abc'".to_string())
        );
    }
}
