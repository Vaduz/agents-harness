//! Ending the pane of the agent that ran `harness stop`: the tmux server does it after this process has returned (→ docs/decisions/restart.md#harness-stop-はエージェントを穏やかに終わらせてから-tmux-のセッションを閉じる).
//!
//! The agent is the parent of this process, so it cannot be ended while this process waits for it, and this process ends together with it. As `restart` does, the ending is handed to the tmux server as commands that it runs later
//! (`run-shell -b -d <seconds> -C`), each one a call that returns once the server has queued it. The first key is delayed so that the result of this command is written to the conversation record first (`restart` lost it when
//! the delay was short). The last command closes the session whether or not the agent has ended: nothing is left that could report a cut-off, and the other agents have ended by then.

use crate::pyshlex;

use super::end::timeline;

/// Seconds before the first key, between a key and the retry, and before the session is closed. The retries are at 3 + 3 and 3 + 6 seconds, and the close is after the last of them. Measured: the Organizer's pane ended by the first keys, and the session was closed at the end of the wait.
pub const FIRST: f64 = 3.0;
pub const RETRY_GAP: f64 = 3.0;
pub const RETRIES: u32 = 2;
pub const CLOSE: f64 = 12.0;

/// One command to queue in the tmux server: the delay in seconds and the tmux command it runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub delay: f64,
    pub command: String,
}

/// The commands that end the agent `agent` of `pane` and then close the session `session`, in the order of their delays.
pub fn sequence(pane: &str, agent: &str, session: &str) -> Vec<Queued> {
    let mut out: Vec<Queued> = timeline(agent, FIRST, RETRY_GAP, RETRIES)
        .into_iter()
        .map(|(delay, key)| Queued {
            delay,
            command: format!("send-keys -t {pane} {key}"),
        })
        .collect();
    out.push(Queued {
        delay: CLOSE,
        command: format!("kill-session -t {}", pyshlex::quote(&format!("={session}"))),
    });
    out.sort_by(|a, b| a.delay.total_cmp(&b.delay));
    out
}

/// The argument vector that hands one queued command to the tmux server (`command[0]` is `tmux`, the form `Tmux::send` takes). `#` is doubled, since `run-shell` expands what it is given as a tmux format.
pub fn hand_over(pane: &str, queued: &Queued) -> Vec<String> {
    [
        "tmux",
        "run-shell",
        "-b",
        "-d",
        &format!("{:.1}", queued.delay),
        "-C",
        "-t",
        pane,
        &queued.command.replace('#', "##"),
    ]
    .iter()
    .map(ToString::to_string)
    .collect()
}

#[cfg(test)]
mod tests;
