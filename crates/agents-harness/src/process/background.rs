//! The forms of the runner for `watch` that return without waiting for the end of the child: "stream" (lines of its output as they are written),
//! "interactive" (writing a request and reading the answer back over pipes), and "detach" (a child in its own session that outlives the watch)
//! (→ docs/decisions/architecture.md#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本).

use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    DRAIN_WAIT, Reader, SIGKILL, SIGTERM, ended_unreaped, reader, settle, signal_group, spawn_grouped_piped, stop_group,
};

/// Which pipe a streamed line came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Stdout,
    Stderr,
}

/// One line a streamed child wrote (without the trailing newline).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub source: Source,
    pub text: String,
}

/// A child started by `stream()`. The lines go to the channel as they are written, and the caller does not wait for the end.
pub struct Streaming {
    child: std::process::Child,
    readers: Vec<(Reader, Weak<Mutex<Unsent>>)>,
    /// Whether the child has been reaped: after that its pid may belong to someone else, so `stop` sends nothing.
    reaped: bool,
}

/// Form 1 of the runner for `watch`, "stream": starts `command` in a new process group (stdin closed) and sends each line of its stdout
/// and stderr to `lines` as it is written. Returns at once; ask the result for the end (`Streaming::try_wait`). Used for
/// `claude update`, `<pm> install`, afterPull, and the output of an npm script server. Output that is not UTF-8 is replaced.
pub fn stream(command: &mut Command, lines: Sender<Line>) -> std::io::Result<Streaming> {
    let mut child = spawn_grouped_piped(command)?;
    let readers = [
        (child.stdout.take().map(OwnedFd::from), Source::Stdout),
        (child.stderr.take().map(OwnedFd::from), Source::Stderr),
    ]
    .into_iter()
    .filter_map(|(pipe, source)| Some(line_reader(pipe?, source, lines.clone())))
    .collect();
    Ok(Streaming {
        child,
        readers,
        reaped: false,
    })
}

/// What one pipe of a streamed child has written since its last newline, and where its lines go.
struct Unsent {
    bytes: Vec<u8>,
    source: Source,
    lines: Sender<Line>,
}

impl Unsent {
    /// Sends what is held as one line. False when nobody listens any more.
    fn send(&mut self) -> bool {
        while matches!(self.bytes.last(), Some(b'\n' | b'\r')) {
            self.bytes.pop();
        }
        let text = String::from_utf8_lossy(&self.bytes).into_owned();
        self.bytes.clear();
        self.lines
            .send(Line {
                source: self.source,
                text,
            })
            .is_ok()
    }

    /// Takes a chunk of the pipe and sends the lines it completes; an empty chunk (the end of the pipe) sends what is left. False when nobody listens any more.
    fn take(&mut self, chunk: &[u8]) -> bool {
        for piece in chunk.split_inclusive(|byte| *byte == b'\n') {
            self.bytes.extend_from_slice(piece);
            if piece.ends_with(b"\n") && !self.send() {
                return false;
            }
        }
        !chunk.is_empty() || self.bytes.is_empty() || self.send()
    }
}

/// The reader of one pipe of a streamed child. The thread alone keeps the sender alive, so the channel closes when both pipes have ended; the `Weak` reaches what is not yet sent of a pipe that stays open.
fn line_reader(pipe: OwnedFd, source: Source, lines: Sender<Line>) -> (Reader, Weak<Mutex<Unsent>>) {
    let unsent = Arc::new(Mutex::new(Unsent {
        bytes: Vec::new(),
        source,
        lines,
    }));
    let reached = Arc::downgrade(&unsent);
    let reading = reader(pipe, move |chunk| {
        unsent.lock().is_ok_and(|mut unsent| unsent.take(chunk))
    });
    (reading, reached)
}

/// How long a streamed child that has to be stopped gets between SIGTERM and SIGKILL. The same for every caller of the "stream" form, so it is named once here.
pub const STOP_GRACE: Duration = Duration::from_secs(2);

