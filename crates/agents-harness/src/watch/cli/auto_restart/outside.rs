//! What the restart pass reads or does outside this process: the sessions, the pane's screen, the argv, the restart itself. They are function pointers so that a test can replace them with fixed answers; no pass
//! has to start tmux to be tested.

use crate::clock::now_ms;
use crate::process::tmux::Unanswered;
use crate::watch::cli::session_actions::{BY_WATCH, Outcome, restart_session_by};
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::processes::proc_cmdline;
use crate::watch::io::sessions::SessionsReader;
use crate::watch::io::tmux::tmux;

#[derive(Clone, Copy)]
pub struct Outside {
    /// Reads the sessions again just before one is restarted.
    pub read: fn() -> Result<Vec<AgentSessionRow>, Unanswered>,
    /// The pane's screen with its escape sequences, or None when it cannot be read.
    pub screen: fn(&str) -> Option<String>,
    /// The command the pane was started with (`#{pane_start_command}`); None when the pane has none, Err when tmux did not say.
    pub start_command: fn(&str) -> Result<Option<String>, Unanswered>,
    /// The width of the pane in columns, None when unreadable.
    pub width: fn(&str) -> Option<u32>,
    /// The argv of a process; empty when it cannot be read.
    pub argv: fn(u32) -> Vec<String>,
    /// Restarts the session, continuing its conversation.
    pub restart: fn(&AgentSessionRow) -> Outcome,
}

impl Outside {
    pub fn real() -> Outside {
        Outside {
            read: || {
                let mut reader = SessionsReader::from_env();
                let rows = reader.read(now_ms(), std::process::id());
                reader.unanswered().map_or(Ok(rows), Err)
            },
            screen: |pane| tmux().out(&["capture-pane", "-e", "-p", "-t", pane]).ok(),
            start_command: |pane| tmux().pane_start_command(pane),
            width: |pane| tmux().pane_width(pane).ok().flatten(),
            argv: proc_cmdline,
            restart: |row| restart_session_by(row, &tmux(), std::env::var("TMUX_PANE").ok().as_deref(), BY_WATCH),
        }
    }
}
