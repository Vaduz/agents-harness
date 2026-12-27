//! The bodies of text the decisions are applied to: frontmatter, code fences and inline code flattened out of the
//! lines. The line numbers are kept, so a finding points at the line of the original. The reason there are three
//! bodies is in `description` of the parent (the description shown by `--help`).

use std::sync::LazyLock;

use regex::Regex;

use super::re;
use crate::doc::{common, slug};
use crate::markdown::{self, Step};

static INLINE_CODE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"`[^`]*`"));
static BOLD_SPAN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\*\*[^\n]*?\*\*|__[^\n]*?__"));

/// Flattens frontmatter into blank lines (line numbers are kept).
pub(in crate::doc) fn blank_frontmatter(lines: &[String]) -> Vec<String> {
    if lines.first().is_none_or(|line| line != "---") {
        return lines.to_vec();
    }
    let Some(end) = lines.iter().skip(1).position(|line| line == "---").map(|at| at + 1) else {
        return lines.to_vec();
    };
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| if index <= end { String::new() } else { line.clone() })
        .collect()
}

/// Flattens only the inside of code fences into blank lines (inline code is kept).
pub(super) fn blank_fences(lines: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    let mut fence = None;
    for line in lines {
        if slug::fence_step(line, &mut fence) {
            out.push(String::new());
            continue;
        }
        out.push(if fence.is_none() { line.clone() } else { String::new() });
    }
    out
}

/// Flattens the matched part into spaces of the same number of characters (Python's `" " * len(m.group(0))`).
fn blank_matches(pattern: &Regex, line: &str) -> String {
    pattern
        .replace_all(line, |found: &regex::Captures| " ".repeat(common::char_len(&found[0])))
        .into_owned()
}

/// Flattens code blocks and inline code into spaces (line numbers are kept). A fence opens and closes as in
/// `blank_fences` (`markdown::advance`).
pub(in crate::doc) fn strip_code(lines: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    let mut fence = None;
    for line in lines {
        if markdown::advance(line, &mut fence) != Step::Outside {
            out.push(String::new());
            continue;
        }
        out.push(blank_matches(&INLINE_CODE_RE, line));
    }
    out
}

/// Flattens bold into spaces. This is so that the detection of italic does not pick up `**emphasis**` a second time.
pub(super) fn blank_bold(line: &str) -> String {
    blank_matches(&BOLD_SPAN_RE, line)
}

/// The decision table of `blank_fences`: it blanks the fence lines and what is inside, and it opens and closes a fence as
/// `slug::fence_step` does (the same mark closes; the other mark inside is text).
#[cfg(test)]
mod tests {
    use super::*;

    /// Each row is (name, the lines, the lines kept; the others are blanked). A line of `fence_step` is a fence line
    /// whether it opens, closes or is skipped inside, so the rows also compare the two.
    #[test]
    fn blank_fences_opens_and_closes_as_fence_step_does() {
        let cases: &[(&str, &[&str], &[usize])] = &[
            ("unchanged without a fence", &["a", "b"], &[0, 1]),
            (
                "blanks the content and the fence lines of a backtick fence",
                &["a", "```", "x", "```", "b"],
                &[0, 4],
            ),
            ("the same for a tilde fence", &["a", "~~~", "x", "~~~", "b"], &[0, 4]),
            (
                "~~~ inside backticks does not close the fence and stays inside as text",
                &["```", "~~~", "x", "```", "b"],
                &[4],
            ),
            (
                "``` inside tildes does not close the fence",
                &["~~~", "```", "x", "~~~", "b"],
                &[4],
            ),
            (
                "a fence that is not closed is blanked to the end",
                &["a", "```", "x", "y"],
                &[0],
            ),
        ];
        for (name, input, kept) in cases {
            let lines: Vec<String> = input.iter().map(|line| (*line).to_string()).collect();
            let out = blank_fences(&lines);
            let want: Vec<String> = (0..lines.len())
                .map(|at| {
                    if kept.contains(&at) {
                        lines[at].clone()
                    } else {
                        String::new()
                    }
                })
                .collect();
            assert_eq!(out, want, "{name}");
            let mut fence = None;
            let by_step: Vec<bool> = lines.iter().map(|line| slug::fence_step(line, &mut fence)).collect();
            for (at, line) in lines.iter().enumerate() {
                if by_step[at] {
                    assert!(out[at].is_empty(), "{name}: fence line {line}");
                }
            }
        }
    }
}
