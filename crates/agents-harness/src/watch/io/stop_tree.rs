//! The pids to stop with a server, and the event lines that say what was spared; and the stopping itself.
//!
//! The one place both server kinds ask, so both of them behave the same way: `stop_and_report` is the whole of stopping a server (which pids, the event lines before and after, whether anything survived), and the two kinds differ only in what they release in between. The decision itself is pure and lives in `crates/agents-harness/src/watch/core/kill_set.rs`; this reads `ps` and writes to the event log, which is
//! why it is here and not there.

use std::thread;
use std::time::Duration;

use crate::msg;
use crate::watch::core::kill_set::server_kill_set;
use crate::watch::core::ps::ProcInfo;
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::io::processes::{PsReader, is_alive, send_signal};
use crate::watch::io::stream_command::Emit;

/// How much of a left-behind command line to print. A job's arguments can be a whole prompt, and the event log is read at terminal width.
const COMMAND_WIDTH: usize = 60;
/// SIGTERM, then this many waits of `STEP` for the processes to go, then SIGKILL for whatever is left.
const WAITS: usize = 25;
const STEP: Duration = Duration::from_millis(200);
/// After the SIGKILL, so the kernel has taken the processes away before they are counted.
const AFTER_KILL: Duration = Duration::from_millis(300);

fn shortened(command: &str) -> String {
    if command.chars().count() > COMMAND_WIDTH {
        let head: String = command.chars().take(COMMAND_WIDTH - 1).collect();
        format!("{head}…")
    } else {
        command.to_string()
    }
}

/// The pids to signal when stopping `pid`, with anything left running named in the log. A process in a session of its own is a job the server *started*, not part of the server (→ `crates/agents-harness/src/watch/core/kill_set.rs`).
fn stop_set(id: &str, pid: u32, emit: &Emit, ps: &mut PsReader) -> Vec<u32> {
    stop_set_of(&ps.snapshot().procs, id, pid, emit)
}

/// `stop_set` over a process table already read, so the table can be given.
fn stop_set_of(procs: &[ProcInfo], id: &str, pid: u32, emit: &Emit) -> Vec<u32> {
    let set = server_kill_set(procs, pid);
    for left in &set.leaving {
        emit(
            Mark::Info,
            msg!(
                "watch.server.leaving",
                "{id}: pid {pid} は残す（別のセッション: {command}）",
                id = id,
                pid = left.pid,
                command = shortened(&left.command)
            ),
            None,
        );
    }
    // Only worth saying when something might have been spared: a lone pid has no tree to narrow.
    if set.by.is_none() && set.pids.len() > 1 {
        emit(
            Mark::Warn,
            msg!(
                "watch.server.no_sessions",
                "{id}: プロセスのセッションを読めないので、プロセスツリー全体を停止する",
                id = id
            ),
            None,
        );
    }
    set.pids
}

/// SIGTERM, up to `waits` times `STEP` of waiting, then SIGKILL for whatever is left. **The return value is what survived even that**, so the caller can name it: a process left behind goes on holding its port.
fn kill_all(pids: &[u32], waits: usize) -> Vec<u32> {
    for pid in pids {
        send_signal(*pid, libc::SIGTERM);
    }
    for _ in 0..waits {
        if !pids.iter().any(|pid| is_alive(*pid)) {
            break;
        }
        thread::sleep(STEP);
    }
    let survivors: Vec<u32> = pids.iter().copied().filter(|pid| is_alive(*pid)).collect();
    for pid in &survivors {
        send_signal(*pid, libc::SIGKILL);
    }
    if !survivors.is_empty() {
        thread::sleep(AFTER_KILL);
    }
    pids.iter().copied().filter(|pid| is_alive(*pid)).collect()
}

