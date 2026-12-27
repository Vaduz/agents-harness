//! The unit that `doc-search` returns: a heading of any level and the lines up to the next heading (→
//! docs/decisions/search.md#検索の単位は見出しの節にし本文は返さない). Pure: no read of the machine.

use crate::markdown::{HEADING_RE, Step, advance};
use crate::pytext;

/// One section of a document.
#[derive(Debug, PartialEq)]
pub struct Section<'a> {
    /// The heading without the `#`s. Empty for the lines before the first heading.
    pub heading: &'a str,
    /// The number of the first line (from 1): the heading line.
    pub start: usize,
    /// The number of the last line that is not blank.
    pub end: usize,
    /// The lines from `start` to `end`, the heading line included.
    pub lines: Vec<&'a str>,
}

impl<'a> Section<'a> {
    /// The lines without the heading line.
    pub fn body(&self) -> &[&'a str] {
        if self.heading.is_empty() {
            &self.lines
        } else {
            &self.lines[1..]
        }
    }
}

/// The section of `lines` that starts at line `start`, without its trailing blank lines. None when nothing is left.
fn closed<'a>(heading: &'a str, start: usize, mut lines: Vec<&'a str>) -> Option<Section<'a>> {
    while lines.last().is_some_and(|line| pytext::strip(line).is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return None;
    }
    Some(Section {
        heading,
        start,
        end: start + lines.len() - 1,
        lines,
    })
}

/// Splits a document into its sections. A `#` line inside a code fence is not a heading.
pub fn split(text: &str) -> Vec<Section<'_>> {
    let mut out = Vec::new();
    let mut open = None;
    let mut heading = "";
    let mut start = 1;
    let mut lines: Vec<&str> = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        if advance(line, &mut open) == Step::Outside && HEADING_RE.is_match(line) {
            out.extend(closed(heading, start, std::mem::take(&mut lines)));
            heading = pytext::strip(line.trim_start_matches('#'));
            start = index + 1;
        }
        lines.push(line);
    }
    out.extend(closed(heading, start, lines));
    out
}

#[cfg(test)]
mod tests {
    use super::split;

    /// (heading, start, end) of every section.
    fn spans(text: &str) -> Vec<(&str, usize, usize)> {
        split(text)
            .iter()
            .map(|section| (section.heading, section.start, section.end))
            .collect()
    }

    #[test]
    fn a_heading_of_any_level_starts_a_section() {
        assert_eq!(
            spans("# a\nx\n\n## b\ny\n\n# c\n"),
            [("a", 1, 2), ("b", 4, 5), ("c", 7, 7)]
        );
        // Passing example: a `#` without a space is not a heading.
        assert_eq!(spans("# a\n#b\n"), [("a", 1, 2)]);
    }

    #[test]
    fn a_hash_line_inside_a_fence_is_not_a_heading() {
        assert_eq!(spans("# a\n```\n# not\n```\n# b\n"), [("a", 1, 4), ("b", 5, 5)]);
    }

    #[test]
    fn the_lines_before_the_first_heading_are_a_section_without_a_heading() {
        assert_eq!(spans("front\n\n# a\n"), [("", 1, 1), ("a", 3, 3)]);
        // Passing example: only blank lines before the heading make no section.
        assert_eq!(spans("\n\n# a\n"), [("a", 3, 3)]);
        assert_eq!(spans(""), []);
    }

    #[test]
    fn the_body_leaves_out_the_heading_line() {
        let sections = split("front\n# a\nx\n");
        assert_eq!(sections[0].body(), ["front"]);
        assert_eq!(sections[1].body(), ["x"]);
    }
}
