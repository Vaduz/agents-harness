//! The state of a live agent session (`busy`, `idle`, `waiting`, `shell`, or not readable) as a type: the one place the words of the host's records become values, and the one place the words are written back.
//! Everything that decides on a session's state (`harness message`, `harness tasks`, the phases, `harness workers`, `harness stop`, the watch) compares these values, never the words
//! (→ docs/decisions/architecture.md#セッションの状態は型で持ちorganizer-のセッションを選ぶ規則は-1-つにする).
//!
//! The words that leave the program (`harness sessions`, `--json`, the dashboard, the texts of the stops) are written by `as_str` and are the words the records have always carried, so a word the harness does not know
//! is kept as read (`Other`) and printed as read. Claude Code and Codex do not promise these words; this type gathers the places that compare them and does not change how they are read.

use std::fmt;

/// What a session is doing, as the record of its host says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// A turn is running.
    Busy,
    /// Waiting for a prompt.
    Idle,
    /// Waiting for an answer to a question or a permission.
    Waiting,
    /// A shell command of the session is running.
    Shell,
    /// The record says nothing: it has no status, or the tail of the transcript says neither busy nor idle. Written `?`.
    Unreadable,
    /// The CLI wrote no record for the process, so the row was built from `ps` alone. Written `no record`; the harness's own word, not a host's.
    NoRecord,
    /// A word the harness does not know, kept as read.
    Other(String),
}

impl Status {
    /// The status the record of the host holds: `None` (no status in the record) is `Unreadable`, a word the harness knows is its value, any other word is kept in `Other`. This is the only place a word of a host's
    /// record becomes a value.
    pub fn from_host(word: Option<&str>) -> Status {
        match word {
            None | Some("?") => Status::Unreadable,
            Some("busy") => Status::Busy,
            Some("idle") => Status::Idle,
            Some("waiting") => Status::Waiting,
            Some("shell") => Status::Shell,
            Some(other) => Status::Other(other.to_string()),
        }
    }

    /// The word of this status, as `harness sessions` and the dashboard print it. This is the only place a value becomes a word.
    pub fn as_str(&self) -> &str {
        match self {
            Status::Busy => "busy",
            Status::Idle => "idle",
            Status::Waiting => "waiting",
            Status::Shell => "shell",
            Status::Unreadable => "?",
            Status::NoRecord => "no record",
            Status::Other(word) => word,
        }
    }

    /// Whether the session is waiting for a prompt. A word the harness does not know is not idle, so whatever waits for idle keeps waiting.
    pub fn is_idle(&self) -> bool {
        matches!(self, Status::Idle)
    }
}

impl fmt::Display for Status {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_of_the_record_becomes_its_value_and_is_written_back_as_it_was_read() {
        // Passing: the words the harness knows, and `?` and no word at all (not readable).
        for (word, status) in [
            (Some("busy"), Status::Busy),
            (Some("idle"), Status::Idle),
            (Some("waiting"), Status::Waiting),
            (Some("shell"), Status::Shell),
            (Some("?"), Status::Unreadable),
            (None, Status::Unreadable),
        ] {
            assert_eq!(Status::from_host(word), status, "{word:?}");
        }
        // Failing: a word the harness does not know is kept, not read as one it knows, and is written back as it was.
        for word in ["thinking", "Idle", "", " idle"] {
            let status = Status::from_host(Some(word));
            assert_eq!(status, Status::Other(word.to_string()), "{word:?}");
            assert_eq!(status.as_str(), word);
            assert!(!status.is_idle(), "{word:?}");
        }
        // The words of the known values are the ones that were read, so what is printed does not change.
        for word in ["busy", "idle", "waiting", "shell", "?"] {
            assert_eq!(Status::from_host(Some(word)).to_string(), word);
        }
    }

    #[test]
    fn only_idle_is_idle() {
        assert!(Status::Idle.is_idle());
        for status in [
            Status::Busy,
            Status::Waiting,
            Status::Shell,
            Status::Unreadable,
            Status::NoRecord,
            Status::Other("idle ".to_string()),
        ] {
            assert!(!status.is_idle(), "{status}");
        }
    }
}
