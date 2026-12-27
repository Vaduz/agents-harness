//! T16 Whether the socket in `TMUX` reaches the tmux server that started the session.

use super::support::*;
use crate::common::tmux::Tmux;
use crate::common::*;
use std::path::Path;

/// `doctor --json` in a clone, with `TMUX` as given (None: not set). PATH has tmux, which T16 asks.
fn rows_with(root: &Path, tmux_env: Option<&str>) -> Rows {
    rows_as(root, tmux_env, None)
}

/// `rows_with` as the session of the role `role` (`AGENT_ROLE`; None: no role).
fn rows_as(root: &Path, tmux_env: Option<&str>, role: Option<&str>) -> Rows {
    let mut env = vec![
        ("HOME", root.display().to_string()),
        ("PATH", format!("{}:/usr/bin:/bin", bare_path(root))),
    ];
    if let Some(value) = tmux_env {
        env.push(("TMUX", value.to_string()));
    }
    if let Some(role) = role {
        env.push(("AGENT_ROLE", role.to_string()));
    }
    let rows = rows_of(&run_isolated(root, &["doctor", "--json", "--local"], &env));
    assert_t03_passes(&rows);
    rows
}

fn remediation(rows: &Rows) -> String {
    rows["T16"]["remediation"].as_str().unwrap_or("").to_string()
}

#[test]
fn a_different_server_and_a_lost_one_are_a_note_and_the_same_server_is_silent() {
    let scratch = Scratch::new("doctor-t16");
    let root = git_tree(&scratch, &[("README.md", "# probe\n")]);
    let sockets = scratch.path.join("sockets");
    std::fs::create_dir_all(&sockets).unwrap();
    let (first, second) = (sockets.join("first"), sockets.join("second"));
    let Some(started_by) = Tmux::start(&scratch.path, Some(&first)) else {
        return;
    };
    let Some(other) = Tmux::start(&scratch.path, Some(&second)) else {
        return;
    };
    assert_ne!(started_by.pid, other.pid);
    let env_of = |socket: &Path, pid: &str| format!("{},{pid},0", socket.display());

    // Passing example: the socket reaches the server that started the session.
    let rows = rows_with(&root, Some(&env_of(&first, &started_by.pid)));
    assert_eq!(cells(&rows, "T16"), ["pass", "pass", "pass"]);
    assert_eq!(state(&rows, "T16"), "implemented");
    assert_eq!(remediation(&rows), "");

    // Failing example: the socket reaches another server. Both pids and the socket that reaches the server that started the session are named, and
    // the item stays a pass (a fact about the machine's servers, not a defect of the clone).
    let rows = rows_with(&root, Some(&env_of(&second, &started_by.pid)));
    assert_eq!(cells(&rows, "T16"), ["pass", "pass", "pass"]);
    let note = remediation(&rows);
    for want in [
        started_by.pid.as_str(),
        other.pid.as_str(),
        &first.display().to_string(),
    ] {
        assert!(note.contains(want), "{want}: {note}");
    }
    assert!(!note.contains("USR1") && !note.contains("Organizer"), "{note}");
    // Only a Worker is sent to the Organizer.
    let as_worker = remediation(&rows_as(&root, Some(&env_of(&second, &started_by.pid)), Some("worker")));
    assert!(as_worker.ends_with("。必要なら Organizer に頼む"), "{as_worker}");
    let as_organizer = remediation(&rows_as(
        &root,
        Some(&env_of(&second, &started_by.pid)),
        Some("organizer"),
    ));
    assert!(!as_organizer.contains("Organizer"), "{as_organizer}");
    assert_eq!(evidence(&rows, "T16")["reached"], other.pid.as_str());

    // Failing example: the socket of the server that started the session is gone while the server runs. The socket it was moved to is named.
    let moved = sockets.join("moved");
    std::fs::rename(&first, &moved).unwrap();
    let rows = rows_with(&root, Some(&env_of(&first, &started_by.pid)));
    assert_eq!(cells(&rows, "T16"), ["pass", "pass", "pass"]);
    let note = remediation(&rows);
    for want in [
        "どのサーバにも届かない",
        started_by.pid.as_str(),
        &moved.display().to_string(),
    ] {
        assert!(note.contains(want), "{want}: {note}");
    }
    assert_eq!(evidence(&rows, "T16")["reached"], "gone");

    // Passing examples: the socket is gone and the server that wrote `TMUX` is not running (nothing to point at); `TMUX` is not set (skipped).
    let rows = rows_with(&root, Some(&env_of(&first, "2147483000")));
    assert_eq!(remediation(&rows), "");
    let rows = rows_with(&root, None);
    assert_eq!(state(&rows, "T16"), "skipped");
}
