//! `restart` while tmux does not answer one of its questions: nothing is ended, and nothing is said to be absent.

use std::thread::sleep;
use std::time::Duration;

use super::support::*;
use crate::common::silent_tmux::{LOST, answer_lost};

#[test]
fn a_restart_does_nothing_while_tmux_does_not_answer() {
    let Some(fleet) = Fleet::new(
        "silent-restart",
        "tree#1",
        "[launch]\nworker_flags = \"--model w-model\"\n",
        true,
    ) else {
        return;
    };
    let worker = fleet.clone_of("tree#12");
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    // A pane that was opened with the agent's line: a restart of it is refused when its start command is read.
    let start = "sh -c 'AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=w-1 claude --model m; exec sh'";
    let pane = fleet.server.pane_started_with("w", &worker, start);
    wait_started(&here(&worker));
    for call in [
        format!("display-message -p -t {pane} #{{session_name}}"),
        "#{pane_start_command}".to_string(),
    ] {
        answer_lost(&fleet.server.bindir, &call);
        let (code, out) = fleet.ask_org(&format!("--pane {pane} --resume"));
        assert_eq!(code, 1, "{call}: {out}");
        assert!(out.contains(LOST) && !out.contains("が無い"), "{call}: {out}");
    }
    // Longer than the delay of a sequence that had been handed over.
    sleep(Duration::from_secs(4));
    assert_eq!(starts(&log_rows(&here(&worker))).len(), 1);
}
