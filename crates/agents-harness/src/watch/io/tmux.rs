//! Talking to tmux for reading. The decisions all live in `watch::core::tmux_panes`; this only runs the command.
//!
//! **tmux not being there is an ordinary situation.** Most people run the watcher in a plain terminal, so no server returns an empty list without a word. A tmux that does not answer leaves the list read last as
//! it was (`TmuxReader::unanswered` says so). After either it stops asking for a while (`FAILURE_QUIET`):
//! retrying every second would start a process a second, forever, on a machine that has no tmux at all. The watcher does not have to be inside tmux itself: `-t %3` names a pane by id, and `list-panes -a`
//! reaches the default server of the same user, so `$TMUX` is not needed. This is the reading half; the restart half is `session_actions`.

#[cfg(test)]
use std::path::Path;
use std::time::{Duration, Instant};

use crate::pane_listing;
use crate::process::tmux::{Tmux, Unanswered, WATCH_SECONDS};
use crate::watch::core::tmux_panes::{TmuxPane, parse_tmux_panes};

/// How long to stay quiet after a failure before asking tmux again.
const FAILURE_QUIET: Duration = Duration::from_secs(60);

/// The user's default server (or the one `TMUX` names), with the wait limit of the dashboard's reads.
pub fn tmux() -> Tmux {
    Tmux::new(WATCH_SECONDS)
}

/// Every pane there is, or None when there is no server.
fn list_panes(tmux: &Tmux) -> Result<Option<Vec<TmuxPane>>, Unanswered> {
    let stdout = tmux.ask(&["list-panes", "-a", "-F", &pane_listing::format()])?;
    Ok(stdout.map(|stdout| parse_tmux_panes(&stdout)))
}

/// One pane as it is now, or None when it is gone. Err when tmux did not say, which is not "gone".
pub fn pane_now(tmux: &Tmux, pane_id: &str) -> Result<Option<TmuxPane>, Unanswered> {
    let Some(stdout) = tmux.ask(&["display-message", "-p", "-t", pane_id, &pane_listing::format()])? else {
        return Ok(None);
    };
    // `display-message` ends with 0 even when the pane does not exist, and prints empty fields; a pane is real only when the id read back is the one asked for.
    Ok(parse_tmux_panes(&stdout)
        .into_iter()
        .next()
        .filter(|pane| pane.id == pane_id))
}

/// Reads the pane list, and remembers a failure. A tmux that did not answer leaves the list as it was.
#[derive(Debug)]
pub struct TmuxReader {
    tmux: Tmux,
    quiet_until: Option<Instant>,
    last: Vec<TmuxPane>,
    unanswered: Option<Unanswered>,
    asks_each_time: bool,
}

impl TmuxReader {
    pub fn new() -> TmuxReader {
        TmuxReader::of(tmux())
    }

    /// A reader of the given server.
    pub fn of(tmux: Tmux) -> TmuxReader {
        TmuxReader {
            tmux,
            quiet_until: None,
            last: Vec::new(),
            unanswered: None,
            asks_each_time: false,
        }
    }

    /// Without the quiet time after a tmux that did not answer: for a command, which waits longer and has nothing else to do.
    pub fn asking_each_time(mut self) -> TmuxReader {
        self.asks_each_time = true;
        self
    }

    /// Every pane there is: none when there is no server, and the list read last when tmux did not answer (`unanswered` says so).
    pub fn panes(&mut self) -> Vec<TmuxPane> {
        if self.quiet_until.is_some_and(|until| Instant::now() < until) {
            return self.last.clone();
        }
        let quiet = Some(Instant::now() + FAILURE_QUIET);
        match list_panes(&self.tmux) {
            Ok(Some(panes)) => {
                (self.quiet_until, self.unanswered, self.last) = (None, None, panes);
            }
            Ok(None) => {
                (self.quiet_until, self.unanswered, self.last) = (quiet, None, Vec::new());
            }
            Err(unanswered) => {
                self.quiet_until = quiet.filter(|_| !self.asks_each_time);
                self.unanswered = Some(unanswered);
            }
        }
        self.last.clone()
    }

    /// Why the last question about the panes got no answer, None when it got one.
    pub fn unanswered(&self) -> Option<Unanswered> {
        self.unanswered.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_makes_the_reader_quiet_so_a_machine_without_tmux_is_not_asked_every_second() {
        // A server that cannot answer (no such socket): the first call fails and starts the quiet time, and the second call does not start the command again.
        let mut reader = TmuxReader::of(tmux().at_socket(Path::new("/nonexistent/agents-harness-test.sock")));
        assert!(reader.panes().is_empty());
        let until = reader.quiet_until.expect("a quiet time after a failure");
        assert!(reader.panes().is_empty());
        assert_eq!(reader.quiet_until, Some(until), "the second call asked tmux again");
        // Failing example: once the quiet time has passed the reader asks again, and a new failure starts a new quiet time (it does not stay quiet forever on its own).
        reader.quiet_until = Some(Instant::now() - Duration::from_secs(1));
        assert!(reader.panes().is_empty());
        assert!(reader.quiet_until.is_some_and(|new| new > until));
    }

    #[test]
    fn a_pane_that_does_not_exist_is_none_and_a_server_that_is_not_there_refuses_a_command() {
        let tmux = tmux().at_socket(Path::new("/nonexistent/agents-harness-test.sock"));
        assert_eq!(pane_now(&tmux, "%999999"), Ok(None));
        assert!(tmux.send(&["tmux".to_string(), "list-sessions".to_string()]).is_err());
    }
}
