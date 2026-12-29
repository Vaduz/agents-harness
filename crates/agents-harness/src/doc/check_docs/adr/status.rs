//! Consistency between the statuses of ADRs and the list (the words are in the comment of the parent).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::{STATUS_LINE, adr_docs, adr_number, adr_places, field_value, re};
use crate::config::value::Value;
use crate::doc::check_docs::{Problem, problem};
use crate::doc::{adr_rules, common};
use crate::{msg, pytext};

/// The words that indicate withdrawal (`adr_rules::RETIRED_WORDS`). The same words are looked at in both the status line and
/// the mark of the list, anywhere in the text.
const RETIRED: &str = adr_rules::RETIRED_WORDS;
static RETIRED_WORDS: LazyLock<Regex> = LazyLock::new(|| re(RETIRED));
static INDEX_ENTRY: LazyLock<Regex> = LazyLock::new(|| re(r"^-\s*\[(\d{4})\]\("));
/// The mark of withdrawal attached to a row of the list (only the form where inside parentheses there is a withdrawal
/// word and an arrow to the target). Both full-width and ASCII parentheses are looked at. An ASCII parenthesis can
/// contain the link's `](…)` one level deep.
static INDEX_MARK: LazyLock<Regex> = LazyLock::new(|| {
    let inner = r"(?:[^()]|\([^()]*\))";
    re(&format!(
        r"（[^（）]*(?:{RETIRED})[^（）]*(?:→|->)[^（）]*）|\({inner}*?(?:{RETIRED}){inner}*?(?:→|->){inner}*\)"
    ))
});
static STATUS_ADR_REF: LazyLock<Regex> = LazyLock::new(|| re(r"\[ADR (\d{4})\]"));
/// The section of the side that replaced. In Japanese up to the end of the sentence, in English from `supersedes` to
/// the end of the sentence (the `.` of `./` in a link target is not treated as the end).
static PASSIVE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"を置き換え[^。]*|(?i:\bsupersedes\b)(?:[^.。]|\.[^\s])*"));
static SUPERSEDES_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bsupersedes\b"));

/// Whether the status says it replaced another ADR (`…を置き換える` ("replaces …"), `supersedes`).
fn names_replaced(value: &str) -> bool {
    value.contains("を置き換え") || SUPERSEDES_RE.is_match(value)
}

/// The direction of replacement that the status states. `superseded` / `supersedes` / empty.
fn supersession_of(value: &str) -> &'static str {
    let passive = PASSIVE_RE.replace_all(value, "");
    if RETIRED_WORDS.is_match(&passive) {
        "superseded"
    } else if names_replaced(value) {
        "supersedes"
    } else {
        ""
    }
}

/// Consistency between the ADR statuses and the list. The stages run in this order (the order of the problems is the
/// order of the stages): `status_by_rel` reads the status of every ADR, `no_status_problems` finds the ADRs without a
/// status, `retired_numbers` collects the withdrawn numbers, `index_problems` compares the list with the ADRs and the
/// withdrawn numbers, and `dead_pointer_problems` finds the statuses that point at a withdrawn ADR.
///
/// The ADRs left out by `[docs.exempt]` and `[docs.exempt_dirs]` are not among the ADRs (`adr_docs`), and the comparison
/// with the list is skipped when the list itself is left out.
pub fn check_adr_status(values: &[(String, Value)]) -> Vec<Problem> {
    let (_, index_rel) = adr_places(values);
    let adrs = adr_docs(values);
    if adrs.is_empty() {
        return Vec::new();
    }
    let status = status_by_rel(&adrs);
    let retired = retired_numbers(&status);
    let mut problems = no_status_problems(&adrs, &status);
    if common::not_exempted(values)(&index_rel) {
        let index_body = common::read_text(&common::root().join(&index_rel));
        problems.extend(index_problems(&index_rel, index_body.as_deref(), &adrs, &retired));
    }
    problems.extend(dead_pointer_problems(&adrs, &status, &retired));
    problems
}

/// The value of the status line of every ADR, keyed by path (empty when the line is missing).
fn status_by_rel(adrs: &[(String, String)]) -> BTreeMap<&str, String> {
    adrs.iter()
        .map(|(rel, text)| (rel.as_str(), field_value(text, &STATUS_LINE)))
        .collect()
}

/// The ADRs whose status line is missing or blank (`adr-no-status`).
fn no_status_problems(adrs: &[(String, String)], status: &BTreeMap<&str, String>) -> Vec<Problem> {
    adrs.iter()
        .filter(|(rel, _)| pytext::strip(&status[rel.as_str()]).is_empty())
        .map(|(rel, _)| {
            problem(
                rel,
                0,
                "",
                "adr-no-status",
                &msg!("docs.adr_no_status", "ステータス（または状態）の行が無い"),
            )
        })
        .collect()
}

