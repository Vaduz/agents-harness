//! The building every path that restarts a pane goes through (→ docs/decisions/restart.md#呼び手の確認と計画の組み立ては-1-か所に置く): the flags of the new agent and the tmux sequence with the record in it.
//! The paths are the own pane (`own`), another pane an Organizer restarts (`other::plan`) and the dashboard's and the watch's (`watch::cli::session_actions`). Each decides who is restarted, which basis the flags have, what the
//! conversation id is and what it says to the user; this module only builds, in the order the paths take the steps, and reads no clock (the paths pass the times they got).

use std::path::Path;

use super::record;
use crate::launch_flags::{Build, FlagSet, flags_for};
use crate::launch_line::agent_args;

/// The flags of the new agent from the argv of the running one (`argv`) and what `build` says (the basis, the role, the clones). The reason to stop is the one `flags_for` gives.
pub(crate) fn flags(argv: &[String], build: &Build) -> Result<FlagSet, String> {
    flags_for(&agent_args(argv, build.agent), build)
}

/// The side that asked for the restart of another pane, for the record (`by_pane`, `by_role`, `by_session`). The own pane has none.
pub(crate) struct By<'a> {
    pub pane: &'a str,
    pub role: &'a str,
    pub session: &'a str,
}

/// What the sequence handed to tmux says: which pane (`pane`, restarted in `root`) types which `line`, and the record left on the pane. `requested` and `requested_boot` are the two clocks the path read; `pane_start` is the
/// command the pane was started with (`Tmux::pane_start_command`), which `record::tmux_args` refuses when it launches the agent.
pub(crate) struct Sequence<'a> {
    pub pane: &'a str,
    pub root: &'a Path,
    pub line: &'a str,
    pub mode: &'a str,
    pub previous: &'a str,
    pub pid: i64,
    pub role: &'a str,
    pub delay: i64,
    pub requested: i64,
    pub requested_boot: f64,
    pub by: Option<By<'a>>,
    pub pane_start: Option<&'a str>,
}

impl Sequence<'_> {
    /// The tmux command: the record (`record::Record`) written to the pane, and the pane respawned in `root` with the line typed. The reason to stop is the one `record::tmux_args` gives.
    pub(crate) fn command(&self) -> Result<Vec<String>, String> {
        let value = record::Record {
            mode: self.mode.to_string(),
            requested: self.requested,
            delay: self.delay,
            previous: self.previous.to_string(),
            pid: self.pid,
            root: self.root.display().to_string(),
            role: self.role.to_string(),
            requested_boot: self.requested_boot,
            by_pane: self.by.as_ref().map(|by| by.pane.to_string()),
            by_role: self.by.as_ref().map(|by| by.role.to_string()),
            by_session: self.by.as_ref().map(|by| by.session.to_string()),
        }
        .value();
        record::tmux_args(self.pane, self.root, self.line, &value, self.delay, self.pane_start)
    }
}