/// How a streamed child ended under `Streaming::follow`: its exit code (None when a signal ended it or it was stopped), and whether it was stopped at the time limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Followed {
    pub code: Option<i32>,
    pub timed_out: bool,
}

impl Streaming {
    /// Waits for the child to end, or for `timeout`, and stops it (`STOP_GRACE`) if it did not end. **The lines come first**: `take` is called before every look at the child and once more
    /// after it has ended, so every line is handled before the end is. `take` returns false to give up (the place the lines go has been closed), and `follow` returns None at once.
    /// After a stop at the time limit `take` is not called again; a caller that wants the lines written until the stop calls it itself.
    pub fn follow(&mut self, timeout: Duration, mut take: impl FnMut() -> bool) -> Option<Followed> {
        let started = Instant::now();
        loop {
            if !take() {
                return None;
            }
            if let Some(code) = self.try_wait() {
                // Every line the child wrote has been sent (`try_wait` waits for that): take what was sent last.
                if !take() {
                    return None;
                }
                return Some(Followed { code, timed_out: false });
            }
            if started.elapsed() >= timeout {
                self.stop(STOP_GRACE);
                return Some(Followed {
                    code: None,
                    timed_out: true,
                });
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The pid of the child (it is also the id of its process group).
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The exit code if the child has ended and every line it wrote has been sent (`Some(None)` if it ended by a signal), `None` while it is running. This
    /// reaps the child: a `stop` after it sends no signal, so anything the child left running in its group is no longer stopped by this value.
    pub fn try_wait(&mut self) -> Option<Option<i32>> {
        let status = self.child.try_wait().ok().flatten()?;
        self.reaped = true;
        self.send_the_rest();
        Some(status.code())
    }

    /// Returns when every line the child wrote before it ended has been sent (`settle()`). A last line without a newline is sent too when something else still holds the pipe open.
    fn send_the_rest(&self) {
        let readers: Vec<&Reader> = self.readers.iter().map(|(reader, _)| reader).collect();
        settle(&readers, DRAIN_WAIT);
        for unsent in self.readers.iter().filter_map(|(_, unsent)| unsent.upgrade()) {
            if let Ok(mut unsent) = unsent.lock()
                && !unsent.bytes.is_empty()
            {
                unsent.send();
            }
        }
    }

    /// Stops the whole process group: SIGTERM, then SIGKILL if the child has not ended after `grace`. Returns whether the child needed SIGKILL.
    ///
    /// The child is reaped only after the last signal, and its end is seen with `ended_unreaped`: a signal to the group of an already reaped pid could reach
    /// another process that has taken the number. What is left in the group when the child has ended (a grandchild that ignored SIGTERM) is stopped with SIGKILL
    /// while the zombie still holds the pid. If the child was reaped earlier (`try_wait`), nothing is sent and false is returned.
    pub fn stop(&mut self, grace: Duration) -> bool {
        if self.reaped {
            return false;
        }
        let forced = stop_group(self.child.id(), grace);
        let _ = self.child.wait();
        self.reaped = true;
        self.send_the_rest();
        forced
    }
}

/// A child started by `interactive()`: lines are written to its stdin and lines of its stdout are read back.
pub struct Interactive {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<String>,
}

/// Form 2 of the runner for `watch`, "interactive": starts `command` with stdin and stdout as **pipes** and reads the answer back after
/// writing a request, as `codex app-server` (JSON-RPC separated by newlines) needs. stderr is discarded. This is the one place that does not
/// pass stdin through a temporary file: the decision to do that is for input written once and complete, and does not fit a back-and-forth
/// (→ docs/decisions/architecture.md#watch-の対話の形だけは子の標準入力にパイプを使う).
pub fn interactive(command: &mut Command) -> std::io::Result<Interactive> {
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    let mut child = command
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let (sender, lines) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let Some(stdout) = stdout else { return };
        let mut stdout = std::io::BufReader::new(stdout);
        let mut buffer = Vec::new();
        loop {
            buffer.clear();
            match stdout.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            while matches!(buffer.last(), Some(b'\n' | b'\r')) {
                buffer.pop();
            }
            if sender.send(String::from_utf8_lossy(&buffer).into_owned()).is_err() {
                break;
            }
        }
    });
    Ok(Interactive { child, stdin, lines })
}

impl Interactive {
    /// Writes `line` and a newline to the child and flushes. Err if the child has closed its stdin.
    pub fn send_line(&mut self, line: &str) -> std::io::Result<()> {
        use std::io::Write;
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    /// The next line of the child's stdout, waiting up to `timeout`. None on timeout or when the child closed stdout.
    pub fn recv_line(&self, timeout: Duration) -> Option<String> {
        self.lines.recv_timeout(timeout).ok()
    }

    /// Ends the conversation: closes stdin, waits up to `grace` for the child to end by itself, and then stops what is left in its process group (SIGTERM,
    /// a short wait, SIGKILL). As with `Streaming::stop`, the end is seen with `ended_unreaped` and the child is reaped only after the last signal.
    pub fn finish(mut self, grace: Duration) {
        self.stdin = None;
        let pid = self.child.id();
        let wait_for_end = |limit: Duration| {
            let until = Instant::now() + limit;
            while !ended_unreaped(pid) && Instant::now() < until {
                thread::sleep(Duration::from_millis(10));
            }
        };
        wait_for_end(grace);
        if !ended_unreaped(pid) {
            signal_group(pid, SIGTERM);
            wait_for_end(Duration::from_millis(100));
        }
        signal_group(pid, SIGKILL);
        let _ = self.child.wait();
    }
}

/// Form 3 of the runner for `watch`, "detach": starts `command` in its own session (`setsid`, so it is also its own process group), with stdin
/// closed and stdout and stderr appended to `log`, and returns its pid without waiting. The child keeps running after the watch ends (no SIGHUP
/// reaches it). A thread inside this process reaps it when it ends, so it does not stay as a zombie that `kill(pid, 0)` would call alive.
pub fn spawn_detached(command: &mut Command, log: &Path) -> std::io::Result<u32> {
    use std::os::unix::process::CommandExt;
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = std::fs::OpenOptions::new().create(true).append(true).open(log)?;
    let err = out.try_clone()?;
    // SAFETY: the closure runs in the child between fork and exec and calls only setsid, which is async-signal-safe and touches no memory.
    let mut child = unsafe {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err))
            .pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            })
            .spawn()?
    };
    let pid = child.id();
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::test_exec::{exists, scratch_with_sleeper, term_default};
    use crate::test_support::{appears, gone};
    use std::env;
    use std::fs;

    fn streamed(script: &str) -> (Streaming, std::sync::mpsc::Receiver<Line>) {
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        (stream(&mut command, sender).expect("start"), receiver)
    }

    #[test]
    fn follow_handles_the_lines_before_the_end_and_returns_the_exit_code() {
        // Passing example: a child that ends by itself. Every line is taken before `follow` returns, the last ones after the end, and the code is the child's.
        let (mut streaming, lines) = streamed("echo one; echo two >&2; exit 3");
        let mut got = Vec::new();
        let followed = streaming.follow(crate::test_support::EVENT_LIMIT, || {
            got.extend(lines.try_iter().map(|line| line.text));
            true
        });
        assert_eq!(
            followed,
            Some(Followed {
                code: Some(3),
                timed_out: false
            })
        );
        got.sort();
        assert_eq!(got, ["one", "two"]);
    }

    #[test]
    fn follow_stops_a_child_that_does_not_end_within_the_limit() {
        // Failing example: a child that sleeps past the limit is stopped, and the result says so, with no exit code.
        let (mut streaming, _lines) = streamed("sleep 600");
        let began = Instant::now();
        let followed = streaming.follow(Duration::from_millis(200), || true);
        assert_eq!(
            followed,
            Some(Followed {
                code: None,
                timed_out: true
            })
        );
        assert!(began.elapsed() < crate::test_support::EVENT_LIMIT);
    }

    #[test]
    fn follow_gives_up_at_once_when_take_says_the_lines_have_no_place_to_go() {
        // Failing example: `take` returns false, so `follow` returns None without waiting for the child, which it stops no further than it already was.
        let (mut streaming, _lines) = streamed("sleep 600");
        let began = Instant::now();
        assert_eq!(streaming.follow(Duration::from_secs(600), || false), None);
        assert!(began.elapsed() < crate::test_support::EVENT_LIMIT);
        streaming.stop(Duration::from_millis(200));
    }

    #[test]
    fn stream_sends_each_line_as_written_and_reports_the_end() {
        // Passing example: lines of both pipes arrive, a last line with no newline arrives too, and the exit code is reported once everything was sent.
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut command = Command::new("sh");
        command.args(["-c", "echo out1; echo err1 >&2; printf 'out2\\r\\nlast'; exit 3"]);
        let mut streaming = stream(&mut command, sender).expect("start");
        assert_ne!(streaming.pid(), 0);
        let deadline = Instant::now() + crate::test_support::EVENT_LIMIT;
        let code = loop {
            if let Some(code) = streaming.try_wait() {
                break code;
            }
            assert!(Instant::now() < deadline, "the child did not end");
            thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(code, Some(3));
        let lines: Vec<Line> = receiver.try_iter().collect();
        let of = |source: Source| -> Vec<&str> {
            lines
                .iter()
                .filter(|line| line.source == source)
                .map(|line| line.text.as_str())
                .collect()
        };
        assert_eq!(of(Source::Stdout), ["out1", "out2", "last"]);
        assert_eq!(of(Source::Stderr), ["err1"]);
    }

    #[test]
    fn stream_does_not_wait_and_stop_ends_the_whole_group() {
        let (base, sleeper) = scratch_with_sleeper("stream");
        let (sender, receiver) = std::sync::mpsc::channel();
        // Failing example 1: a child that would run for 600 seconds is stopped by SIGTERM to the group, with its child.
        let mut command = Command::new("sh");
        command.args(["-c", &format!("echo begun; \"{}\" 600", sleeper.display())]);
        term_default(&mut command);
        let started = Instant::now();
        let mut streaming = stream(&mut command, sender).expect("start");
        assert!(
            started.elapsed() < crate::test_support::EVENT_LIMIT,
            "stream waited for the end"
        );
        assert_eq!(
            receiver
                .recv_timeout(crate::test_support::EVENT_LIMIT)
                .map(|line| line.text),
            Ok("begun".to_string())
        );
        assert_eq!(streaming.try_wait(), None, "still running");
        assert!(
            !streaming.stop(crate::test_support::EVENT_LIMIT),
            "SIGKILL was needed for a child that ends on SIGTERM"
        );
        assert!(gone(&sleeper), "the grandchild stayed");
        // Failing example 2: a child that ignores SIGTERM is stopped by SIGKILL after the grace period.
        let (sender, _receiver) = std::sync::mpsc::channel();
        let mut command = Command::new("sh");
        let ignoring = base.join("ignoring");
        command.args([
            "-c",
            &format!("trap '' TERM; : > \"$0\"; \"{}\" 600", sleeper.display()),
        ]);
        command.arg(&ignoring);
        term_default(&mut command);
        let mut streaming = stream(&mut command, sender).expect("start");
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        while !ignoring.exists() {
            assert!(Instant::now() < until, "the child did not set its trap");
            thread::sleep(Duration::from_millis(5));
        }
        assert!(streaming.stop(Duration::from_millis(500)), "SIGKILL was not reported");
        assert!(gone(&sleeper), "the grandchild that ignores SIGTERM stayed");
    }

    #[test]
    fn stop_stops_what_the_ended_child_left_in_its_group_and_a_reaped_child_is_not_signalled() {
        let (base, sleeper) = scratch_with_sleeper("leftover");
        // Failing example: the child ends at once and leaves a grandchild in the group. `stop` sees the end (the zombie keeps the pid) and stops the grandchild.
        let (sender, _receiver) = std::sync::mpsc::channel();
        let mut command = Command::new("sh");
        command.args(["-c", &format!("\"{}\" 600 & exit 0", sleeper.display())]);
        let mut streaming = stream(&mut command, sender).expect("start");
        let pid = streaming.pid();
        let deadline = Instant::now() + crate::test_support::EVENT_LIMIT;
        while !ended_unreaped(pid) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(appears(&sleeper), "the grandchild was not left behind");
        assert!(
            !streaming.stop(crate::test_support::EVENT_LIMIT),
            "the child had ended; SIGKILL was reported for it"
        );
        assert!(gone(&sleeper), "the grandchild left in the group stayed");
        // Passing example: once `try_wait` has reaped the child, `stop` sends nothing (the number may be someone else's), so a grandchild left in the group
        // keeps running. A process that got a signal can still be seen for a moment, so it is not looked for: it is asked to answer after `stop`, which a
        // signalled process cannot do. The grandchild is a subshell (no `exec`) that waits for a line from a pipe and then writes one.
        let request = base.join("request");
        assert!(Command::new("mkfifo").arg(&request).status().expect("mkfifo").success());
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut command = Command::new("sh");
        command.args(["-c", "(read line < \"$0\"; echo answered) & exit 0"]);
        command.arg(&request);
        term_default(&mut command);
        let mut streaming = stream(&mut command, sender).expect("start");
        let deadline = Instant::now() + crate::test_support::EVENT_LIMIT;
        while streaming.try_wait().is_none() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!streaming.stop(Duration::from_millis(200)));
        // Opened for reading too, so that the open does not wait for the other end, and kept open until the answer is there.
        let mut pipe = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&request)
            .expect("open the pipe");
        std::io::Write::write_all(&mut pipe, b"go\n").expect("ask");
        assert_eq!(
            receiver
                .recv_timeout(crate::test_support::EVENT_LIMIT)
                .map(|line| line.text),
            Ok("answered".to_string()),
            "stop signalled the group of a reaped pid, or the grandchild was not started"
        );
    }

    #[test]
    fn stream_reports_a_program_that_cannot_start() {
        let (sender, _receiver) = std::sync::mpsc::channel();
        let mut command = Command::new("/nonexistent/agents-harness-no-such-program");
        assert!(stream(&mut command, sender).is_err());
    }

    #[test]
    fn interactive_writes_requests_and_reads_the_answers_over_pipes() {
        // Passing example: a request/answer exchange, as a JSON-RPC server needs, over a real pipe (not a file).
        let mut command = Command::new("sh");
        command.args([
            "-c",
            "readlink /proc/self/fd/0; while read line; do echo \"got:$line\"; done",
        ]);
        let mut talk = interactive(&mut command).expect("start");
        let first = talk
            .recv_line(crate::test_support::EVENT_LIMIT)
            .expect("the stdin description");
        assert!(first.starts_with("pipe:"), "stdin of the child is {first}");
        talk.send_line("a").unwrap();
        assert_eq!(
            talk.recv_line(crate::test_support::EVENT_LIMIT),
            Some("got:a".to_string())
        );
        talk.send_line("b c").unwrap();
        assert_eq!(
            talk.recv_line(crate::test_support::EVENT_LIMIT),
            Some("got:b c".to_string())
        );
        // Failing example: nothing more is said, so the wait ends at the time limit with None.
        assert_eq!(talk.recv_line(Duration::from_millis(100)), None);
        talk.finish(crate::test_support::EVENT_LIMIT);
    }

    #[test]
    fn interactive_send_line_to_a_child_that_has_ended_is_an_error_not_a_signal() {
        // The unit test process ignores SIGPIPE (as `harness watch` does), so the write comes back as EPIPE; without that the process would end.
        let mut command = Command::new("true");
        let mut talk = interactive(&mut command).expect("start");
        assert_eq!(talk.recv_line(Duration::from_millis(500)), None);
        // A write succeeds until the child has ended.
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        while talk.send_line("late").is_ok() {
            assert!(Instant::now() < until, "a write to an ended child never failed");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn interactive_finish_closes_stdin_and_stops_what_does_not_end() {
        let (_base, sleeper) = scratch_with_sleeper("interactive");
        // A child that ends when its stdin closes is let go without a signal.
        let mut command = Command::new("cat");
        let talk = interactive(&mut command).expect("start");
        let started = Instant::now();
        talk.finish(Duration::from_secs(600));
        assert!(
            started.elapsed() < crate::test_support::EVENT_LIMIT,
            "finish waited for the grace period"
        );
        // A child that does not end is stopped with its group.
        let mut command = Command::new("sh");
        command.args(["-c", &format!("\"{}\" 600", sleeper.display())]);
        let talk = interactive(&mut command).expect("start");
        assert!(appears(&sleeper), "the child did not start");
        talk.finish(Duration::from_millis(200));
        assert!(gone(&sleeper), "the child that does not end stayed");
    }

    #[test]
    fn spawn_detached_makes_its_own_session_appends_to_the_log_and_is_reaped() {
        let base = env::temp_dir().join(format!("agents-harness-detached-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let log = base.join("deeper").join("server.txt");
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        fs::write(&log, "earlier\n").unwrap();
        let mut command = Command::new("sh");
        // The child ends only after the file `go` is there, which is made once the start has returned: a start that waited for the child would find "done" in the log. The loop is bounded so that such a start returns.
        let go = base.join("go");
        command.args([
            "-c",
            "echo out; echo err >&2; n=0; while [ ! -f \"$0\" ] && [ $n -lt 6000 ]; do sleep 0.05; n=$((n+1)); done; echo done",
        ]);
        command.arg(&go);
        let pid = spawn_detached(&mut command, &log).expect("start");
        assert!(
            !fs::read_to_string(&log).unwrap().contains("done"),
            "spawn_detached waited"
        );
        fs::write(&go, "").unwrap();
        // SAFETY: getsid and getpgid only look at a process.
        let (session, group) = unsafe { (libc::getsid(pid as i32), libc::getpgid(pid as i32)) };
        assert_eq!(
            (session, group),
            (pid as i32, pid as i32),
            "not its own session and group"
        );
        let deadline = Instant::now() + crate::test_support::EVENT_LIMIT;
        while !fs::read_to_string(&log).unwrap().contains("done") {
            assert!(
                Instant::now() < deadline,
                "the child did not finish: {:?}",
                fs::read_to_string(&log)
            );
            thread::sleep(Duration::from_millis(20));
        }
        let text = fs::read_to_string(&log).unwrap();
        assert!(text.starts_with("earlier\n"), "the log was not appended to: {text:?}");
        assert!(text.contains("out\n") && text.contains("err\n"), "{text:?}");
        // The finished child is reaped by this process, so it is gone and not a zombie that `kill(pid, 0)` would call alive.
        let gone = Instant::now() + crate::test_support::EVENT_LIMIT;
        while exists(pid) && Instant::now() < gone {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!exists(pid), "the finished child stayed as a zombie");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn spawn_detached_survives_the_group_of_the_caller_being_stopped() {
        // The point of setsid: stopping the caller's process group does not reach the detached child.
        let (base, sleeper) = scratch_with_sleeper("detached");
        let log = base.join("log.txt");
        let mut command = Command::new(&sleeper);
        command.arg("600");
        let pid = spawn_detached(&mut command, &log).expect("start");
        // SAFETY: getpgrp only reads the group of this process.
        let mine = unsafe { libc::getpgrp() };
        assert_ne!(mine, pid as i32);
        assert!(appears(&sleeper));
        // SAFETY: kill sends one signal to a process this test started.
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        assert!(gone(&sleeper));
    }
}
