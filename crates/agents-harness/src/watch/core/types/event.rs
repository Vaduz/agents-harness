//! The vocabulary of the event log: the kind of an event (`Mark`), the colour of a row (`Tone`), and one event (`WatchEvent`).

use serde_json::{Value, json};

named_enum! {
    /// The kind of an event, which decides its glyph and default colour. A line with a mark outside this list is dropped when `watch.jsonl` is read back.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Mark {
        /// Pulled from the remote.
        Change => "change",
        /// An install, build, or restart step.
        Step => "step",
        /// A task started from outside.
        Task => "task",
        /// An agent session appearing or leaving.
        Session => "session",
        Prompt => "prompt",
        Rename => "rename",
        Version => "version",
        Watch => "watch",
        Cmd => "cmd",
        Warn => "warn",
        Error => "error",
        Info => "info",
    }
}

impl Mark {
    /// Every mark.
    pub const ALL: [Mark; 12] = [
        Mark::Change,
        Mark::Step,
        Mark::Task,
        Mark::Session,
        Mark::Prompt,
        Mark::Rename,
        Mark::Version,
        Mark::Watch,
        Mark::Cmd,
        Mark::Warn,
        Mark::Error,
        Mark::Info,
    ];

    /// The mark of a name. None for a name outside the list.
    pub fn parse(name: &str) -> Option<Mark> {
        Mark::ALL.into_iter().find(|mark| mark.as_str() == name)
    }
}

named_enum! {
    /// The colour of a row. A name outside this list read back from `watch.jsonl` becomes "no colour of its own" and the row is kept.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Tone {
        Plain => "plain",
        Dim => "dim",
        Bold => "bold",
        Ok => "ok",
        Warn => "warn",
        Bad => "bad",
        /// Something to act on now (a quota about to run out, a service that is down).
        Crit => "crit",
        Accent => "accent",
    }
}

impl Tone {
    /// Every tone.
    pub const ALL: [Tone; 8] = [
        Tone::Plain,
        Tone::Dim,
        Tone::Bold,
        Tone::Ok,
        Tone::Warn,
        Tone::Bad,
        Tone::Crit,
        Tone::Accent,
    ];

    /// The tone of a name. None for a name outside the list.
    pub fn parse(name: &str) -> Option<Tone> {
        Tone::ALL.into_iter().find(|tone| tone.as_str() == name)
    }
}

/// One event, kept so it can be replayed into the log pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchEvent {
    pub at_ms: i64,
    pub mark: Mark,
    pub text: String,
    /// Overrides the mark's default colour, for rows where the same kind has a good and a bad outcome.
    pub tone: Option<Tone>,
}

impl WatchEvent {
    pub fn to_json(&self) -> Value {
        json!({
            "atMs": self.at_ms,
            "mark": self.mark.as_str(),
            "text": self.text,
            "tone": self.tone.map(Tone::as_str),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_tones_round_trip_by_name() {
        for mark in Mark::ALL {
            assert_eq!(Mark::parse(mark.as_str()), Some(mark));
        }
        for tone in Tone::ALL {
            assert_eq!(Tone::parse(tone.as_str()), Some(tone));
        }
        assert_eq!(Mark::parse("???"), None);
        assert_eq!(Tone::parse("rainbow"), None);
    }
}
