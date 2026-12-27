//! The commands that end the pane of the agent that ran `harness stop`, and the form they are handed to the tmux server in.

use super::*;
use crate::launch::{CLAUDE, CODEX};

#[test]
fn the_sequence_ends_the_agent_and_then_closes_the_session_last() {
    let queued = sequence("%3", CLAUDE, "repo");
    let commands: Vec<&str> = queued.iter().map(|item| item.command.as_str()).collect();
    assert_eq!(
        commands,
        [
            "send-keys -t %3 Escape",
            "send-keys -t %3 C-c",
            "send-keys -t %3 C-c",
            "send-keys -t %3 C-c",
            "send-keys -t %3 Enter",
            "send-keys -t %3 Enter",
            "kill-session -t =repo",
        ]
    );
    // The delays never go down, the first is after the result of the command is in the record, and the close is last.
    let delays: Vec<f64> = queued.iter().map(|item| item.delay).collect();
    assert!(delays.windows(2).all(|pair| pair[0] <= pair[1]), "{delays:?}");
    assert!(delays[0] >= 3.0, "{delays:?}");
    assert_eq!(*delays.last().unwrap(), CLOSE);
    assert!(delays[delays.len() - 2] < CLOSE);
}

#[test]
fn a_codex_pane_is_retried_with_escape_and_ctrl_c() {
    let commands: Vec<String> = sequence("%3", CODEX, "repo")
        .into_iter()
        .map(|item| item.command)
        .collect();
    assert!(
        !commands.iter().any(|command| command.ends_with("Enter")),
        "{commands:?}"
    );
    assert_eq!(
        commands.iter().filter(|command| command.ends_with("Escape")).count(),
        3,
        "{commands:?}"
    );
}

#[test]
fn one_queued_command_is_handed_over_as_a_delayed_run_shell_of_tmux_commands() {
    let queued = Queued {
        delay: 3.0,
        command: "send-keys -t %3 Escape".to_string(),
    };
    assert_eq!(
        hand_over("%3", &queued),
        [
            "tmux",
            "run-shell",
            "-b",
            "-d",
            "3.0",
            "-C",
            "-t",
            "%3",
            "send-keys -t %3 Escape"
        ]
    );
    // A `#` in a session name would be read as a tmux format by run-shell, so it is doubled.
    let close = sequence("%3", CLAUDE, "a#b").pop().unwrap();
    assert_eq!(hand_over("%3", &close).last().unwrap(), "kill-session -t '=a##b'");
}
