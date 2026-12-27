//! The verbs that act on **the tools on this machine**: open a page in a browser, install a new release of a CLI, add a key to the ssh-agent.
//!
//! These are not reads. A reader (`ReaderSpec::read`) never calls them, because `harness watch --once` runs the readers and must start nothing; the screen
//! loop calls them from a key, and `cli::auto_update` from its pass.

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use crate::clock::now_ms;
use crate::msg;
use crate::process::background::{Line, Streaming};
use crate::process::{self};
use crate::watch::core::output_cap::OutputTally;
use crate::watch::core::section::Update;
use crate::watch::core::types::event::{Mark, Tone, WatchEvent};
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::{ssh_agent, terminal, tool_versions};

/// How to open a URL, tried in order, and the first one on PATH wins.
///
/// Under WSL, `wslview` or `explorer.exe` hands it to the Windows browser. `xdg-open` is not first because it is often installed there and fails silently
/// without an X server. On plain Linux neither of the Windows two is on PATH, so it falls to `xdg-open`; on macOS to `open`.
const OPENERS: [&str; 4] = ["wslview", "explorer.exe", "xdg-open", "open"];

/// The limit on `<command> update` (seconds): an update that downloads takes tens of seconds.
pub const UPDATE_TIMEOUT: Duration = Duration::from_mins(5);

fn event(mark: Mark, text: String, tone: Option<Tone>) -> Update {
    Update::Event(WatchEvent {
        at_ms: now_ms(),
        mark,
        text,
        tone,
    })
}

/// Finds something runnable on PATH **without starting a process**. Asking a shell would put its deprecation notices on stderr, straight into a screen that
/// redraws every second.
pub fn on_path(command: &str, path: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(command))
        .find(|file| std::fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0))
}

/// The first of `OPENERS` that is on `path`.
fn find_opener(path: &str) -> Option<(&'static str, PathBuf)> {
    OPENERS
        .iter()
        .find_map(|opener| on_path(opener, path).map(|file| (*opener, file)))
}

/// Opens a URL, and says whether it opened: otherwise pressing the key does nothing visible. Ok is the name of the opener that was started. The browser
/// outlives the watcher, so it is started on its own and not waited for; `explorer.exe` returns 1 even when it worked, so the exit code is not read.
pub fn open_url(url: &str) -> Result<String, String> {
    open_url_with(url, &std::env::var("PATH").unwrap_or_default())
}

fn open_url_with(url: &str, path: &str) -> Result<String, String> {
    if url.is_empty() {
        return Err(msg!("watch.open.no_url", "開く URL が無い"));
    }
    let Some((name, file)) = find_opener(path) else {
        return Err(msg!(
            "watch.open.no_opener",
            "ここには URL を開く手段が無い（試した: {tried}）: {url}",
            tried = OPENERS.join(", "),
            url = url
        ));
    };
    let mut child = Command::new(&file)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    // The child is collected by a thread of this process so that it does not stay as a zombie.
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(name.to_string())
}

/// Lets the person add a key to the ssh-agent: `ssh-add` is given the terminal whole, so the question and the typing are both its. Ok when a key went in.
///
/// **Nothing is run without a terminal.** With stdin not a terminal, `ssh-add` goes looking for an askpass program and fails there, which would stop a
/// piped watch on a question nobody can answer. **Giving the terminal back first is the caller's job**: `ssh-add` reads the passphrase from `/dev/tty`, so
/// while the watcher holds the terminal in raw mode the keystrokes go to the watcher and the redraw paints over the question.
pub fn ssh_add() -> Result<(), String> {
    // SAFETY: isatty only asks about a file descriptor and touches no memory.
    if unsafe { libc::isatty(libc::STDIN_FILENO) } != 1 {
        return Err(msg!("watch.ssh.no_terminal", "passphrase を尋ねる端末が無い"));
    }
    // The terminal is the child's, so Ctrl-C reaches the watch too (cooked mode, same foreground group). It cancels the question and leaves the watch running.
    let status = terminal::with_interrupt_left_to_child(
        || run_ssh_add(Path::new("ssh-add")),
        |status| {
            status
                .as_ref()
                .is_ok_and(|status| status.signal() == Some(libc::SIGINT))
        },
    );
    ssh_add_outcome(status)
}

fn run_ssh_add(command: &Path) -> std::io::Result<ExitStatus> {
    Command::new(command).env("SSH_ASKPASS_REQUIRE", "never").status()
}

