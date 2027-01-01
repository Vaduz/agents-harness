//! Child processes: starting a command, cutting it off at a time limit, and collecting its output. Every reader that starts a command uses it,
//! not only the mise functions (→ docs/decisions/architecture.md#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本).
//!
//! This file holds what more than one of the children below reads: the result and failure types, stopping a process group
//! (the signals, seeing the end of a child without reaping it, and the whole stop `stop_group()` that `group` and `background` both call), and the two parts every runner that waits for a child is built from:
//! the threads that read its stdout and stderr (`Reader`, and `settle()`, which says how long they are waited for after the child ended) and the loop that waits for it until a time limit (`wait_until()`). The start that `group` and `background::stream` share (a new process group, stdin closed, output piped) is `spawn_grouped_piped()`. A caller names a child itself
//! (`process::timed::run`, `process::git::git_in`).
//!
//! - `timed`: running a command until it ends or a time limit passes, and collecting its output (`run_prepared()`, which a caller that has its own `Command` and its own stdin calls). It kills only the child; `run_prepared_group()` and `run_grouped()` stop the whole process group, for a command that may start children of its own.
//! - `group`: running a command in a new process group, and stopping the whole group at the limit (`run_group`, `run_capped`). What differs from `timed` is how the output is kept and how the group is stopped; the waiting and the reading are the parts above.
//! - `background`: the forms of the runner for `watch` that return without waiting for the end (`stream`, `interactive`, `spawn_detached`; `Streaming::follow` is the one loop that waits for a streamed child, and `STOP_GRACE` its one grace).
//! - `git`: the wrappers that start git, including `git ls-files`.
//! - `tmux`: the one wrapper that starts tmux.
//! - `gh`: the environment `gh` is started with (no session bus is started for it).
//! - `git`: the wrappers that start git.
//! - `tmux`: the wrapper that starts tmux (the server it talks to, the wait limit its caller gives, and the failures told apart).
//! - `test_exec`: placing the executables that unit tests start (compiled only for tests).

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub mod background;
pub mod gh;
pub mod git;
pub mod group;
pub mod pty;
#[cfg(test)]
pub(crate) mod test_exec;
pub mod timed;
pub mod tmux;

