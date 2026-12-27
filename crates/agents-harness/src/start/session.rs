//! What `start` does with the tmux session of the layout itself: asking whether it is there, and attaching to it.

use std::process::Command;

#[cfg(not(unix))]
use super::tools;
use crate::msg;
use crate::process::tmux::{Tmux, Unanswered};

/// Whether the session `name` is there. Err is the exit code, when tmux did not say; `say` words the reason.
pub(super) fn exists(tmux: &Tmux, name: &str, say: impl FnOnce(Unanswered) -> String) -> Result<bool, i32> {
    if name.is_empty() {
        return Ok(false);
    }
    tmux.has_session(name).map_err(|unanswered| {
        eprintln!("start: {}", say(unanswered));
        1
    })
}

/// Attaches to the session: `switch-client` inside tmux, `attach-session` outside it, replacing this process.
#[cfg(unix)]
pub(super) fn attach(tmux: &Tmux, name: &str) -> i32 {
    use std::os::unix::process::CommandExt;
    let verb = if std::env::var_os("TMUX").is_some_and(|value| !value.is_empty()) {
        "switch-client"
    } else {
        "attach-session"
    };
    let err = Command::new("tmux")
        .args(tmux.server_args())
        .args([verb, "-t", &format!("={name}")])
        .exec();
    eprintln!(
        "{}",
        msg!("start.attach_failed", "tmux に attach できない: {err}", err = err)
    );
    1
}

#[cfg(not(unix))]
pub(super) fn attach(_tmux: &Tmux, _name: &str) -> i32 {
    eprintln!("{}", tools::no_tmuxp());
    1
}
