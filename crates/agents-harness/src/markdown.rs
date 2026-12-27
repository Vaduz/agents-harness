//! How Markdown code fences and heading lines are read. The one definition that the document checks, the term list, the
//! command-form check and the rewrite of delivered documents all read, so that they give the same answer for the same
//! text. Pure: no read of the machine.

use std::sync::LazyLock;

use regex::Regex;

use crate::pytext;

/// An opening or closing line of a code fence: any indent, then 3 or more backticks or `~`. The indent is not limited to 3
/// spaces: the readers do not track containers (a list item, a block quote), and a fence inside a nested list item starts 4 or
/// more spaces from the line start. Reading such a line as a fence errs toward "code", the safe side for the checks. The known
/// limit: a top-level indented code block whose line is a fence mark is read as an opener.
pub static FENCE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?s)^{}*(`{{3,}}|~{{3,}})(.*)$", pytext::SPACE)).unwrap());

/// A heading line: 1 to 6 `#` and a whitespace. The whitespace is Python's set (`pytext::SPACE`), which Rust's `\s` does not
/// equal on `\x1c` to `\x1f`.
pub static HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^(#{{1,6}}){}", pytext::SPACE)).unwrap());

/// The fence that is open: its mark character and the length of its opening mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Open {
    mark: char,
    len: usize,
}

/// Where a line stands against the fences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The line opens a fence.
    Opened,
    /// The line closes the open fence.
    Closed,
    /// The line is inside an open fence (and does not close it).
    Inside,
    /// The line is outside fences.
    Outside,
}

/// Reads one line against the open fence and updates `open`. A fence is closed only by a line of the same mark character, at
/// least as long as the opening mark, with nothing but whitespace after the marks (so ```` ```rust ```` inside a ``` fence
/// does not close it). A line of the other mark inside a fence is text.
pub fn advance(line: &str, open: &mut Option<Open>) -> Step {
    let found = FENCE_RE.captures(line);
    let marks = found.as_ref().map(|found| {
        (
            found[1].chars().next().unwrap_or('`'),
            found[1].chars().count(),
            found[2].to_string(),
        )
    });
    match (*open, marks) {
        (Some(current), Some((mark, len, rest)))
            if mark == current.mark && len >= current.len && pytext::strip(&rest).is_empty() =>
        {
            *open = None;
            Step::Closed
        }
        (Some(_), _) => Step::Inside,
        (None, Some((mark, len, _))) => {
            *open = Some(Open { mark, len });
            Step::Opened
        }
        (None, None) => Step::Outside,
    }
}

/// Tracks the opening and closing of fences (`advance`). True if the line starts with a fence mark (an opening line, a closing
/// line, or a line of marks that does not close).
pub fn fence_step(line: &str, open: &mut Option<Open>) -> bool {
    advance(line, open);
    FENCE_RE.is_match(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each row is (name, lines, the step of every line). The rows come in pairs: what closes a fence and what does not.
    #[test]
    fn advance_follows_the_marks_of_a_fence() {
        use Step::{Closed, Inside, Opened, Outside};
        let rows: [(&str, &[&str], &[Step]); 11] = [
            (
                "backticks open and close",
                &["```", "x", "```", "y"],
                &[Opened, Inside, Closed, Outside],
            ),
            ("tildes open and close", &["~~~", "x", "~~~"], &[Opened, Inside, Closed]),
            (
                "4 opens, 3 does not close",
                &["````", "```", "x", "````"],
                &[Opened, Inside, Inside, Closed],
            ),
            ("4 opens, 5 closes", &["````", "x", "`````"], &[Opened, Inside, Closed]),
            (
                "tilde inside backticks is text",
                &["```", "~~~", "# H", "```"],
                &[Opened, Inside, Inside, Closed],
            ),
            (
                "backticks inside tildes is text",
                &["~~~", "```", "~~~"],
                &[Opened, Inside, Closed],
            ),
            (
                "an info string does not close",
                &["```", "```rust", "x", "```"],
                &[Opened, Inside, Inside, Closed],
            ),
            (
                "an info string opens",
                &["```rust", "x", "```"],
                &[Opened, Inside, Closed],
            ),
            (
                "trailing spaces still close",
                &["```", "x", "```  "],
                &[Opened, Inside, Closed],
            ),
            (
                "an indented fence is a fence",
                &["    ```", "x", "    ```"],
                &[Opened, Inside, Closed],
            ),
            ("2 marks are not a fence", &["``", "x"], &[Outside, Outside]),
        ];
        for (name, lines, want) in rows {
            let mut open = None;
            let got: Vec<Step> = lines.iter().map(|line| advance(line, &mut open)).collect();
            assert_eq!(got, want, "{name}");
        }
    }

    /// `fence_step` is true for every line that starts with a fence mark, including one that does not close the fence.
    #[test]
    fn fence_step_is_true_for_lines_that_start_with_marks() {
        let mut open = None;
        let got: Vec<bool> = ["```", "~~~", "```rust", "text", "```"]
            .iter()
            .map(|line| fence_step(line, &mut open))
            .collect();
        assert_eq!(got, [true, true, true, false, true]);
        assert_eq!(open, None);
    }

    /// The heading pattern: a space after the `#`s, at most 6.
    #[test]
    fn heading_needs_a_space_and_at_most_six_marks() {
        for line in ["# a", "###### a", "#\ta", "# "] {
            assert!(HEADING_RE.is_match(line), "{line:?}");
        }
        for line in ["#a", "####### a", " # a", ""] {
            assert!(!HEADING_RE.is_match(line), "{line:?}");
        }
    }
}
