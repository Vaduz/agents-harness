//! Decision table of what a case must not leave behind of a pane of its throwaway tmux server (`common::watchdog`). An executable of its own: a process started by one case can hold the file another one has just written, so the cases
//! here are not mixed with a case that writes an executable and runs it (`tests/scratch_leftovers.rs`).

mod agent_world;
mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;

use agent_world::{World, wait_until};
use common::Scratch;
use common::watchdog::{Mocks, RESIDUE_WAIT, note_panes, watch};

/// A mock whose handler for SIGHUP does not return, the shape of the one that was left running.
const LOOPS_ON_HUP: &str = "trap 'while :; do sleep 0.1; done' HUP";
/// A mock that only SIGKILL ends.
const IGNORES_HUP_AND_TERM: &str = "trap '' HUP TERM";

/// The mock: sets the trap it is given, writes its pid, and waits.
const STUBBORN_MOCK: &str = "eval \"$2\"\necho $$ > \"$1.tmp\"; mv \"$1.tmp\" \"$1\"\nwhile :; do sleep 0.1; done\n";

/// tmux on the socket `sock` alone, with nothing of the user's environment. Returns the standard output.
fn tmux(sock: &Path, args: &[&str]) -> String {
    let done = Command::new("tmux")
        .arg("-S")
        .arg(sock)
        .args(["-f", "/dev/null"])
        .args(args)
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/sh")
        .stdin(Stdio::null())
        .output()
        .expect("tmux");
    assert!(done.status.success(), "tmux {args:?}: {}", common::text(&done.stderr));
    common::text(&done.stdout)
}

/// The arguments of tmux that open a pane holding a mock with `trap`, as the tables do: under a `sh` that leads the session and ends on SIGHUP itself.
fn pane_command(dir: &Path, name: &str, trap: &str) -> String {
    let script = dir.join("stubborn.sh");
    fs::write(&script, STUBBORN_MOCK).unwrap();
    format!(
        "bash '{}' '{}' '{}'; sleep 100000",
        script.display(),
        dir.join(name).display(),
        trap.replace('\'', "'\\''")
    )
}

/// The pid that the mock `name` wrote, once it has set its trap.
fn mock_pid(dir: &Path, name: &str) -> u32 {
    let file = dir.join(name);
    assert!(wait_until(|| file.exists()), "the mock {name} does not start");
    fs::read_to_string(&file).unwrap().trim().parse().expect("pid")
}

/// Starts a server on `<dir>/sock` with one pane holding a mock with `trap`, and returns the mock's pid.
fn server_with_mock(dir: &Path, name: &str, trap: &str) -> u32 {
    let command = pane_command(dir, name, trap);
    tmux(
        &dir.join("sock"),
        &["new-session", "-d", "-s", "s", "sh", "-c", &command],
    );
    mock_pid(dir, name)
}

/// Whether the process is there and has not ended (a zombie has).
fn running(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z "))
}

fn have_tmux() -> bool {
    let there = Command::new("tmux").arg("-V").output().is_ok();
    if !there {
        eprintln!("no tmux, so the pairs of what a pane leaves behind are not run");
    }
    there
}

#[test]
fn kill_server_alone_leaves_a_mock_that_does_not_end_on_sighup() {
    if !have_tmux() {
        return;
    }
    let scratch = Scratch::new("leftovers-plain");
    let sock = scratch.path.join("sock");
    // The watchdog is there to end the mock afterwards, also when this case fails on the way.
    let lifeline = watch(&sock, &scratch.path, Mocks::InPanes);
    let pid = server_with_mock(&scratch.path, "loops", LOOPS_ON_HUP);
    note_panes(&sock, &scratch.path);
    tmux(&sock, &["kill-server"]);
    sleep(RESIDUE_WAIT);
    let left = running(pid);
    drop(lifeline);
    assert!(left, "the mock ended on kill-server alone, so this pair shows nothing");
    assert!(wait_until(|| !running(pid)), "the mock {pid} is still running");
}

#[test]
fn the_watchdog_ends_what_its_panes_left_and_nothing_of_another_server() {
    if !have_tmux() {
        return;
    }
    let (own, other) = (Scratch::new("leftovers-own"), Scratch::new("leftovers-other"));
    let (sock, other_sock) = (own.path.join("sock"), other.path.join("sock"));
    let lifeline = watch(&sock, &own.path, Mocks::InPanes);
    let other_lifeline = watch(&other_sock, &other.path, Mocks::InPanes);

    let loops = server_with_mock(&own.path, "loops", LOOPS_ON_HUP);
    let command = pane_command(&own.path, "deaf", IGNORES_HUP_AND_TERM);
    tmux(&sock, &["new-window", "-d", "-t", "s:", "sh", "-c", &command]);
    let deaf = mock_pid(&own.path, "deaf");
    let command = pane_command(&own.path, "closed", LOOPS_ON_HUP);
    let pane = tmux(
        &sock,
        &[
            "new-window",
            "-d",
            "-P",
            "-F",
            "#{pane_id}",
            "-t",
            "s:",
            "sh",
            "-c",
            &command,
        ],
    );
    let closed = mock_pid(&own.path, "closed");
    note_panes(&sock, &own.path);
    tmux(&sock, &["kill-pane", "-t", pane.trim()]);

    let stranger = server_with_mock(&other.path, "stranger", LOOPS_ON_HUP);
    // The pane of the other server is in the list of this one, as a number that was given out again would be: the socket in its environment is what keeps it.
    note_panes(&other_sock, &own.path);

    drop(lifeline);
    for (name, pid) in [("loops", loops), ("deaf", deaf), ("closed pane", closed)] {
        assert!(wait_until(|| !running(pid)), "{name}: the mock {pid} is still running");
    }
    assert!(!own.path.exists(), "the directory is still there");
    assert!(running(stranger), "the mock of another server was stopped");

    drop(other_lifeline);
    assert!(
        wait_until(|| !running(stranger)),
        "the other server's mock is still running"
    );
}

#[test]
fn a_dropped_world_leaves_no_mock_behind() {
    let Some(world) = World::new("leftovers-world") else {
        return;
    };
    let dir = world.scratch.path.clone();
    let command = pane_command(&dir, "loops", LOOPS_ON_HUP);
    let opened = world.tmux(&["new-session", "-d", "-s", "s", "sh", "-c", &command]);
    assert!(opened.status.success(), "{}", common::text(&opened.stderr));
    let pid = mock_pid(&dir, "loops");
    drop(world);
    assert!(wait_until(|| !running(pid)), "the mock {pid} is still running");
}