/// The result of a child process.
pub struct Done {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Done {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

/// The reason a child process could not be started.
pub enum Failure {
    /// Cannot be started (no executable, no permission, and so on).
    Spawn(std::io::Error),
    /// Timed out (cut off).
    Timeout,
}

/// The numbers of SIGTERM and SIGKILL (the same on linux and macOS).
pub(crate) const SIGTERM: i32 = 15;
pub(crate) const SIGKILL: i32 = 9;
/// How long after the child ended (or the group was stopped) a pipe that something else still holds open is waited for. It bounds only that: what was in the pipe when the child ended is always read (`settle()`).
const DRAIN_WAIT: Duration = Duration::from_secs(1);
/// The time a stopped group is given to end on SIGTERM before SIGKILL, for the runners that have no grace of their own to pass (`timed::run_prepared_group`).
const STOP_GRACE: Duration = Duration::from_secs(1);

/// Starts `command` in a new process group with stdin closed and stdout and stderr piped, for a runner that reads the output
/// (`group` and `background::stream`).
fn spawn_grouped_piped(command: &mut Command) -> std::io::Result<Child> {
    command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// One pipe of a child, read by a thread of its own.
struct Reader {
    /// The read end. Held here as well as by the thread, so that it can be asked how much waits in it.
    pipe: Arc<File>,
    /// How many bytes the thread has taken from the pipe and handed over. Locked while the thread takes bytes, so that this count and what waits in the pipe can be read at one moment.
    taken: Arc<Mutex<usize>>,
    thread: JoinHandle<()>,
}

/// Starts the thread that reads `pipe` to the end and hands each chunk to `keep`; an empty chunk says that the pipe ended. `keep` returns false to stop reading.
fn reader(pipe: impl Into<OwnedFd>, mut keep: impl FnMut(&[u8]) -> bool + Send + 'static) -> Reader {
    let pipe = Arc::new(File::from(pipe.into()));
    let taken = Arc::new(Mutex::new(0));
    let (source, count) = (Arc::clone(&pipe), Arc::clone(&taken));
    #[cfg(test)]
    let (stall_after, mut stall) = STALL.get();
    #[cfg(test)]
    let mut stall_storing = STALL_STORING.get();
    let thread = thread::spawn(move || {
        let mut chunk = [0u8; 16384];
        loop {
            #[cfg(test)]
            if count.lock().is_ok_and(|taken| *taken >= stall_after) {
                thread::sleep(std::mem::take(&mut stall));
            }
            // The wait for bytes is outside the lock, so that the read under it does not block.
            wait_readable(&source);
            let Ok(mut taken) = count.lock() else { break };
            // A read stops at the byte the stall waits for, so that what comes after it is still in the pipe however much the child had written by then.
            #[cfg(test)]
            let end = match stall_after.checked_sub(*taken) {
                Some(left @ 1..) => left.min(chunk.len()),
                _ => chunk.len(),
            };
            #[cfg(not(test))]
            let end = chunk.len();
            match (&*source).read(&mut chunk[..end]) {
                Ok(0) => {
                    keep(&[]);
                    break;
                }
                Ok(read) => {
                    // The bytes are out of the pipe and not yet counted: the lock holds the parent back from reading either number.
                    #[cfg(test)]
                    thread::sleep(std::mem::take(&mut stall_storing));
                    if !keep(&chunk[..read]) {
                        break;
                    }
                    *taken += read;
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => {}
                Err(_) => {
                    keep(&[]);
                    break;
                }
            }
        }
    });
    Reader { pipe, taken, thread }
}

/// Makes the readers that this thread starts from now read their first bytes later than the grace after the end of a child, for the tests of the callers.
#[cfg(test)]
pub(crate) fn stall_readers_past_the_grace() {
    STALL.set((0, DRAIN_WAIT + Duration::from_millis(500)));
}

#[cfg(test)]
thread_local! {
    /// Makes the readers that this thread starts late, as a loaded machine does: once a reader has taken this many bytes, it does nothing for this long (once).
    static STALL: std::cell::Cell<(usize, Duration)> = const { std::cell::Cell::new((0, Duration::ZERO)) };
    /// The same pause (once) between a read and the store of what was read.
    static STALL_STORING: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
}

/// Returns once `pipe` has bytes to read or has no writer left.
fn wait_readable(pipe: &File) {
    let mut wanted = libc::pollfd {
        fd: pipe.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: poll reads and writes only the one pollfd it is given, and the descriptor stays open while `pipe` is borrowed. The errors an open descriptor can give pass (an interrupting signal, no memory for the
    // moment), so it is asked again.
    while unsafe { libc::poll(&raw mut wanted, 1, -1) } < 0 {}
}

/// How many bytes wait in `pipe` to be read. 0 when the system does not say.
fn waiting(pipe: &File) -> usize {
    let mut count: libc::c_int = 0;
    // SAFETY: FIONREAD writes one int into the place it is given, and the descriptor stays open while `pipe` is borrowed.
    let asked = unsafe { libc::ioctl(pipe.as_raw_fd(), libc::FIONREAD, &raw mut count) };
    if asked == 0 {
        usize::try_from(count).unwrap_or(0)
    } else {
        0
    }
}

/// The wait for the readers after the child has ended: the one rule of the runners (→ docs/decisions/hooks.md#道具が終わった後は出力の-pipe-を握る孫を待つ時間に上限を付け孫は止めずに残す).
///
/// What the child wrote before it ended is in the pipe or already taken, so each reader is waited for until it has taken all of that, **however late its thread runs**: none of it is left out. After that, a reader ends
/// when every writer of its pipe has closed it, which is the child's end unless something the child started holds the pipe; that end is waited for until `grace` after the call, and no longer. So a command that
/// ended returns within `grace` of its end, or as soon as what it wrote has been read, whichever is later.
fn settle(readers: &[&Reader], grace: Duration) {
    let until = Instant::now() + grace;
    let due: Vec<usize> = readers
        .iter()
        .map(|reader| reader.taken.lock().map_or(0, |taken| *taken + waiting(&reader.pipe)))
        .collect();
    let waited_for = |(reader, due): (&&Reader, &usize)| {
        !reader.thread.is_finished() && (Instant::now() < until || reader.taken.lock().is_ok_and(|taken| *taken < *due))
    };
    while readers.iter().zip(&due).any(waited_for) {
        thread::sleep(Duration::from_millis(1));
    }
}

/// What one reader thread of `keep_both()` has kept so far: the bytes (at most `max_bytes`) and whether more arrived than fit.
#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    cut: bool,
}

/// The readers of the child's stdout and stderr that keep what they read in a place the caller can look at before the readers end (`[stdout, stderr]`; `finish_both()` takes it), so that a grandchild that holds a
/// pipe does not hold the caller. Each keeps at most `max_bytes`; the rest is read and thrown away. A pipe that is not there gives nothing.
fn keep_both(child: &mut Child, max_bytes: usize) -> [(Arc<Mutex<Kept>>, Option<Reader>); 2] {
    let start = |pipe: Option<OwnedFd>| {
        let kept = Arc::new(Mutex::new(Kept::default()));
        let into = Arc::clone(&kept);
        let reading = pipe.map(|pipe| {
            reader(pipe, move |bytes| {
                if let Ok(mut kept) = into.lock() {
                    let room = max_bytes.saturating_sub(kept.bytes.len());
                    kept.bytes.extend_from_slice(&bytes[..bytes.len().min(room)]);
                    kept.cut = kept.cut || bytes.len() > room;
                }
                true
            })
        });
        (kept, reading)
    };
    [
        start(child.stdout.take().map(OwnedFd::from)),
        start(child.stderr.take().map(OwnedFd::from)),
    ]
}

/// `settle()` with `DRAIN_WAIT`, and what each reader has kept (`[stdout, stderr]`). A reader that something else keeps alive goes on into a place nobody looks at, and ends with the holder.
fn finish_both(readers: [(Arc<Mutex<Kept>>, Option<Reader>); 2]) -> [Kept; 2] {
    let reading: Vec<&Reader> = readers.iter().filter_map(|(_, reader)| reader.as_ref()).collect();
    settle(&reading, DRAIN_WAIT);
    // The bytes are taken, not copied: a reader that a grandchild keeps alive goes on into the emptied place, which nobody looks at (and which `max_bytes` still bounds).
    readers.map(|(kept, _)| kept.lock().map_or_default(|mut kept| std::mem::take(&mut *kept)))
}

/// The bytes of a command's output as text (UTF-8, with unreadable bytes replaced). Output that is valid UTF-8, which is nearly all of it, is not copied: `ps` answers
/// with 160 to 180 KB at every sample (measured on the development machine on 2026-12-04, where each session's command line holds its whole role prompt), so a copy of it every time is an allocation and a copy of that size for nothing.
fn text_of(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|failed| String::from_utf8_lossy(failed.as_bytes()).into_owned())
}

/// Waits for `child` until `timeout` has passed and returns its status (the child is reaped). None when the time ran out or waiting failed; the child is then still
/// running and not reaped, so the caller stops it the way its runner stops (and reaps it).
fn wait_until(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => return None,
        }
    }
}

/// Sends `signal` to the process group `group`. Sending 0 only checks whether any process is alive in the group.
pub(crate) fn signal_group(group: u32, signal: i32) -> bool {
    let Ok(group) = i32::try_from(group) else {
        return false;
    };
    // SAFETY: kill only sends a signal to the process group of the given number and does not touch memory.
    unsafe { libc::kill(-group, signal) == 0 }
}

/// Stops the process group of the child `pid`: sends SIGTERM to the group, sees the child end without reaping it until `grace` has passed, and sends SIGKILL to the group.
/// Returns whether the child did not end within `grace` (it needed SIGKILL). The caller reaps the child **after** this returns, and only a caller that has not
/// reaped it may call this: a signal to the group of a reaped pid could reach another process that has taken the number.
///
/// The end is seen with `ended_unreaped`: while the zombie holds the pid, the signals cannot reach another group. What the ended child left in the group (a
/// grandchild that ignored SIGTERM) is stopped by the SIGKILL too, so the SIGKILL is sent even when the child ended.
fn stop_group(pid: u32, grace: Duration) -> bool {
    signal_group(pid, SIGTERM);
    let until = Instant::now() + grace;
    while !ended_unreaped(pid) {
        if Instant::now() >= until {
            signal_group(pid, SIGKILL);
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    signal_group(pid, SIGKILL);
    false
}

/// Whether the child `pid` has ended, **without reaping it**: `waitid` with `WNOWAIT` leaves the zombie in place. While the zombie exists its pid cannot be
/// handed to another process, so a signal sent to the group of `pid` in that time cannot reach an unrelated group. Once a child has been reaped (`wait`,
/// `try_wait`) its pid can be reused at any moment, and nothing may be sent to it afterwards. False also for a child that was already reaped (ECHILD).
pub(crate) fn ended_unreaped(pid: u32) -> bool {
    // SAFETY: waitid writes only into the siginfo_t it is given, and WNOWAIT leaves the child's state alone.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let done = libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &raw mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        );
        #[cfg(target_os = "linux")]
        let reported = info.si_pid();
        #[cfg(not(target_os = "linux"))]
        let reported = info.si_pid;
        done == 0 && reported != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::test_exec::exists;
    use crate::test_support::EVENT_LIMIT;
    use std::io::Write;
    use std::process::Command;
    use std::thread;
    use std::time::Instant;

    #[test]
    fn output_is_text_as_it_is_when_valid_and_with_replacements_when_not() {
        assert_eq!(text_of("日本語 ps\n".as_bytes().to_vec()), "日本語 ps\n");
        assert_eq!(text_of(vec![b'a', 0xff, b'b']), "a\u{fffd}b");
        assert_eq!(text_of(Vec::new()), "");
    }

    type Runner = fn(&str) -> String;

    /// The runners that give back what a child wrote, as (name, script → what the caller gets). Each runs under the reader stall of the calling thread.
    fn runners() -> [(&'static str, Runner); 3] {
        fn shell(script: &str) -> Command {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            command
        }
        [
            ("run_capped", |script| {
                let done = group::run_capped(&mut shell(script), EVENT_LIMIT, usize::MAX);
                done.map_or_else(|_| panic!("run_capped"), |done| done.stdout)
            }),
            ("run_group", |script| {
                match group::run_group(&mut shell(script), EVENT_LIMIT, EVENT_LIMIT, &mut |_| {}) {
                    group::Grouped::Done { output, .. } => output,
                    _ => panic!("run_group"),
                }
            }),
            ("stream", |script| {
                let (sender, lines) = std::sync::mpsc::channel();
                let mut streaming = background::stream(&mut shell(script), sender).expect("start");
                streaming.follow(EVENT_LIMIT, || true).expect("the end");
                lines.try_iter().map(|line| line.text + "\n").collect()
            }),
        ]
    }

    #[test]
    fn what_the_child_wrote_is_returned_however_late_the_reader_runs() {
        let late = DRAIN_WAIT + Duration::from_millis(500);
        // The reader is late before its first read; after the first line; after the last byte and before it has seen the end of the pipe (the last line has no newline). In the last case nothing is left to read, so
        // the runner returns at the grace.
        for (stall_after, script, waited) in [
            (0, "printf 'one\\ntwo'", late),
            (4, "printf 'one\\ntwo'", late),
            (7, "printf 'one\\ntwo'", DRAIN_WAIT),
        ] {
            for (name, run) in runners() {
                STALL.set((stall_after, late));
                let started = Instant::now();
                assert_eq!(
                    run(script).trim_end(),
                    "one\ntwo",
                    "{name}, stall after {stall_after} bytes"
                );
                // The stall was in the way: without it this table would say nothing.
                assert!(
                    started.elapsed() >= waited,
                    "{name}, stall after {stall_after} bytes: the reader was not late"
                );
            }
        }
        STALL.set((0, Duration::ZERO));
    }

    #[test]
    fn what_the_reader_holds_between_the_read_and_the_store_is_returned() {
        let late = DRAIN_WAIT + Duration::from_millis(500);
        let dir = crate::tempdir::TempDir::new("agents-harness-drain-store-").expect("tempdir");
        let holder = dir.path.join("holder");
        for (name, run) in runners() {
            STALL_STORING.set(late);
            let started = Instant::now();
            // The holder keeps the pipe open, and the child writes once, as the last thing it does: nothing is left in the pipe, so only the count of what was taken out makes the runner wait.
            let output = run(&format!(
                "sleep 600 & echo $! > '{}'; printf 'one\\ntwo\\n'",
                holder.display()
            ));
            STALL_STORING.set(Duration::ZERO);
            let pid: i32 = std::fs::read_to_string(&holder)
                .expect("the pid of the holder")
                .trim()
                .parse()
                .expect("a pid");
            // SAFETY: kill takes no memory, and the pid is the holder this table started.
            unsafe { libc::kill(pid, libc::SIGKILL) };
            assert_eq!(output, "one\ntwo\n", "{name}");
            assert!(started.elapsed() >= late, "{name}: the reader was not late");
        }
    }

    #[test]
    fn a_reader_that_has_ended_is_not_waited_for() {
        // It stopped reading, or it failed: what it left in the pipe is never taken.
        for fails in [false, true] {
            let (pipe, mut writer) = std::io::pipe().expect("a pipe");
            let reading = reader(pipe, move |_| {
                assert!(!fails, "the reader fails");
                false
            });
            // More than the reader takes at once, and less than a pipe holds.
            writer.write_all(&[b'x'; 40_000]).expect("write");
            let (done, settled) = std::sync::mpsc::channel();
            thread::spawn(move || {
                settle(&[&reading], Duration::ZERO);
                done.send(())
            });
            assert_eq!(settled.recv_timeout(EVENT_LIMIT), Ok(()), "fails: {fails}");
        }
    }

    #[test]
    fn output_over_the_cap_counts_as_read() {
        let dir = crate::tempdir::TempDir::new("agents-harness-drain-cap-").expect("tempdir");
        let holder = dir.path.join("holder");
        STALL.set((0, DRAIN_WAIT + Duration::from_millis(500)));
        let mut command = Command::new("sh");
        command
            .args(["-c", "printf 'one\\ntwo\\n'; sleep 600 & echo $! > \"$0\""])
            .arg(&holder);
        let started = Instant::now();
        // 4 bytes are kept and the rest is thrown away: a count of the kept bytes would never reach what was written.
        let done = group::run_capped(&mut command, EVENT_LIMIT, 4).unwrap_or_else(|_| panic!("run_capped"));
        STALL.set((0, Duration::ZERO));
        let pid: i32 = std::fs::read_to_string(&holder)
            .expect("the pid of the holder")
            .trim()
            .parse()
            .expect("a pid");
        // SAFETY: kill takes no memory, and the pid is the holder this table started.
        unsafe { libc::kill(pid, libc::SIGKILL) };
        assert!(started.elapsed() < EVENT_LIMIT, "{:?}", started.elapsed());
        assert_eq!(done.stdout, "one\n");
        assert!(done.stderr.contains("was cut"), "{:?}", done.stderr);
    }

    #[test]
    fn a_pipe_that_something_else_holds_is_given_up_after_the_grace() {
        // The holder is silent, or goes on writing. Both outlive the limit of this table, so a runner that waited for the holder fails it.
        for holder in ["sleep 600", "sh -c 'while :; do echo more; sleep 0.01; done'"] {
            for (name, run) in runners() {
                let started = Instant::now();
                let output = run(&format!("echo out; {holder} & echo pid=$!"));
                let took = started.elapsed();
                let pid = output
                    .lines()
                    .find_map(|line| line.strip_prefix("pid=")?.parse::<i32>().ok());
                let pid = pid.unwrap_or_else(|| panic!("{name}: no pid of the holder in {output:?}"));
                // SAFETY: kill takes no memory, and the pid is the holder this table started.
                unsafe { libc::kill(pid, libc::SIGKILL) };
                assert!(output.starts_with("out\n"), "{name}: {output:?}");
                assert!(took >= DRAIN_WAIT && took < EVENT_LIMIT, "{name}, {holder}: {took:?}");
            }
        }
    }

    #[test]
    fn what_a_stopped_child_had_written_is_returned_however_late_the_reader_runs() {
        STALL.set((0, DRAIN_WAIT + Duration::from_millis(500)));
        let (sender, lines) = std::sync::mpsc::channel();
        let mut command = Command::new("sh");
        let dir = crate::tempdir::TempDir::new("agents-harness-drain-stop-").expect("tempdir");
        let written = dir.path.join("written");
        command.args(["-c", "echo early; : > \"$0\"; exec sleep 600"]);
        command.arg(&written);
        let mut streaming = background::stream(&mut command, sender).expect("start");
        STALL.set((0, Duration::ZERO));
        // The child makes the file once it has written; the reader is still stalled or has sent the line already.
        let deadline = Instant::now() + EVENT_LIMIT;
        while !written.exists() {
            assert!(Instant::now() < deadline, "the child did not write");
            thread::sleep(Duration::from_millis(10));
        }
        streaming.stop(EVENT_LIMIT);
        assert_eq!(lines.try_iter().map(|line| line.text).collect::<Vec<_>>(), ["early"]);
    }

    #[test]
    fn ended_unreaped_sees_the_end_without_reaping_it() {
        let mut command = Command::new("true");
        let mut child = command.spawn().expect("start");
        let pid = child.id();
        let deadline = Instant::now() + crate::test_support::EVENT_LIMIT;
        while !ended_unreaped(pid) {
            assert!(Instant::now() < deadline, "the end was not seen");
            thread::sleep(Duration::from_millis(5));
        }
        // Passing example: the zombie is still there (the number is still the child's), and can be reaped afterwards.
        assert!(exists(pid), "the child was reaped by the check");
        assert!(ended_unreaped(pid), "a second look no longer saw it");
        assert_eq!(child.wait().unwrap().code(), Some(0));
        // Failing example: after the reap, the pid is not the child's any more, and the check says false (it never reports a reaped pid as ended).
        assert!(!ended_unreaped(pid));
        // A child that is still running is not ended.
        let mut running = Command::new("sleep").arg("30").spawn().expect("start");
        assert!(!ended_unreaped(running.id()));
        let _ = running.kill();
        let _ = running.wait();
    }
}
