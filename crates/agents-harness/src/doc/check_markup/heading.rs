//! The rules of headings: where a document starts, how deep a heading goes, whether a level is skipped, and whether every
//! section starts with a top-level heading. Applied to the lines after code is flattened.

use std::sync::LazyLock;

use regex::Regex;

use super::{Issue, issue, re};
use crate::msg;
use crate::pytext;

static HEADING_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(#{1,6})\s+\S"));
static SUB_HEADING_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^#{2}\s+\S"));

fn heading_depth(line: &str) -> Option<(usize, String)> {
    HEADING_RE
        .captures(line)
        .map(|found| (found[1].len(), found[1].to_string()))
}

/// Every section starts with a top-level heading (`#`) (flags the state where there is a `##` but only one `#`).
fn top_level_issues(lines: &[String]) -> Vec<Issue> {
    let tops = lines
        .iter()
        .filter_map(|line| heading_depth(line))
        .filter(|(depth, _)| *depth == 1)
        .count();
    if tops != 1 {
        return Vec::new();
    }
    match lines.iter().position(|line| SUB_HEADING_RE.is_match(line)) {
        Some(at) => vec![issue(
            "heading-top-level",
            at + 1,
            msg!(
                "markup.heading_top_level",
                "先頭だけが # で、ほかが ## になっている。章の見出しはすべて # にする"
            ),
        )],
        None => Vec::new(),
    }
}

pub(super) fn heading_issues(lines: &[String]) -> Vec<Issue> {
    let mut out = top_level_issues(lines);
    let mut previous = 0usize;
    let mut seen_content = false;
    for (index, line) in lines.iter().enumerate() {
        let Some((depth, marks)) = heading_depth(line) else {
            if !pytext::strip(line).is_empty() {
                seen_content = true;
            }
            continue;
        };
        if !seen_content && previous == 0 && depth != 1 {
            out.push(issue(
                "heading-start",
                index + 1,
                msg!("markup.heading_start", "文書は # の見出しで始める"),
            ));
        }
        seen_content = true;
        if depth > 3 {
            out.push(issue(
                "heading-depth",
                index + 1,
                msg!(
                    "markup.heading_depth",
                    "見出しは ### までにする（{marks} は使わない）",
                    marks = marks
                ),
            ));
        } else if previous > 0 && depth > previous + 1 {
            out.push(issue(
                "heading-skip",
                index + 1,
                msg!(
                    "markup.heading_skip",
                    "見出しのレベルを飛ばさない（{previous} の次が {marks} になっている）",
                    previous = "#".repeat(previous),
                    marks = marks
                ),
            ));
        }
        previous = depth.min(3);
    }
    out
}
