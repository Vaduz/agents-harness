//! Running a command to its end while turning its output into events.
//!
//! **A child's output is never passed straight through.** Anything written directly to stdout breaks through the frame that is redrawn every second, so each line becomes one
//! event **as it arrives**: an install that includes a download takes tens of seconds, and printing at the end would leave the screen silent for all of it. Lines are
//! flattened first (`clean_output_line`: ANSI escapes and `\r` redraws), blank ones are dropped, and at most `MAX_OUTPUT_LINES` are shown with one line saying how many
//! were not (the events are appended to a file and the watcher runs for days, so a runaway command must not go into it whole).
//!
//! This is the runner's "stream" form (`process::background::stream`), used for `<package manager> install`, the build and preparation scripts, the commands of a server that is not
//! spawned by the harness, and the afterPull commands. It **waits** for the end, so it runs on a thread of its own, never on the screen loop.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use crate::msg;
use crate::process::background::{Followed, Line};
use crate::process::{self};
use crate::watch::core::output_cap::OutputTally;
use crate::watch::core::script_server::clean_output_line;
use crate::watch::core::section::Update;
use crate::watch::core::types::event::{Mark, Tone, WatchEvent};
use crate::watch::io::mise_env;

/// Reports one event. The screen has a single outlet, and anything printed around it is scrolled away by the next redraw.
pub type Emit = Arc<dyn Fn(Mark, String, Option<Tone>) + Send + Sync>;

/// An outlet that turns what a worker says into events on the screen loop's channel, timed by `now_ms` when they are said.
pub fn emit_to(updates: &mpsc::Sender<Update>, now_ms: fn() -> i64) -> Emit {
    let updates = updates.clone();
    Arc::new(move |mark, text, tone| {
        let _ = updates.send(Update::Event(WatchEvent {
            at_ms: now_ms(),
            mark,
            text,
            tone,
        }));
    })
}

/// Ten minutes: the cap the watcher's other long-running children get.
const STEP_TIMEOUT: Duration = Duration::from_mins(10);

/// How a command ended: whether it worked, and what to say if it did not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepResult {
    pub ok: bool,
    pub detail: Option<String>,
}

impl StepResult {
    fn failed(detail: String) -> StepResult {
        StepResult {
            ok: false,
            detail: Some(detail),
        }
    }
}

/// One row of a command's output as an event. The glyph is the neutral one: this is neither a step nor a warning, only a copy, indented to hang under the line that
/// said the command started.
fn emit_output(emit: &Emit, line: &str) {
    emit(Mark::Info, format!("  {line}"), Some(Tone::Dim));
}

/// Runs `program args` in `cwd` and waits for it, one event per line of output. Never panics: a command that is not installed is an ordinary mistake and belongs in
/// the log, not in a stack trace. `timeout` stops the whole process group.
pub fn stream_command(program: &str, args: &[String], cwd: &Path, timeout: Duration, emit: &Emit) -> StepResult {
    let (sender, lines) = mpsc::channel::<Line>();
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd);
    mise_env::apply(&mut command, cwd, emit);
    let mut streaming = match process::background::stream(&mut command, sender) {
        Ok(streaming) => streaming,
        Err(error) => return StepResult::failed(error.to_string()),
    };
    let mut tally = OutputTally::default();
    let mut take = |lines: &mpsc::Receiver<Line>| {
        while let Ok(line) = lines.try_recv() {
            let cleaned = clean_output_line(&line.text);
            if cleaned.trim().is_empty() {
                continue;
            }
            if tally.admit() {
                emit_output(emit, &cleaned);
            }
        }
    };
    let followed = streaming.follow(timeout, || {
        take(&lines);
        true
    });
    let Followed { code, timed_out } = followed.unwrap_or(Followed {
        code: None,
        timed_out: false,
    });
    if timed_out {
        take(&lines);
    }
    let dropped = tally.dropped;
    if dropped > 0 {
        emit(
            Mark::Info,
            msg!(
                "watch.step.more_lines",
                "  ... あと {count} 行は出さない",
                count = dropped
            ),
            Some(Tone::Dim),
        );
    }
    match (code, timed_out) {
        (Some(0), _) => StepResult { ok: true, detail: None },
        (_, true) => StepResult::failed(msg!(
            "watch.step.timed_out",
            "{seconds} 秒で終わらず停止した",
            seconds = timeout.as_secs()
        )),
        (Some(code), false) => StepResult::failed(msg!("watch.step.exited", "終了コード {code}", code = code)),
        (None, false) => StepResult::failed(msg!("watch.step.signalled", "signal で終わった")),
    }
}

/// Runs a command to its end, one event per line of output. A trait so a test can see what would have run.
pub trait StepRunner: Send + Sync {
    fn run(&self, program: &str, args: &[String], cwd: &Path, emit: &Emit) -> StepResult;
}

