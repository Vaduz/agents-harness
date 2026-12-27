//! The conventions of ADRs (statuses and the list, backlinks from referrers). The parts that two or more children use
//! (how an ADR is found and how the status line and the number are read) are held here.
//!
//! - `status` — consistency between the statuses of ADRs and the list, and statuses that point at a withdrawn ADR.
//! - `backlinks` — whether the documents named on the referrer line reference the ADR.
//! - `numbers` — two or more ADRs that carry the same number.

pub mod backlinks;
pub mod numbers;
pub mod status;

use std::sync::LazyLock;

use regex::Regex;

use crate::config::value::Value;
use crate::doc::{adr_rules, common};
use crate::pytext;

fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace(r"\s", pytext::SPACE)).unwrap()
}

// The words always accept both Japanese and English. They are not switched by the language of the config (so that a
// clone mixing the two languages behaves the same →
// docs/decisions/docs-checks.md#文書の検査は日本語と英語の語を設定の言語によらず両方受け付ける).

/// The label of the status line (`ステータス`, `状態` and `Status` are looked at).
static STATUS_LINE: LazyLock<Regex> = LazyLock::new(|| re(r"^-\s*(?:ステータス|状態|(?i:status))\s*[:：]\s*(.*)$"));
static LIST_ITEM_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^-\s"));

fn adr_number(rel: &str) -> String {
    adr_rules::adr_number_of(rel).unwrap_or_default().to_string()
}

/// The value of a bullet field. Continuation lines are joined too (stops at a `- ` at the start of a line and at a
/// blank line). No space is inserted at the joint if both neighbors are outside ASCII.
fn field_value(text: &str, label: &Regex) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let Some(start) = lines.iter().position(|line| label.is_match(line)) else {
        return String::new();
    };
    let mut value = label
        .captures(lines[start])
        .map_or_default(|found| found[1].to_string());
    for line in &lines[start + 1..] {
        if pytext::strip(line).is_empty() || LIST_ITEM_RE.is_match(line) {
            break;
        }
        let next = pytext::strip(line);
        let both_wide = value.chars().next_back().is_some_and(|last| last as u32 > 127)
            && next.chars().next().is_some_and(|first| first as u32 > 127);
        if both_wide {
            value.push_str(next);
        } else {
            value.push(' ');
            value.push_str(next);
        }
    }
    value
}

fn adr_places(values: &[(String, Value)]) -> (String, String) {
    (adr_rules::adr_dir(values), adr_rules::adr_index(values))
}

/// The paths of the ADR bodies (excluding the README of the list, and the ADRs left out by `[docs.exempt]` and
/// `[docs.exempt_dirs]`), in path order. What `git ls-files` lists: the tracked files, and the files added with
/// `git add -N`; an untracked file is not in it (it is not in any commit yet).
fn adr_paths(values: &[(String, Value)]) -> Vec<String> {
    let (base, index) = adr_places(values);
    let keep = common::not_exempted(values);
    let mut rels = common::tracked(&[&format!("{base}/*.md")]);
    rels.sort();
    rels.into_iter().filter(|rel| *rel != index && keep(rel)).collect()
}

/// The ADR bodies (`adr_paths` with their text). Unreadable ones are skipped.
fn adr_docs(values: &[(String, Value)]) -> Vec<(String, String)> {
    adr_paths(values)
        .into_iter()
        .filter_map(|rel| common::read_text(&common::root().join(&rel)).map(|body| (rel, body)))
        .collect()
}
