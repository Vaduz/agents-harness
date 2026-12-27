//! How much of a command's output the dashboard shows: at most `MAX_OUTPUT_LINES` lines of one command become events, and the rest are only counted.
//!
//! This is the dashboard's policy and not the runner's, so it is here and not in `process`: the events are appended to a file and the watcher runs for days, so a runaway command must not go
//! into it whole. Everything that turns a streamed child's lines into events counts them with one `OutputTally` (the build and install steps, `<cli> update`, and the quota session's send).

/// The cap on how many lines of one command's output become events.
pub const MAX_OUTPUT_LINES: usize = 200;

/// How many lines have become events, and how many were left out past `MAX_OUTPUT_LINES`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutputTally {
    pub shown: usize,
    pub dropped: usize,
}

impl OutputTally {
    /// Counts one more line and says whether it is to be shown.
    pub fn admit(&mut self) -> bool {
        if self.shown >= MAX_OUTPUT_LINES {
            self.dropped += 1;
            return false;
        }
        self.shown += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_up_to_the_cap_are_shown_and_the_rest_are_counted() {
        // Passing example: the line at the cap is shown. Failing example: the one after it is not, and only the count moves.
        let mut tally = OutputTally::default();
        assert!((0..MAX_OUTPUT_LINES).all(|_| tally.admit()));
        assert_eq!((tally.shown, tally.dropped), (MAX_OUTPUT_LINES, 0));
        assert!(!tally.admit());
        assert_eq!((tally.shown, tally.dropped), (MAX_OUTPUT_LINES, 1));
    }
}
