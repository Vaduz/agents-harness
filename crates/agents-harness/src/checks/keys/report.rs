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
        Fault::Form => msg!("check.keys.fault_form", "path・rule・reason の文字列だけを持つ表でない"),
        Fault::UnknownRule => msg!(
            "check.keys.fault_rule",
            "規則の名前が無いか、知らない名前。規則の名前: {rules}",
            rules = rules::names().join(", ")
        ),
        Fault::NoReason => msg!("check.keys.fault_reason", "理由が無い"),
        Fault::NoFile => msg!(
            "check.keys.fault_file",
            "path のファイルが commit の中身に無い（ファイルを消したか移したなら、この項目も直す）"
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
            "（この行の例外は効かない: {why}）",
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
            "鍵の形をした行を足しているので、commit を停止した（値は出さない）:"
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
            "鍵なら、その値を消してステージし直す。外へ出た可能性があるなら、鍵を作り直す。\n鍵でないなら、その行に `{marker} <規則>: <理由>` を書く。注釈を書けないファイルは、設定ファイルの [git.pre_commit] key_check_allow に {{ path, rule, reason }} を足し、設定ファイルも同じ commit に入れる。\nこの検査を使わないなら [git.pre_commit] key_check = false。",
            marker = MARKER
        ));
    }
    if !entries.is_empty() {
        lines.push(msg!(
            "check.keys.entries",
            "使えない例外の項目があるので、commit を停止した:"
        ));
        lines.extend(entries.iter().map(|entry| format!("  {entry}")));
    }
    lines.join("\n")
}
