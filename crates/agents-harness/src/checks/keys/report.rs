//! The text of the findings. It holds paths, line numbers, rule names and the numbers of entries, and nothing else of
//! what was read. A path is printed with what looks like a key in it covered.

use crate::msg;

use super::allow::{Fault, MARKER};
use super::rules;

/// The most places a report lists.
const PLACES: usize = 50;

/// One added line that a rule matches and no exception lets through.
#[derive(Debug)]
pub struct Finding {
    pub path: String,
    pub line: u32,
    pub rule: &'static str,
    /// What is wrong with the marker on the line, if it has one for nothing.
    pub marker: Option<Fault>,
}

/// `path` with the values that the rules match replaced, and control characters escaped.
pub fn shown(path: &str) -> String {
    let mut ranges: Vec<_> = rules::find(path).into_iter().map(|(_, range)| range).collect();
    ranges.sort_by_key(|range| range.start);
    let (mut out, mut at) = (String::new(), 0);
    for range in ranges {
        if range.start >= at {
            out.push_str(&path[at..range.start]);
            out.push_str("***");
        }
        at = at.max(range.end);
    }
    out.push_str(&path[at..]);
    out.chars()
        .map(|ch| {
            if ch.is_control() {
                ch.escape_default().to_string()
            } else {
                ch.to_string()
            }
        })
        .collect()
}

fn why(fault: Fault) -> String {
    match fault {
        Fault::Form => msg!(
            "check.keys.fault_form",
            "path・rule・reason だけを文字列で持つテーブルになっていない"
        ),
        Fault::UnknownRule => msg!(
            "check.keys.fault_rule",
            "ルール名が無いか、存在しないルール名。指定できる名前: {rules}",
            rules = rules::names().join(", ")
        ),
        Fault::NoReason => msg!("check.keys.fault_reason", "reason が無い"),
        Fault::NoFile => msg!(
            "check.keys.fault_file",
            "path のファイルが commit の内容に無い。ファイルを削除か移動したなら、この項目も直す"
        ),
    }
}

/// An entry of `key_check_allow` that cannot be used, named by its number.
pub fn entry(number: usize, fault: Fault) -> String {
    msg!(
        "check.keys.entry",
        "[git.pre_commit] key_check_allow の {number} 件目: {why}",
        number = number,
        why = why(fault)
    )
}

fn place(finding: &Finding) -> String {
    let mut text = msg!(
        "check.keys.place",
        "{path} の {line} 行目: {rule}",
        path = shown(&finding.path),
        line = finding.line,
        rule = finding.rule
    );
    if let Some(fault) = finding.marker {
        text.push_str(&msg!(
            "check.keys.marker_fault",
            "（この行の例外は適用されない: {why}）",
            why = why(fault)
        ));
    }
    text
}

/// The output of a stage that stops the commit. Empty if there is nothing to say.
pub fn text(findings: &[Finding], entries: &[String]) -> String {
    let mut lines = Vec::new();
    if !findings.is_empty() {
        lines.push(msg!(
            "check.keys.stopped",
            "追加した行に API キーや秘密鍵の形をした値があるので、commit を止めた（値は表示しない）:"
        ));
        lines.extend(
            findings
                .iter()
                .take(PLACES)
                .map(|finding| format!("  {}", place(finding))),
        );
        if findings.len() > PLACES {
            lines.push(format!(
                "  {}",
                msg!("check.keys.more", "ほか {count} 件", count = findings.len() - PLACES)
            ));
        }
        lines.push(msg!(
            "check.keys.how",
            "実際のキーなら、値を削除してからステージし直す。外部に漏れた可能性があるなら、キーを再発行する。\nキーでないなら、その行に `{marker} <ルール名>: <理由>` を書く。コメントを書けないファイルは、設定ファイルの [git.pre_commit] key_check_allow に {{ path, rule, reason }} を追加し、設定ファイルも同じ commit に入れる。\nこのチェックを使わないなら、[git.pre_commit] key_check = false にする。",
            marker = MARKER
        ));
    }
    if !entries.is_empty() {
        lines.push(msg!(
            "check.keys.entries",
            "key_check_allow に使えない項目があるので、commit を止めた:"
        ));
        lines.extend(entries.iter().map(|entry| format!("  {entry}")));
    }
    lines.join("\n")
}