/// The real runner: the runner's "stream" form with the ten-minute cap.
pub struct StreamSteps;

impl StepRunner for StreamSteps {
    fn run(&self, program: &str, args: &[String], cwd: &Path, emit: &Emit) -> StepResult {
        stream_command(program, args, cwd, STEP_TIMEOUT, emit)
    }
}

/// What the tests of the servers share: an outlet that keeps what it was told.
#[cfg(test)]
pub mod testing {
    use super::Emit;
    use crate::watch::core::types::event::Mark;
    use std::sync::{Arc, Mutex};

    /// The rows an outlet was given: (mark, text).
    pub type Seen = Arc<Mutex<Vec<(Mark, String)>>>;

    pub fn collecting() -> (Emit, Seen) {
        let seen: Seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let emit: Emit = Arc::new(move |mark, text, _| sink.lock().unwrap().push((mark, text)));
        (emit, seen)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::collecting;
    use super::*;
    use crate::watch::core::output_cap::MAX_OUTPUT_LINES;
    use std::time::Instant;

    fn sh(script: &str, timeout: Duration, emit: &Emit) -> StepResult {
        stream_command(
            "sh",
            &["-c".to_string(), script.to_string()],
            Path::new("."),
            timeout,
            emit,
        )
    }

    #[test]
    fn each_cleaned_line_is_an_event_and_blank_ones_are_dropped() {
        let (emit, seen) = collecting();
        let done = sh(
            "printf 'one\\n\\n\\033[32mtwo\\033[0m\\n[#   ] 10%%\\r[####] 100%%\\n'; echo err >&2",
            crate::test_support::EVENT_LIMIT,
            &emit,
        );
        assert_eq!(done, StepResult { ok: true, detail: None });
        let lines: Vec<String> = seen.lock().unwrap().iter().map(|(_, text)| text.clone()).collect();
        assert!(lines.contains(&"  one".to_string()), "{lines:?}");
        assert!(lines.contains(&"  two".to_string()), "{lines:?}");
        assert!(lines.contains(&"  [####] 100%".to_string()), "{lines:?}");
        assert!(lines.contains(&"  err".to_string()), "{lines:?}");
        assert!(lines.iter().all(|line| line.trim() != ""), "{lines:?}");
    }

    #[test]
    fn a_step_runs_in_the_environment_mise_resolves_when_there_is_a_mise() {
        let dir = crate::tempdir::TempDir::new("watch-step-mise-").expect("tempdir");
        let mise = crate::mise_env::fake_mise(&dir.path);
        // Failing example: no mise (as on a machine without it), and the variable is not there.
        let (emit, seen) = collecting();
        assert!(sh("echo \"[$MISE_TEST_VAR]\"", crate::test_support::EVENT_LIMIT, &emit).ok);
        assert_eq!(
            seen.lock()
                .unwrap()
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            ["  []"]
        );
        // Passing example: the same step with a mise on PATH gets what it resolved.
        let (emit, seen) = collecting();
        assert!(
            crate::mise_env::with_mise(&mise, || sh(
                "echo \"[$MISE_TEST_VAR]\"",
                crate::test_support::EVENT_LIMIT,
                &emit
            ))
            .ok
        );
        assert_eq!(
            seen.lock()
                .unwrap()
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            ["  [resolved-by-mise]"]
        );
    }

    #[test]
    fn a_failure_carries_the_exit_code_and_a_missing_command_carries_the_reason() {
        let (emit, _seen) = collecting();
        let failed = sh("exit 3", crate::test_support::EVENT_LIMIT, &emit);
        assert!(!failed.ok);
        assert!(failed.detail.as_deref().unwrap_or("").contains('3'), "{failed:?}");
        let missing = stream_command(
            "no-such-command-here",
            &[],
            Path::new("."),
            crate::test_support::EVENT_LIMIT,
            &emit,
        );
        assert!(!missing.ok && missing.detail.is_some());
    }

    #[test]
    fn output_over_the_cap_is_announced_once_and_a_slow_command_is_stopped() {
        let (emit, seen) = collecting();
        let done = sh(
            "i=0; while [ $i -lt 230 ]; do echo line$i; i=$((i+1)); done",
            crate::test_support::EVENT_LIMIT,
            &emit,
        );
        assert!(done.ok);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), MAX_OUTPUT_LINES + 1, "the cap and one line about the rest");
        assert!(seen.last().unwrap().1.contains("30"), "{:?}", seen.last());
        drop(seen);
        let (emit, _seen) = collecting();
        let began = Instant::now();
        let slow = sh("sleep 600", Duration::from_millis(300), &emit);
        assert!(!slow.ok);
        assert!(began.elapsed() < crate::test_support::EVENT_LIMIT);
    }
}