/// Stops `pid` and everything that goes with it, and says what happened: the pids it is about to signal (`watch.server.stopping`), then either "stopped" or the pids that would not go
/// (`watch.server.survivors`). **True when nothing survived.** `release` runs once the signalling is over and before the outcome is said, so a caller drops its own record of the server (a pid file, a held child)
/// before anyone reads that it is down.
pub fn stop_and_report(id: &str, pid: u32, emit: &Emit, ps: &mut PsReader, release: impl FnOnce()) -> bool {
    stop_and_report_within(WAITS, id, pid, emit, ps, release)
}

/// `stop_and_report` with the number of waits given, for a test of a process that stays however long it is waited for.
fn stop_and_report_within(
    waits: usize,
    id: &str,
    pid: u32,
    emit: &Emit,
    ps: &mut PsReader,
    release: impl FnOnce(),
) -> bool {
    let pids = stop_set(id, pid, emit, ps);
    emit(
        Mark::Step,
        msg!(
            "watch.server.stopping",
            "{id}: pid {pids} を停止する",
            id = id,
            pids = joined(&pids)
        ),
        None,
    );
    let survivors = kill_all(&pids, waits);
    release();
    if survivors.is_empty() {
        report_stopped(id, emit);
        true
    } else {
        emit(
            Mark::Error,
            msg!(
                "watch.server.survivors",
                "{id}: {pids} が停止せず、ポートを使い続けている可能性がある",
                id = id,
                pids = joined(&survivors)
            ),
            None,
        );
        false
    }
}

/// Said by a stop that ended with nothing left of the server.
pub fn report_stopped(id: &str, emit: &Emit) {
    emit(
        Mark::Step,
        msg!("watch.server.stopped", "{id} を停止した", id = id),
        Some(Tone::Ok),
    );
}

/// Said by a stop that found nothing to stop. Stopping what is not running is not a failure.
pub fn report_not_running(id: &str, emit: &Emit) {
    emit(
        Mark::Info,
        msg!("watch.server.not_running", "{id} は動いていない", id = id),
        Some(Tone::Dim),
    );
}