fn ssh_add_outcome(status: std::io::Result<ExitStatus>) -> Result<(), String> {
    let result = status.map_err(|error| error.to_string()).and_then(|status| {
        if let Some(signal) = status.signal() {
            // Ctrl-C means changing one's mind, not a failure, so the caller can word it that way.
            Err(msg!(
                "watch.ssh.cancelled",
                "取り消した（signal {signal}）",
                signal = signal
            ))
        } else if status.success() {
            Ok(())
        } else {
            Err(msg!(
                "watch.ssh.exited",
                "ssh-add が {code} で終わった",
                code = status.code().unwrap_or(-1)
            ))
        }
    });
    // Whatever happened, the agent may hold something different now.
    ssh_agent::mark_stale();
    result
}

/// Installs a new release of a CLI: `<name> update`, started in its own process group. Its output becomes events **line by line as it arrives**; an update
/// that downloads takes tens of seconds, and holding the output until the end would leave the screen silent for all of it. Returns whether it was started
/// (false means the reason is already an event). The end, with the exit code, is one more event (a step on success, an error on failure), and the installed
/// versions are then read again at once.
///
/// The thread that follows the child is the thread of `job`: the caller that must not start a second child while one runs (`cli::auto_update`) asks `job.is_running()`.
pub fn update_tool_tracked(name: &str, updates: Sender<Update>, job: &mut BackgroundJob) -> bool {
    update_command(name, Path::new(name), UPDATE_TIMEOUT, updates, job)
}

/// Runs `<program> update` for `update_tool_tracked` and returns whether it was started. The steps are the functions it calls, in this order:
/// `start_update` starts the child (and reports a failure to start); in the thread of `job`, `follow_update` turns the output into events until the child ends
/// or the time is up; `finish_update` sends the dropped-lines notice, the end, and the mark to read the versions again. When `updates` is closed while the output
/// is forwarded, nothing more is sent. A thread that cannot be started is reported as a failure to start.
fn update_command(
    name: &str,
    program: &Path,
    timeout: Duration,
    updates: Sender<Update>,
    job: &mut BackgroundJob,
) -> bool {
    let Some((streaming, lines)) = start_update(name, program, &updates) else {
        return false;
    };
    let (owned, sender) = (name.to_string(), updates.clone());
    let followed = job.start(move || {
        #[cfg(test)]
        assert!(
            !owned.ends_with("/panics-in-its-thread"),
            "a test panics the update thread"
        );
        if let Some(ended) = follow_update(streaming, &lines, &sender, timeout) {
            finish_update(&owned, &ended, timeout, &sender);
        }
    });
    match followed {
        Ok(()) => true,
        Err(error) => {
            let _ = updates.send(not_started(name, &error));
            false
        }
    }
}

/// Starts `<program> update` with its lines going to the returned channel. When it cannot be started, the reason is sent as an error event and None is
/// returned.
fn start_update(name: &str, program: &Path, updates: &Sender<Update>) -> Option<(Streaming, Receiver<Line>)> {
    let (lines_sender, lines) = mpsc::channel::<Line>();
    let mut command = Command::new(program);
    command.arg("update");
    match process::background::stream(&mut command, lines_sender) {
        Ok(streaming) => Some((streaming, lines)),
        Err(error) => {
            let _ = updates.send(not_started(name, &error));
            None
        }
    }
}

/// The event of an update that could not be started.
fn not_started(name: &str, error: &std::io::Error) -> Update {
    event(
        Mark::Error,
        msg!(
            "watch.update.not_started",
            "{name} update を起動できなかった: {detail}",
            name = name,
            detail = error
        ),
        None,
    )
}

/// How an update ended, and how many lines of its output were not shown.
struct Ended {
    /// The exit code; None when it ended by a signal or was stopped at the time limit.
    code: Option<i32>,
    timed_out: bool,
    dropped: usize,
}

/// Turns the child's output into events as it arrives, until the child ends or `timeout` passes (then the child is stopped). None when `updates` is closed.
fn follow_update(
    mut streaming: Streaming,
    lines: &Receiver<Line>,
    updates: &Sender<Update>,
    timeout: Duration,
) -> Option<Ended> {
    let mut tally = OutputTally::default();
    let followed = streaming.follow(timeout, || forward_lines(lines, updates, &mut tally))?;
    Some(Ended {
        code: followed.code,
        timed_out: followed.timed_out,
        dropped: tally.dropped,
    })
}