/// The numbers of the ADRs whose status says they were replaced (the ones without a number in the file name are left
/// out).
fn retired_numbers(status: &BTreeMap<&str, String>) -> BTreeSet<String> {
    status
        .iter()
        .filter(|(_, value)| supersession_of(value) == "superseded")
        .map(|(rel, _)| adr_number(rel))
        .filter(|number| !number.is_empty())
        .collect()
}

/// The numbers the list carries, and among them the numbers whose row has the mark of withdrawal.
fn listed_and_marked(body: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut listed = BTreeSet::new();
    let mut marked = BTreeSet::new();
    for line in body.split('\n') {
        let Some(found) = INDEX_ENTRY.captures(pytext::strip(line)) else {
            continue;
        };
        listed.insert(found[1].to_string());
        if INDEX_MARK.is_match(line) {
            marked.insert(found[1].to_string());
        }
    }
    (listed, marked)
}

/// The list against the ADRs: no list (`adr-no-index`), an ADR missing from the list (`adr-unlisted`), a withdrawn ADR
/// whose row has no mark (`adr-unmarked`), and a row marked although the ADR is in force (`adr-wrongly-marked`).
/// `index_body` is `None` when the list cannot be read.
fn index_problems(
    index_rel: &str,
    index_body: Option<&str>,
    adrs: &[(String, String)],
    retired: &BTreeSet<String>,
) -> Vec<Problem> {
    let Some(body) = index_body else {
        return vec![problem(
            index_rel,
            0,
            "",
            "adr-no-index",
            &msg!(
                "docs.adr_no_index",
                "ADR が {count} 本あるのに、この一覧ファイルを読み取れない",
                count = adrs.len()
            ),
        )];
    };
    let (listed, marked) = listed_and_marked(body);
    let mut by_number: BTreeMap<String, &str> = BTreeMap::new();
    for (rel, _) in adrs {
        by_number.insert(adr_number(rel), rel);
    }
    let known: BTreeSet<String> = adrs
        .iter()
        .map(|(rel, _)| adr_number(rel))
        .filter(|number| !number.is_empty())
        .collect();
    let mut problems = Vec::new();
    for number in known.difference(&listed) {
        problems.push(problem(
            index_rel,
            0,
            number,
            "adr-unlisted",
            &msg!(
                "docs.adr_unlisted",
                "{number}（{path}）が一覧に無い",
                number = number,
                path = by_number.get(number).copied().unwrap_or("")
            ),
        ));
    }
    for number in retired.difference(&marked) {
        problems.push(problem(
            index_rel,
            0,
            number,
            "adr-unmarked",
            &msg!(
                "docs.adr_unmarked",
                "{number} のステータスは取り下げなのに、一覧の行にそう書かれていない",
                number = number
            ),
        ));
    }
    let marked_known: BTreeSet<String> = marked.intersection(&known).cloned().collect();
    for number in marked_known.difference(retired) {
        problems.push(problem(
            index_rel,
            0,
            number,
            "adr-wrongly-marked",
            &msg!(
                "docs.adr_wrongly_marked",
                "{number} のステータスは有効なのに、一覧の行に取り下げと書かれている",
                number = number
            ),
        ));
    }
    problems
}