fn joined(pids: &[u32]) -> String {
    pids.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// Signals the tree without waiting for it, for a watch that is ending.
pub fn signal_tree(id: &str, pid: u32, signal: i32, ps: &mut PsReader) {
    let quiet: Emit = std::sync::Arc::new(|_, _, _| {});
    for member in stop_set(id, pid, &quiet, ps) {
        send_signal(member, signal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::io::stream_command::testing::collecting;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    fn proc(pid: u32, ppid: u32, command: &str, pgid: Option<u32>, sid: Option<u32>) -> ProcInfo {
        ProcInfo {
            pid,
            ppid,
            command: command.to_string(),
            pgid,
            sid,
        }
    }

    fn texts(seen: &std::sync::Mutex<Vec<(Mark, String)>>) -> Vec<(Mark, String)> {
        seen.lock().unwrap().clone()
    }

    /// Starts `script` in a shell of its own session, as the servers are started, and reaps it from a thread once it ends (an unreaped child still answers as alive).
    fn start(script: &str) -> u32 {
        let mut command = Command::new("sh");
        command
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // SAFETY: setsid is async-signal-safe and touches no memory of this process.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let mut child: Child = command.spawn().expect("spawn sh");
        let pid = child.id();
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        pid
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        while !done() {
            assert!(Instant::now() < until, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn read_pid(path: &std::path::Path) -> u32 {
        let mut pid = None;
        wait_until("the pid file", || {
            pid = std::fs::read_to_string(path)
                .ok()
                .and_then(|text| text.trim().parse().ok());
            pid.is_some()
        });
        pid.unwrap()
    }

    /// `$!` is written as soon as the shell has forked: until `setsid` has run, the job is in the server's session, and after it has started `sleep`, the command line takes a moment to appear.
    fn wait_for_own_session(job: u32) {
        wait_until("the job to be in a session of its own", || {
            // SAFETY: getsid takes no memory.
            let own = unsafe { libc::getsid(job.cast_signed()) } == job.cast_signed();
            own && std::fs::read(format!("/proc/{job}/cmdline")).map_or(true, |line| line.starts_with(b"sleep"))
        });
    }

    #[test]
    fn a_command_over_the_width_is_cut_with_an_ellipsis_and_one_at_the_width_is_kept() {
        let exact = "x".repeat(COMMAND_WIDTH);
        assert_eq!(shortened(&exact), exact);
        let over = "x".repeat(COMMAND_WIDTH + 1);
        let cut = shortened(&over);
        assert_eq!(cut.chars().count(), COMMAND_WIDTH);
        assert!(cut.ends_with('…'));
        // Counted in characters, not bytes: a multi-byte command is not cut in the middle of one.
        let wide = "あ".repeat(COMMAND_WIDTH + 1);
        assert_eq!(shortened(&wide).chars().count(), COMMAND_WIDTH);
    }

    #[test]
    fn a_process_in_another_session_is_named_as_left_and_one_in_the_servers_is_not() {
        let long = format!("job {}", "y".repeat(100));
        let table = [
            proc(10, 1, "server", Some(10), Some(10)),
            proc(11, 10, "worker", Some(10), Some(10)),
            proc(12, 10, &long, Some(12), Some(12)),
        ];
        let (emit, seen) = collecting();
        assert_eq!(stop_set_of(&table, "web", 10, &emit), vec![10, 11]);
        let lines = texts(&seen);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].0, Mark::Info);
        assert!(
            lines[0].1.contains("web") && lines[0].1.contains("12"),
            "{}",
            lines[0].1
        );
        assert!(
            lines[0].1.contains('…') && !lines[0].1.contains(&long),
            "the command is shortened: {}",
            lines[0].1
        );

        // The passing pair: the same tree with every process in the server's session leaves nothing to name.
        let same = [
            proc(10, 1, "server", Some(10), Some(10)),
            proc(11, 10, "worker", Some(10), Some(10)),
            proc(12, 10, "job", Some(12), Some(10)),
        ];
        let (emit, seen) = collecting();
        assert_eq!(stop_set_of(&same, "web", 10, &emit), vec![10, 11, 12]);
        assert!(texts(&seen).is_empty());
    }

    #[test]
    fn a_tree_whose_sessions_cannot_be_read_is_stopped_whole_with_a_warning() {
        let table = [proc(10, 1, "server", None, None), proc(11, 10, "worker", None, None)];
        let (emit, seen) = collecting();
        assert_eq!(stop_set_of(&table, "web", 10, &emit), vec![10, 11]);
        let lines = texts(&seen);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].0, Mark::Warn);
        assert!(lines[0].1.contains("web"), "{}", lines[0].1);

        // The passing pair: a lone pid has no tree to narrow, so nothing is said; and the process groups stand in for sessions without a warning.
        let (emit, seen) = collecting();
        assert_eq!(
            stop_set_of(&[proc(10, 1, "server", None, None)], "web", 10, &emit),
            vec![10]
        );
        assert!(texts(&seen).is_empty());
        let by_group = [
            proc(10, 1, "server", Some(10), None),
            proc(11, 10, "worker", Some(10), None),
        ];
        let (emit, seen) = collecting();
        assert_eq!(stop_set_of(&by_group, "web", 10, &emit), vec![10, 11]);
        assert!(texts(&seen).is_empty());
    }

    #[test]
    fn the_stop_events_name_what_was_stopped_and_what_was_found_not_running() {
        let (emit, seen) = collecting();
        report_stopped("web", &emit);
        report_not_running("web", &emit);
        let lines = texts(&seen);
        assert_eq!(lines.len(), 2);
        assert!(
            lines
                .iter()
                .all(|(mark, text)| *mark != Mark::Error && text.contains("web"))
        );
        assert_ne!(lines[0].1, lines[1].1);
    }

    #[test]
    fn a_stopped_server_takes_its_tree_down_and_spares_a_job_in_a_session_of_its_own() {
        let dir = crate::tempdir::TempDir::new("watch-stop-tree-").expect("tempdir");
        let file = dir.path.join("job.pid");
        let inside = dir.path.join("inside.pid");
        // A child in the server's session, and a job it started in a session of its own.
        let script = format!("sleep 671 & echo $! > {inside:?}; setsid sleep 672 & echo $! > {file:?}; wait");
        let server = start(&script);
        let child = read_pid(&inside);
        let job = read_pid(&file);
        wait_for_own_session(job);
        let (emit, seen) = collecting();
        let mut released = false;
        let stopped = stop_and_report("web", server, &emit, &mut PsReader::new(), || released = true);
        assert!(stopped, "{:?}", texts(&seen));
        assert!(released, "release runs once the signalling is over");
        wait_until("the server's tree to go", || !is_alive(server) && !is_alive(child));
        assert!(is_alive(job), "a job in a session of its own is left running");
        let lines = texts(&seen);
        assert!(
            lines.iter().any(|(_, text)| text.contains("672")),
            "the job is named: {lines:?}"
        );
        assert!(!lines.iter().any(|(mark, _)| *mark == Mark::Error));
        // Only what this test started is signalled.
        send_signal(job, libc::SIGKILL);
        wait_until("the left job to go", || !is_alive(job));
    }

    #[test]
    fn a_process_that_outlives_sigkill_is_named_as_a_survivor_and_the_stop_is_not_reported_done() {
        // A child that has exited and is not reaped answers as alive and cannot be killed again: it holds what a survivor holds.
        let mut zombie = Command::new("sh").args(["-c", "exit 0"]).spawn().expect("spawn sh");
        let pid = zombie.id();
        wait_until("the child to exit", || {
            std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| stat.contains(") Z "))
        });
        let (emit, seen) = collecting();
        let mut released = false;
        // One wait, not all of them: a zombie is still there however long it is waited for.
        let stopped = stop_and_report_within(1, "web", pid, &emit, &mut PsReader::new(), || released = true);
        assert!(!stopped);
        // What `stop_and_report` passes: a server gets five seconds to end by itself before SIGKILL.
        assert_eq!(
            STEP * u32::try_from(WAITS).expect("a small count"),
            Duration::from_secs(5)
        );
        assert!(released, "release runs whether or not anything survived");
        let lines = texts(&seen);
        let error = lines
            .iter()
            .find(|(mark, _)| *mark == Mark::Error)
            .expect("an error line");
        assert!(error.1.contains(&pid.to_string()), "{}", error.1);
        assert!(
            !lines.iter().any(|(_, text)| text == "web を停止した"),
            "a stop with a survivor does not say it stopped: {lines:?}"
        );
        zombie.wait().expect("reap");

        // The passing pair: a process that does go ends the stop with no error line.
        let running = start("sleep 673");
        let (emit, seen) = collecting();
        assert!(stop_and_report("web", running, &emit, &mut PsReader::new(), || {}));
        let lines = texts(&seen);
        assert!(!lines.iter().any(|(mark, _)| *mark == Mark::Error));
        assert!(lines.iter().any(|(_, text)| text == "web を停止した"), "{lines:?}");
        assert!(!is_alive(running));
    }

    #[test]
    fn signalling_a_tree_without_waiting_reaches_the_servers_own_and_spares_the_other_session() {
        let dir = crate::tempdir::TempDir::new("watch-stop-tree-").expect("tempdir");
        let file = dir.path.join("job.pid");
        let inside = dir.path.join("inside.pid");
        let script = format!("sleep 674 & echo $! > {inside:?}; setsid sleep 675 & echo $! > {file:?}; wait");
        let server = start(&script);
        let child = read_pid(&inside);
        let job = read_pid(&file);
        wait_for_own_session(job);
        signal_tree("web", server, libc::SIGTERM, &mut PsReader::new());
        wait_until("the server's tree to go", || !is_alive(server) && !is_alive(child));
        assert!(is_alive(job));
        send_signal(job, libc::SIGKILL);
        wait_until("the left job to go", || !is_alive(job));
    }
}
