//! Ending the agents of a session gently: the keys sent to each agent, the wait for it to end, and the cut-off (→ docs/decisions/restart.md#harness-stop-はエージェントを穏やかに終わらせてから-tmux-のセッションを閉じる).
//!
//! The keys are the same for Claude and Codex: `Escape` (it interrupts a running turn and cancels a permission prompt), then three `Ctrl-C` (the first clears an unsent input, the next ones quit; Codex quits at the first
//! one on an empty input, and the rest reach the shell). `/exit` is not typed: it is joined to an unsent input and sent as a message (measured with Claude Code 2.1.319: `partial text` + `/exit` was sent as one prompt). Both agents
//! print their own line for resuming the conversation when they quit, and the conversation record is written as the turns go, so a conversation ended this way continues with `--resume`.
//! A Claude agent with work in the background asks to confirm the exit, and its default answer (Enter) is to stop that work and exit, so Claude is sent `Enter` while it is still there. A Codex agent whose `Ctrl-C` opened
//! its "Task is still running" menu (its default answer, Enter, cancels the task and stays) is sent `Escape` and `Ctrl-C` again.

use std::time::Duration;

use crate::launch::CODEX;

/// How long the agents are given to end before the rest are left as they are, in seconds. Measured: an idle Claude ends in 0.5 s, one that asks to confirm in 3.4 s, a Codex in under 2 s.
pub const CUTOFF: f64 = 30.0;

/// The seconds between `Escape` and the first `Ctrl-C`, between the `Ctrl-C`, and between two looks at whether the agents are still there.
pub const AFTER_ESCAPE: f64 = 0.5;
pub const BETWEEN_CTRL_C: f64 = 0.3;
pub const POLL: f64 = 1.0;

/// The number of looks between two retries: an `Enter` for Claude, `Escape` and `Ctrl-C` for Codex.
const RETRY_EVERY: u32 = 2;

/// An agent to end: its pane, its name, and the pid of the pane's shell (the agent is gone when no agent is below the shell any more).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub pane: String,
    pub agent: &'static str,
    pub shell: i64,
}

/// What the ending needs from outside: a key sent to a pane (Err is why tmux refused), whether the agent is still there, and a wait. A test replaces all three.
pub struct Io<'a> {
    pub send: &'a dyn Fn(&str, &str) -> Result<(), String>,
    pub alive: &'a dyn Fn(&Target) -> bool,
    pub wait: &'a dyn Fn(Duration),
}

/// The keys of the first attempt, as (key, seconds to wait after it).
fn first_keys() -> Vec<(&'static str, f64)> {
    vec![
        ("Escape", AFTER_ESCAPE),
        ("C-c", BETWEEN_CTRL_C),
        ("C-c", BETWEEN_CTRL_C),
        ("C-c", BETWEEN_CTRL_C),
    ]
}

/// The keys of one retry for `agent`, as (key, seconds to wait after it): `Enter` for Claude (the default answer of its confirmation, harmless on an empty input), `Escape` and `Ctrl-C` for Codex.
pub fn retry_keys(agent: &str) -> Vec<(&'static str, f64)> {
    if agent == CODEX {
        vec![("Escape", AFTER_ESCAPE), ("C-c", BETWEEN_CTRL_C)]
    } else {
        vec![("Enter", 0.0)]
    }
}

/// The keys of the plan for a pane that the tmux server ends after the caller has returned (`own::sequence`), as (seconds from the start, key): the first attempt from `start`, then a retry (`retry_keys`) `retry_gap` seconds after
/// each of the previous ones, `retries` times. It is kept here so that both ways of ending use the same keys.
pub fn timeline(agent: &str, start: f64, retry_gap: f64, retries: u32) -> Vec<(f64, &'static str)> {
    let mut out = Vec::new();
    let mut at = start;
    for (key, wait) in first_keys() {
        out.push((at, key));
        at += wait;
    }
    for round in 0..retries {
        let mut at = start + retry_gap * f64::from(round + 1);
        for (key, wait) in retry_keys(agent) {
            out.push((at, key));
            at += wait;
        }
    }
    out
}

/// Sends the keys, one by one, to every target in `targets` that is still there, waiting after each. A pane that tmux refuses is looked at again by `alive`, so a pane that is gone counts as ended.
fn send_all(io: &Io, targets: &[Target], keys: &[(&'static str, f64)]) -> f64 {
    let mut waited = 0.0;
    if targets.is_empty() {
        return waited;
    }
    for (key, wait) in keys {
        for target in targets {
            let _ = (io.send)(&target.pane, key);
        }
        if *wait > 0.0 {
            (io.wait)(Duration::from_secs_f64(*wait));
            waited += wait;
        }
    }
    waited
}

/// Ends `targets` and gives the ones that are still there after `cutoff` seconds. The first attempt goes to all of them at once, then every `POLL` seconds the ones still there are looked at and retried (`retry_keys`).
/// Nothing is killed: what is left is the caller's to report.
pub fn end_all(io: &Io, targets: &[Target], cutoff: f64) -> Vec<Target> {
    let mut waited = send_all(io, targets, &first_keys());
    let mut looks = 0_u32;
    loop {
        let left: Vec<Target> = targets.iter().filter(|target| (io.alive)(target)).cloned().collect();
        if left.is_empty() || waited >= cutoff {
            return left;
        }
        (io.wait)(Duration::from_secs_f64(POLL));
        waited += POLL;
        looks += 1;
        if looks.is_multiple_of(RETRY_EVERY) {
            let again = |agent_is_codex: bool| -> Vec<Target> {
                left.iter()
                    .filter(|target| (target.agent == CODEX) == agent_is_codex)
                    .cloned()
                    .collect()
            };
            waited +=
                send_all(io, &again(false), &retry_keys("claude")).max(send_all(io, &again(true), &retry_keys(CODEX)));
        }
    }
}

#[cfg(test)]
mod tests;