/// The statuses of the ADRs in force that point at a withdrawn ADR with `[ADR NNNN]` as the present answer
/// (`adr-dead-pointer`). A status that names the ADR it replaced is left out.
fn dead_pointer_problems(
    adrs: &[(String, String)],
    status: &BTreeMap<&str, String>,
    retired: &BTreeSet<String>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (rel, _) in adrs {
        let number = adr_number(rel);
        if number.is_empty() || retired.contains(&number) {
            continue;
        }
        let value = &status[rel.as_str()];
        if names_replaced(value) {
            continue;
        }
        for found in STATUS_ADR_REF.captures_iter(value) {
            if retired.contains(&found[1]) {
                problems.push(problem(
                    rel,
                    0,
                    &found[1],
                    "adr-dead-pointer",
                    &msg!(
                        "docs.adr_dead_pointer",
                        "ステータスが、取り下げ済みの {number} を現在の決定として参照している",
                        number = &found[1]
                    ),
                ));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adr(rel: &str, status: &str) -> (String, String) {
        (rel.to_string(), format!("# t\n\n- ステータス: {status}\n"))
    }

    fn reasons(problems: &[Problem]) -> Vec<(&'static str, String)> {
        problems.iter().map(|row| (row.reason, row.raw.clone())).collect()
    }

    fn numbers(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn status_by_rel_reads_the_status_line_and_leaves_a_missing_one_empty() {
        let adrs = vec![
            adr("d/0001-a.md", "採用"),
            ("d/0002-b.md".to_string(), "# t\n".to_string()),
        ];
        let status = status_by_rel(&adrs);
        assert_eq!(status["d/0001-a.md"], "採用");
        assert_eq!(status["d/0002-b.md"], "");
    }

    #[test]
    fn no_status_problems_name_only_the_adrs_without_a_status() {
        let adrs = vec![
            adr("d/0001-a.md", "採用"),
            adr("d/0002-b.md", "  "),
            adr("d/0003-c.md", ""),
        ];
        let found = no_status_problems(&adrs, &status_by_rel(&adrs));
        let from: Vec<&str> = found.iter().map(|row| row.from.as_str()).collect();
        assert_eq!(from, vec!["d/0002-b.md", "d/0003-c.md"]);
        assert!(found.iter().all(|row| row.reason == "adr-no-status"));
        let ok = vec![adr("d/0001-a.md", "採用")];
        assert!(no_status_problems(&ok, &status_by_rel(&ok)).is_empty());
    }

    #[test]
    fn retired_numbers_take_only_the_superseded_ones_with_a_number() {
        let adrs = vec![
            adr("d/0001-a.md", "廃止"),
            adr("d/0002-b.md", "採用"),
            adr("d/0003-c.md", "0001 を置き換える"),
            adr("d/note.md", "廃止"),
        ];
        assert_eq!(retired_numbers(&status_by_rel(&adrs)), numbers(&["0001"]));
    }

    #[test]
    fn listed_and_marked_separate_the_rows_with_a_mark() {
        let body = "# 一覧\n- [0001](a.md) 旧（廃止 → [0002](b.md)）\n- [0002](b.md) 新\n本文 [0003](c.md)\n";
        let (listed, marked) = listed_and_marked(body);
        assert_eq!(listed, numbers(&["0001", "0002"]));
        assert_eq!(marked, numbers(&["0001"]));
        let (listed, marked) = listed_and_marked("");
        assert!(listed.is_empty() && marked.is_empty());
    }

    #[test]
    fn index_problems_report_an_unreadable_list_once() {
        let adrs = vec![adr("d/0001-a.md", "採用")];
        let found = index_problems("d/README.md", None, &adrs, &BTreeSet::new());
        assert_eq!(reasons(&found), vec![("adr-no-index", String::new())]);
        assert_eq!(found[0].from, "d/README.md");
    }

    #[test]
    fn index_problems_follow_unlisted_unmarked_wrongly_marked() {
        let adrs = vec![
            adr("d/0001-a.md", "廃止"),
            adr("d/0002-b.md", "採用"),
            adr("d/0003-c.md", "採用"),
        ];
        let body = "- [0002](b.md) 現役（廃止 → [0009](z.md)）\n";
        let found = index_problems("d/README.md", Some(body), &adrs, &numbers(&["0001"]));
        assert_eq!(
            reasons(&found),
            vec![
                ("adr-unlisted", "0001".to_string()),
                ("adr-unlisted", "0003".to_string()),
                ("adr-unmarked", "0001".to_string()),
                ("adr-wrongly-marked", "0002".to_string()),
            ]
        );
    }

    #[test]
    fn index_problems_are_empty_when_the_list_matches_and_ignores_unknown_marks() {
        let adrs = vec![adr("d/0001-a.md", "廃止"), adr("d/0002-b.md", "採用")];
        let body =
            "- [0001](a.md) 旧（廃止 → [0002](b.md)）\n- [0002](b.md) 新\n- [0009](z.md) 外（廃止 → [0002](b.md)）\n";
        assert!(index_problems("d/README.md", Some(body), &adrs, &numbers(&["0001"])).is_empty());
    }

    #[test]
    fn dead_pointer_problems_point_at_retired_adrs_from_the_ones_in_force() {
        let adrs = vec![
            adr("d/0001-a.md", "廃止"),
            adr("d/0002-b.md", "採用（[ADR 0001] を参照）"),
            adr("d/0003-c.md", "[ADR 0001] を置き換える"),
            adr("d/0004-d.md", "採用（[ADR 0003] を参照）"),
            adr("d/0005-e.md", "廃止（[ADR 0001] を参照）"),
        ];
        let status = status_by_rel(&adrs);
        let found = dead_pointer_problems(&adrs, &status, &retired_numbers(&status));
        assert_eq!(reasons(&found), vec![("adr-dead-pointer", "0001".to_string())]);
        assert_eq!(found[0].from, "d/0002-b.md");
    }
}