/// Sends the lines waiting in `lines` as events, up to `MAX_OUTPUT_LINES` in all; the rest are only counted. False when `updates` is closed.
fn forward_lines(lines: &Receiver<Line>, updates: &Sender<Update>, tally: &mut OutputTally) -> bool {
    while let Ok(line) = lines.try_recv() {
        if !tally.admit() {
            continue;
        }
        if updates.send(output_event(&line)).is_err() {
            return false;
        }
    }
    true
}

/// Sends what comes after the output: the notice of the dropped lines (if any), the end, and then the mark to read the installed versions again.
fn finish_update(name: &str, ended: &Ended, timeout: Duration, updates: &Sender<Update>) {
    if let Some(notice) = dropped_event(ended.dropped) {
        let _ = updates.send(notice);
    }
    let _ = updates.send(end_event(name, ended.code, ended.timed_out, timeout));
    // Whether it worked or not, read the versions again: a failure is read too, to confirm nothing moved.
    tool_versions::mark_installed_stale();
}

/// The one-line notice of how many lines were left out; None when none were.
fn dropped_event(dropped: usize) -> Option<Update> {
    (dropped > 0).then(|| {
        event(
            Mark::Info,
            msg!(
                "watch.update.more_lines",
                "  ... あと {count} 行は出さない",
                count = dropped
            ),
            Some(Tone::Dim),
        )
    })
}

/// The event that ends an update. Exit code 0 is a step even after the time limit; a stop at the limit comes before a nonzero code or a signal.
fn end_event(name: &str, code: Option<i32>, timed_out: bool, timeout: Duration) -> Update {
    match (code, timed_out) {
        (Some(0), _) => event(
            Mark::Step,
            msg!("watch.update.done", "{name} update が終わった", name = name),
            Some(Tone::Ok),
        ),
        (_, true) => event(
            Mark::Error,
            msg!(
                "watch.update.timed_out",
                "{name} update が {seconds} 秒で終わらず停止した",
                name = name,
                seconds = timeout.as_secs()
            ),
            None,
        ),
        (Some(code), false) => event(
            Mark::Error,
            msg!(
                "watch.update.failed",
                "{name} update が失敗した: 終了コード {code}",
                name = name,
                code = code
            ),
            None,
        ),
        (None, false) => event(
            Mark::Error,
            msg!(
                "watch.update.signalled",
                "{name} update が失敗した: signal で終わった",
                name = name
            ),
            None,
        ),
    }
}

