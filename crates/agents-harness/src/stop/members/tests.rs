//! The reasons the state of the agents and clones of a session hold the stop back: failing and passing examples in pairs.

use super::*;
use crate::launch::{CLAUDE, CODEX};

/// The pid of the agent of a pane in these tables: 100 plus the number of the pane (`%1` is 101).
fn pid_of(pane: &str) -> i64 {
    100 + pane.trim_start_matches('%').parse::<i64>().unwrap_or(0)
}

fn member(pane: &str, agent: Option<&'static str>, clone: Option<&str>, own: bool) -> Member {
    Member {
        pane: pane.to_string(),
        window: "w".to_string(),
        shell: 1,
        agent: agent.map(|name| (pid_of(pane), name)),
        clone: clone.map(PathBuf::from),
        own,
    }
}

/// The reasons for `members` where the status of a pane and the git state of a clone are read from the tables.
fn run(members: &[Member], statuses: &[(&str, &str)], clones: &[(&str, &str, usize)]) -> Vec<Reason> {
    let status_of = |pid: i64| {
        statuses
            .iter()
            .find(|(name, _)| pid_of(name) == pid)
            .map(|(_, status)| crate::session_status::Status::from_host(Some(status)))
    };
    let clone_of = |clone: &Path| {
        clones
            .iter()
            .find(|(path, _, _)| Path::new(path) == clone)
            .map(|(_, changes, unpushed)| (changes.to_string(), *unpushed))
            .ok_or_else(|| format!("unreadable {}", clone.display()))
    };
    reasons(members, Path::new("/r"), &status_of, &clone_of)
}

const CLEAN: &[(&str, &str, usize)] = &[("/r", "", 0), ("/r2", "", 0)];

#[test]
fn an_agent_that_is_busy_or_waiting_holds_the_stop_back_and_an_idle_one_does_not() {
    let members = [member("%1", Some(CLAUDE), Some("/r"), false)];
    // (status, number of reasons)
    let rows: &[(&str, usize)] = &[("busy", 1), ("waiting", 1), ("?", 1), ("idle", 0)];
    for (status, count) in rows {
        let got = run(&members, &[("%1", status)], CLEAN);
        assert_eq!(got.len(), *count, "{status}: {got:?}");
    }
    // A Claude agent whose state cannot be read is held back, as `workers remove` does; a Codex agent is not (only its clone is looked at).
    assert_eq!(run(&members, &[], CLEAN).len(), 1);
    assert!(run(&[member("%1", Some(CODEX), Some("/r"), false)], &[], CLEAN).is_empty());
}

#[test]
fn a_clone_with_uncommitted_changes_or_commits_on_no_remote_holds_the_stop_back() {
    let members = [member("%1", Some(CLAUDE), Some("/r2"), false)];
    let idle = [("%1", "idle")];
    // (changes, unpushed, number of reasons)
    let rows: &[(&str, usize, usize)] = &[(" M a\n", 0, 1), ("?? b\n", 0, 1), ("", 2, 1), ("", 0, 0), ("\n", 0, 0)];
    for (changes, unpushed, count) in rows {
        let got = run(&members, &idle, &[("/r", "", 0), ("/r2", changes, *unpushed)]);
        assert_eq!(got.len(), *count, "{changes:?} {unpushed}: {got:?}");
    }
    // A clone whose git cannot be read holds it back too, since it is not confirmed clean.
    assert_eq!(run(&members, &idle, &[("/r", "", 0)]).len(), 1);
}

#[test]
fn the_pane_that_ran_the_command_is_not_looked_at_for_its_state_but_its_clone_is() {
    let own = [member("%0", Some(CLAUDE), Some("/r"), true)];
    // Busy, because it is running the command.
    assert!(run(&own, &[("%0", "busy")], CLEAN).is_empty());
    assert_eq!(run(&own, &[("%0", "busy")], &[("/r", " M a\n", 0)]).len(), 1);
}

#[test]
fn the_organizers_clone_is_looked_at_even_when_no_agent_works_in_it_and_each_clone_once() {
    // Two panes in one Worker clone give one reason; the Organizer's clone (/r) is added without a pane.
    let members = [
        member("%1", Some(CLAUDE), Some("/r2"), false),
        member("%2", None, Some("/r2"), false),
    ];
    let got = run(
        &members,
        &[("%1", "idle")],
        &[("/r", " M a\n", 0), ("/r2", " M b\n", 0)],
    );
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().any(|reason| reason.text.contains("/r2")));
    assert!(
        got.iter()
            .any(|reason| reason.text.contains("/r ") || reason.text.contains("/r\u{20}")),
        "{got:?}"
    );
    // A pane that runs no agent (the watch) is not looked at for a state.
    let watch = [member("%3", None, None, false)];
    assert!(run(&watch, &[("%3", "busy")], CLEAN).is_empty());
}
