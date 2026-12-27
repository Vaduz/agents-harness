//! The difference between two texts, as the lines removed and the lines added.
//!
//! The edits `harness config` makes replace, add or remove a few lines, so the difference is shown line by line without context: a
//! line that only the old text has is `-`, a line that only the new text has is `+`, each with its line number in that text.

/// One changed line.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    /// `-` for a line only the old text has, `+` for a line only the new text has.
    pub mark: char,
    /// The line number (from 1) in the text the line is in.
    pub number: usize,
    pub text: String,
}

/// The changed lines between `old` and `new`, in the order of the texts. Empty when they are the same.
pub fn lines(old: &str, new: &str) -> Vec<Line> {
    let (old_lines, new_lines): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
    let (rows, cols) = (old_lines.len(), new_lines.len());
    // The length of the longest common run of lines, from the end.
    let mut common = vec![vec![0_u32; cols + 1]; rows + 1];
    for i in (0..rows).rev() {
        for j in (0..cols).rev() {
            common[i][j] = if old_lines[i] == new_lines[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < rows || j < cols {
        if i < rows && j < cols && old_lines[i] == new_lines[j] {
            i += 1;
            j += 1;
        } else if i < rows && (j == cols || common[i + 1][j] >= common[i][j + 1]) {
            out.push(Line {
                mark: '-',
                number: i + 1,
                text: old_lines[i].to_string(),
            });
            i += 1;
        } else {
            out.push(Line {
                mark: '+',
                number: j + 1,
                text: new_lines[j].to_string(),
            });
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(old: &str, new: &str) -> Vec<String> {
        lines(old, new)
            .iter()
            .map(|line| format!("{}{} {}", line.mark, line.number, line.text))
            .collect()
    }

    #[test]
    fn the_same_text_has_no_difference_and_a_changed_line_is_a_pair() {
        assert!(shown("a\nb\n", "a\nb\n").is_empty());
        assert_eq!(shown("a\nb\nc\n", "a\nB\nc\n"), ["-2 b", "+2 B"]);
    }

    #[test]
    fn an_added_line_and_a_removed_line_are_one_each() {
        assert_eq!(shown("a\nc\n", "a\nb\nc\n"), ["+2 b"]);
        assert_eq!(shown("a\nb\nc\n", "a\nc\n"), ["-2 b"]);
        // Two separate edits keep the numbers of their own texts.
        assert_eq!(shown("a\nb\nc\nd\ne\n", "a\nB\nc\nd\ne\nf\n"), ["-2 b", "+2 B", "+6 f"]);
    }
}
