//! The ranges of a Markdown text that the rewrite looks at: fences, inline code and headings. Positions are byte
//! positions.

use std::sync::OnceLock;

use regex::Regex;

use crate::markdown::{self, Step};
use crate::pytext;

/// The depth and the text of a heading line. Whether a line is a heading is decided by `markdown::HEADING_RE`; this pattern only
/// splits it, and it removes the closing run of `#` from the text (the text is matched against section names).
fn heading() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(#{1,6})\s+(.*?)\s*#*\s*$").unwrap())
}

/// Ranges (byte positions) of fences and inline code.
pub(super) fn code_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut open = None;
    let mut start = 0;
    let mut offset = 0;
    for line in pytext::splitlines_keepends(text) {
        match markdown::advance(line, &mut open) {
            Step::Opened => start = offset,
            Step::Closed => spans.push((start, offset + line.len())),
            Step::Inside => {}
            Step::Outside => {
                spans.extend(inline_code(line).into_iter().map(|(a, b)| (offset + a, offset + b)));
            }
        }
        offset += line.len();
    }
    if open.is_some() {
        spans.push((start, offset));
    }
    spans
}

/// Ranges of inline code within one line (closed by a run of backticks of the same length).
fn inline_code(line: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while let Some(found) = line[i..].find('`') {
        i += found;
        let run = bytes[i..].iter().take_while(|byte| **byte == b'`').count();
        let ticks = "`".repeat(run);
        let mut close = line[i + run..].find(&ticks).map(|at| at + i + run);
        while let Some(at) = close {
            if bytes.get(at + run) == Some(&b'`') {
                close = line[at + run + 1..].find(&ticks).map(|next| next + at + run + 1);
            } else {
                break;
            }
        }
        match close {
            None => i += run,
            Some(at) => {
                spans.push((i, at + run));
                i = at + run;
            }
        }
    }
    spans
}

/// Headings outside fences (position, level, heading string).
pub(super) fn headings(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut open = None;
    let mut offset = 0;
    for line in pytext::splitlines_keepends(text) {
        if markdown::advance(line, &mut open) == Step::Outside
            && markdown::HEADING_RE.is_match(line)
            && let Some(found) = heading().captures(line.trim_end_matches('\n'))
        {
            out.push((offset, found[1].len(), found[2].to_string()));
        }
        offset += line.len();
    }
    out
}

pub(super) fn inside(spans: &[(usize, usize)], start: usize, end: usize) -> bool {
    spans.iter().any(|(a, b)| *a <= start && end <= *b)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Passing example: a fence is closed by a marker of the same character that is at least as long, and an unclosed fence runs to the end of
    // the text. Failing example: a shorter marker or a marker of the other character does not close it, so what follows stays inside.
    #[test]
    fn code_spans_follow_the_fences() {
        let text = "a `x`\n`````\ncode `y`\n~~~\n```\n``````\nb `z`\n```\ntail";
        let spans = code_spans(text);
        let shown: Vec<&str> = spans.iter().map(|(a, b)| &text[*a..*b]).collect();
        assert_eq!(
            shown,
            ["`x`", "`````\ncode `y`\n~~~\n```\n``````\n", "`z`", "```\ntail"]
        );
    }

    // Passing example: headings outside fences are returned with their offset and level. Failing example: a heading inside a fence is not.
    #[test]
    fn headings_skip_what_is_inside_fences() {
        let text = "# One\n```\n## Hidden\n```\n~~~\n### Hidden\n~~~\n## Two ##\n";
        assert_eq!(
            headings(text),
            vec![
                (0, 1, "One".to_string()),
                (text.rfind("## Two").unwrap(), 2, "Two".to_string())
            ]
        );
    }

    // Passing example: a fence indented 4 spaces is a fence, as in the shared reading (a fence inside a nested list item starts there), and
    // ```` ```rust ```` inside a fence does not close it. Failing example: the same text read with a 3-space limit would leave the content outside.
    #[test]
    fn indented_fences_and_info_strings_follow_the_shared_reading() {
        let text = "    ```\n    # H\n    ```rust\n    ```\n# Real\n";
        assert_eq!(
            headings(text),
            vec![(text.find("# Real").unwrap(), 1, "Real".to_string())]
        );
    }

    #[test]
    fn inline_code_matches_same_length_runs() {
        assert_eq!(inline_code("a `b` c"), vec![(2, 5)]);
        assert_eq!(inline_code("``a`b``"), vec![(0, 7)]);
        assert_eq!(inline_code("`open"), Vec::<(usize, usize)>::new());
    }
}
