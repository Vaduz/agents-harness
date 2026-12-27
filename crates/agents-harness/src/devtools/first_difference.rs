//! Where two texts, given as lines, first differ: for the subcommands that compare a text with what is generated
//! (`commands-doc`, `help-comments`, `doctor-doc`). Each writes its own sentence around the result.

/// The first line that differs.
pub(super) struct Difference {
    /// Its index, from 0.
    pub(super) at: usize,
    /// The two rows that show what was expected and what is there, each quoted, or saying that there is no such line.
    pub(super) shown: String,
}

/// None when the two are equal.
pub(super) fn first_difference<E: AsRef<str>, A: AsRef<str>>(expected: &[E], actual: &[A]) -> Option<Difference> {
    fn line<T: AsRef<str>>(lines: &[T], at: usize) -> Option<&str> {
        lines.get(at).map(AsRef::as_ref)
    }
    let at = (0..expected.len().max(actual.len())).find(|&i| line(expected, i) != line(actual, i))?;
    let show = |found: Option<&str>| found.map_or("（行が無い）".to_string(), |found| format!("{found:?}"));
    Some(Difference {
        at,
        shown: format!(
            "      期待: {}\n      実際: {}",
            show(line(expected, at)),
            show(line(actual, at))
        ),
    })
}

/// The decision table.
#[cfg(test)]
mod tests {
    use super::*;

    /// Failing examples: a changed line, and a line that only one side has. Passing example: equal lines.
    #[test]
    fn names_the_first_line_that_differs() {
        let found = first_difference(&["a", "b", "c"], &["a", "x", "y"]).expect("differs");
        assert_eq!(found.at, 1);
        assert_eq!(found.shown, "      期待: \"b\"\n      実際: \"x\"");
        let longer = first_difference(&["a"], &["a", ""]).expect("differs");
        assert_eq!(longer.at, 1);
        assert_eq!(longer.shown, "      期待: （行が無い）\n      実際: \"\"");
        assert!(first_difference(&["a", "b"], &["a", "b"]).is_none());
    }
}