/// One line of a command's output as an event. **The glyph is the neutral one**: this is neither a step nor a warning, only a copy; it is indented to hang
/// under the line that said the command started.
fn output_event(line: &Line) -> Update {
    event(Mark::Info, format!("  {}", line.text), Some(Tone::Dim))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::core::output_cap::MAX_OUTPUT_LINES;
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Instant;

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        crate::process::test_exec::write_exec(&path, &format!("#!/bin/sh\n{body}\n"));
        path
    }

    fn collect(receiver: &mpsc::Receiver<Update>) -> Vec<WatchEvent> {
        let mut events = Vec::new();
        loop {
            match receiver.recv_timeout(crate::test_support::EVENT_LIMIT) {
                Ok(Update::Event(event)) => events.push(event),
                Ok(other) => panic!("{other:?}"),
                Err(RecvTimeoutError::Disconnected) => return events,
                Err(RecvTimeoutError::Timeout) => panic!("no end event: {events:?}"),
            }
        }
    }

    #[test]
    fn the_openers_are_tried_in_order_and_the_first_one_on_path_wins() {
        let scratch = TempDir::new("agents-harness-actions-openers-").unwrap();
        let dir = &scratch.path;
        let path = dir.display().to_string();
        // Failing example: nothing on PATH.
        assert_eq!(find_opener(&path), None);
        assert!(open_url_with("https://example.com", &path).is_err());
        // `open` alone (macOS) is found; a non-executable file of a better name does not count.
        script(dir, "open", "exit 0");
        std::fs::write(dir.join("xdg-open"), "#!/bin/sh\n").unwrap();
        assert_eq!(find_opener(&path).map(|(name, _)| name), Some("open"));
        script(dir, "xdg-open", "exit 0");
        assert_eq!(find_opener(&path).map(|(name, _)| name), Some("xdg-open"));
        script(dir, "explorer.exe", "exit 1");
        assert_eq!(find_opener(&path).map(|(name, _)| name), Some("explorer.exe"));
        script(dir, "wslview", "exit 0");
        assert_eq!(find_opener(&path).map(|(name, _)| name), Some("wslview"));
    }

    #[test]
    fn opening_starts_the_opener_with_the_url_and_does_not_read_its_exit_code() {
        let scratch = TempDir::new("agents-harness-actions-open-").unwrap();
        let dir = &scratch.path;
        let record = dir.join("called.txt");
        // explorer.exe returns 1 even when it worked.
        script(
            dir,
            "explorer.exe",
            &format!("echo \"$@\" > {}\nexit 1", record.display()),
        );
        let opened = open_url_with("https://status.claude.com", &dir.display().to_string());
        assert_eq!(opened, Ok("explorer.exe".to_string()));
        // The script creates the file before `echo` writes the line into it, so the file existing does not mean the line is there: wait until a whole line (ending in a newline) has been written.
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        let called = loop {
            let read = std::fs::read_to_string(&record).unwrap_or_default();
            if read.ends_with('\n') {
                break read;
            }
            assert!(
                Instant::now() < until,
                "the opener did not write its line to {record:?}: {read:?}"
            );
            thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(called.trim(), "https://status.claude.com");
        // An empty URL is refused before anything is looked for.
        assert!(open_url_with("", &dir.display().to_string()).is_err());
    }

    #[test]
    fn an_update_streams_its_lines_as_events_and_ends_with_one_more() {
        let scratch = TempDir::new("agents-harness-actions-update-").unwrap();
        let dir = &scratch.path;
        let claude = script(dir, "claude", "echo \"args: $@\"\necho warning >&2\nexit 0");
        let (sender, receiver) = mpsc::channel();
        assert!(update_command(
            "claude",
            &claude,
            crate::test_support::EVENT_LIMIT,
            sender,
            &mut BackgroundJob::new(None)
        ));
        let events = collect(&receiver);
        let texts: Vec<&str> = events.iter().map(|event| event.text.as_str()).collect();
        assert!(texts.contains(&"  args: update"), "{texts:?}");
        assert!(texts.contains(&"  warning"), "{texts:?}");
        let last = events.last().unwrap();
        assert_eq!((last.mark, last.tone), (Mark::Step, Some(Tone::Ok)), "{events:?}");
        assert!(last.text.contains("claude"), "{}", last.text);
        // The lines come before the end.
        assert_eq!(events.iter().filter(|event| event.mark == Mark::Step).count(), 1);
    }

    #[test]
    fn a_failing_update_ends_with_an_error_event_with_the_exit_code() {
        let scratch = TempDir::new("agents-harness-actions-failing-").unwrap();
        let dir = &scratch.path;
        let codex = script(dir, "codex", "echo 'nothing to do'\nexit 3");
        let (sender, receiver) = mpsc::channel();
        assert!(update_command(
            "codex",
            &codex,
            crate::test_support::EVENT_LIMIT,
            sender,
            &mut BackgroundJob::new(None)
        ));
        let events = collect(&receiver);
        let last = events.last().unwrap();
        assert_eq!(last.mark, Mark::Error, "{events:?}");
        assert!(last.text.contains('3') && last.text.contains("codex"), "{}", last.text);
        assert!(events.iter().any(|event| event.text == "  nothing to do"));
    }

    #[test]
    fn an_update_that_cannot_be_started_is_one_error_event_and_false() {
        let (sender, receiver) = mpsc::channel();
        let started = update_command(
            "ghost",
            Path::new("/nonexistent/agents-harness-ghost"),
            Duration::from_secs(5),
            sender,
            &mut BackgroundJob::new(None),
        );
        assert!(!started);
        let events = collect(&receiver);
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0].mark, Mark::Error);
    }

    #[test]
    fn an_update_that_never_ends_is_cut_off_at_the_limit() {
        let scratch = TempDir::new("agents-harness-actions-hang-").unwrap();
        let dir = &scratch.path;
        let claude = script(dir, "claude", "echo started\nsleep 600");
        let (sender, receiver) = mpsc::channel();
        assert!(update_command(
            "claude",
            &claude,
            Duration::from_millis(300),
            sender,
            &mut BackgroundJob::new(None)
        ));
        let events = collect(&receiver);
        assert_eq!(events.last().unwrap().mark, Mark::Error, "{events:?}");
        assert!(events.iter().any(|event| event.text == "  started"));
    }

    #[test]
    fn ssh_add_reports_cancel_failure_and_success_and_marks_the_agent_stale() {
        let scratch = TempDir::new("agents-harness-actions-sshadd-").unwrap();
        let dir = &scratch.path;
        let ok = script(dir, "ok", "exit 0");
        let bad = script(dir, "bad", "exit 1");
        // SIGKILL cannot be ignored, so the script ends by a signal whatever the test process inherited. A shell started
        // with SIGINT ignored (a background job of a shell does) cannot take the ignoring back, so `kill -INT $$` would end with 0.
        let killed = script(dir, "killed", "kill -KILL $$");
        assert_eq!(ssh_add_outcome(run_ssh_add(&ok)), Ok(()));
        assert!(ssh_add_outcome(run_ssh_add(&bad)).unwrap_err().contains('1'));
        assert!(ssh_add_outcome(run_ssh_add(&killed)).unwrap_err().contains("signal"));
        assert!(ssh_add_outcome(run_ssh_add(Path::new("/nonexistent/agents-harness-ssh-add"))).is_err());
    }

    fn event_of(update: Update) -> WatchEvent {
        match update {
            Update::Event(event) => event,
            other => panic!("{other:?}"),
        }
    }

    fn lines_of(count: usize) -> Receiver<Line> {
        let (sender, receiver) = mpsc::channel();
        for number in 0..count {
            sender
                .send(Line {
                    source: process::background::Source::Stdout,
                    text: format!("line{number}"),
                })
                .unwrap();
        }
        receiver
    }

    #[test]
    fn the_end_of_an_update_is_a_step_only_for_exit_code_zero() {
        let limit = Duration::from_secs(300);
        // Failing examples: a nonzero code, a signal, and the time limit each end with an error.
        let failed = event_of(end_event("codex", Some(3), false, limit));
        assert_eq!((failed.mark, failed.tone), (Mark::Error, None));
        assert!(
            failed.text.contains("codex") && failed.text.contains('3'),
            "{}",
            failed.text
        );
        let signalled = event_of(end_event("codex", None, false, limit));
        assert_eq!(signalled.mark, Mark::Error);
        assert!(signalled.text.contains("signal"), "{}", signalled.text);
        let timed_out = event_of(end_event("codex", None, true, limit));
        assert_eq!(timed_out.mark, Mark::Error);
        assert!(timed_out.text.contains("300"), "{}", timed_out.text);
        // The stop at the limit comes before a code the stopped child may have left.
        assert_eq!(event_of(end_event("codex", Some(1), true, limit)).text, timed_out.text);
        // Passing example: code 0 is a step, even when the limit was also reached.
        for timed_out in [false, true] {
            let done = event_of(end_event("codex", Some(0), timed_out, limit));
            assert_eq!((done.mark, done.tone), (Mark::Step, Some(Tone::Ok)));
            assert!(done.text.contains("codex"), "{}", done.text);
        }
    }

    #[test]
    fn the_notice_of_dropped_lines_exists_only_when_a_line_was_dropped() {
        assert!(dropped_event(0).is_none());
        let notice = event_of(dropped_event(5).unwrap());
        assert_eq!((notice.mark, notice.tone), (Mark::Info, Some(Tone::Dim)));
        assert!(notice.text.contains('5'), "{}", notice.text);
    }

    #[test]
    fn forwarding_stops_showing_lines_past_the_limit_and_counts_the_rest() {
        let (sender, receiver) = mpsc::channel();
        let mut tally = OutputTally::default();
        // Passing example: under the limit, every line is shown and none is counted.
        assert!(forward_lines(&lines_of(MAX_OUTPUT_LINES - 1), &sender, &mut tally));
        assert_eq!((tally.shown, tally.dropped), (MAX_OUTPUT_LINES - 1, 0));
        // Failing example: past the limit, only the lines up to it are shown, across calls.
        assert!(forward_lines(&lines_of(4), &sender, &mut tally));
        assert_eq!((tally.shown, tally.dropped), (MAX_OUTPUT_LINES, 3));
        assert_eq!(receiver.try_iter().count(), MAX_OUTPUT_LINES);
    }

    #[test]
    fn forwarding_reports_a_closed_receiver() {
        let (sender, receiver) = mpsc::channel();
        drop(receiver);
        let mut tally = OutputTally::default();
        // Failing example: a line cannot be sent. Passing example: with no line there is nothing to fail.
        assert!(forward_lines(&lines_of(0), &sender, &mut tally));
        assert!(!forward_lines(&lines_of(1), &sender, &mut tally));
    }
}
