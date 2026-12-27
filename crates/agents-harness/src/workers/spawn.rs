//! Opening one Worker pane: the tmux commands that create the pane in a window and start the agent in it. `workers add` and `start` both use it.
//!
//! The pane is created with an interactive shell in the clone, and the launch line is typed into it, the same as `restart` (a non-interactive shell does not read the user's rc, so
//! `claude` may not be on PATH, and the `$(cat …)` of the role prompt is evaluated by that shell). `-d` keeps the view on the Organizer's pane. The panes of a window are kept at equal widths
//! (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする).

use std::path::Path;

use super::limits::Placement;
use crate::process::tmux::Tmux;
use crate::worker_panes::OPTION;

/// The layout applied to a window after panes are added or removed (the same as the `layout:` of the seed layout).
pub const LAYOUT: &str = "even-horizontal";

/// Creates the pane at `placement` in the session `session` (a tmux session id), working in `clone`, marks it with `number`, and types `line` into it. Returns the pane id.
pub fn open_pane(
    tmux: &Tmux,
    session: &str,
    placement: &Placement,
    clone: &Path,
    number: u32,
    line: &str,
) -> Result<String, String> {
    let clone_text = clone.display().to_string();
    let pane = match placement {
        Placement::Split { after, .. } => tmux.out(&[
            "split-window",
            "-d",
            "-P",
            "-F",
            "#{pane_id}",
            "-t",
            after,
            "-c",
            &clone_text,
        ])?,
        Placement::NewWindow { name } => tmux.out(&[
            "new-window",
            "-d",
            "-P",
            "-F",
            "#{pane_id}",
            "-t",
            &format!("{session}:"),
            "-n",
            name,
            "-c",
            &clone_text,
        ])?,
    };
    tmux.out(&["set-option", "-p", "-t", &pane, OPTION, &number.to_string()])?;
    tmux.out(&["send-keys", "-t", &pane, "-l", line])?;
    tmux.out(&["send-keys", "-t", &pane, "Enter"])?;
    if let Placement::Split { window, .. } = placement {
        tmux.out(&["select-layout", "-t", window, LAYOUT])?;
    }
    Ok(pane)
}
