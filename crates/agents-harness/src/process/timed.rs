//! Running a command until it ends or a time limit passes, with stdin closed, and collecting its output.

use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::{Done, Failure, STOP_GRACE, finish_both, keep_both, stop_group, text_of, wait_until};

/// Starts `program args` in `cwd` and cuts it off after `timeout` seconds. Stdin is closed. The output is read as UTF-8, and unreadable
/// bytes are replaced.
pub fn run(program: &Path, args: &[&str], cwd: &Path, timeout: u64) -> Result<Done, Failure> {
    run_with_env(program, args, cwd, timeout, &[])
}

/// `run()` with environment variables (overrides) added for the child.
pub fn run_with_env(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    timeout: u64,
    env: &[(&str, &str)],
) -> Result<Done, Failure> {
    let mut command = prepared(program, args, cwd, env);
    run_prepared(&mut command, Duration::from_secs(timeout)).map(into_done)
}

/// `run()` for a command that the user wrote in the settings and that may start children of its own: on timeout the whole process group is stopped, not only the
/// child (`run_prepared_group()`).
pub fn run_grouped(program: &Path, args: &[&str], cwd: &Path, timeout: u64) -> Result<Done, Failure> {
    run_grouped_with_env(program, args, cwd, timeout, &[])
}

/// `run_grouped()` with environment variables (overrides) added for the child.
pub fn run_grouped_with_env(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    timeout: u64,
    env: &[(&str, &str)],
) -> Result<Done, Failure> {
    let mut command = prepared(program, args, cwd, env);
    run_prepared_group(&mut command, Duration::from_secs(timeout)).map(into_done)
}

/// The `Command` of `run()`: arguments, directory, environment additions, and stdin closed.
fn prepared(program: &Path, args: &[&str], cwd: &Path, env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(env.iter().copied())
        .current_dir(cwd)
        .stdin(Stdio::null());
    command
}

/// The output of `Raw` as text (UTF-8, with unreadable bytes replaced).
fn into_done(raw: Raw) -> Done {
    Done {
        code: raw.code,
        stdout: text_of(raw.stdout),
        stderr: text_of(raw.stderr),
    }
}

/// The result of `run_prepared()`: the output stays as bytes.
pub struct Raw {
    /// Exit code. None when the process ended by a signal.
    pub code: Option<i32>,
    /// The number of the signal that ended the process. None when it ended by exit.
    pub signal: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Runs a prepared `Command` and cuts it off after `timeout`, reading its stdout and stderr to the end (`run_with_env()` and the git readers of `agents/template` and `doc` call it). The caller decides the program, arguments, directory,
/// environment, and **stdin** (a closed one, or a temporary file → `stdin_file`); this sets only stdout and stderr to pipes. The output is not converted, so a caller that needs
/// content as it is (a blob) gets bytes. On timeout the child is killed (not its process group). When the child ends within the limit but something it started holds the output pipe, the wait for the rest of the output stops `DRAIN_WAIT` after the end (what was in the pipe at the end is read first, however late the reader runs), and the exit code and the output read until then are returned (→ docs/decisions/hooks.md#道具が終わった後は出力の-pipe-を握る孫を待つ時間に上限を付け孫は止めずに残す).
pub fn run_prepared(command: &mut Command, timeout: Duration) -> Result<Raw, Failure> {
    collect(command, timeout, false)
}

/// `run_prepared()` for a command whose own children may outlive it (a formatter or a linter the user wrote in the settings, `bun run`, `cargo`). The child runs in a new
/// process group, and on timeout the whole group is stopped (SIGTERM, then SIGKILL after `STOP_GRACE`; `process::stop_group`), so what the child started does not stay without a
/// parent. The output stays apart as in `run_prepared()` (`group::run_group()` mixes it into one). Nothing else differs, so the timeout and the result are the same.
pub fn run_prepared_group(command: &mut Command, timeout: Duration) -> Result<Raw, Failure> {
    collect(command, timeout, true)
}

/// The body of `run_prepared()` and `run_prepared_group()`: `grouped` is whether the child gets a process group of its own that is stopped as a whole on timeout.
fn collect(command: &mut Command, timeout: Duration, grouped: bool) -> Result<Raw, Failure> {
    if grouped {
        command.process_group(0);
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Failure::Spawn)?;
    let readers = keep_both(&mut child, usize::MAX);
    let Some(status) = wait_until(&mut child, timeout) else {
        if grouped {
            // The child is reaped after the group is stopped (`stop_group` needs the unreaped pid).
            stop_group(child.id(), STOP_GRACE);
        } else {
            let _ = child.kill();
        }
        let _ = child.wait();
        return Err(Failure::Timeout);
    };
    let [out, err] = finish_both(readers);
    Ok(Raw {
        code: status.code(),
        signal: status.signal(),
        stdout: out.bytes,
        stderr: err.bytes,
    })
}

/// Of the results of `run()`, the one where "cannot be started" and "timed out" are made None.
pub fn run_with_timeout(program: &Path, args: &[&str], cwd: &Path, timeout: u64) -> Option<Done> {
    run(program, args, cwd, timeout).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::SIGKILL;
    use crate::process::test_exec::{scratch_with_sleeper, term_default};
    use crate::test_support::gone;
    use std::time::Instant;

    /// `run_prepared()` returns the output as it is (bytes that are not UTF-8 stay), with stderr kept apart.
    #[test]
    fn run_prepared_keeps_the_output_as_bytes() {
        let mut command = Command::new("sh");
        command
            .args(["-c", "printf '\\377\\n'; printf 'e' >&2; exit 3"])
            .stdin(Stdio::null());
        let raw = run_prepared(&mut command, crate::test_support::EVENT_LIMIT)
            .ok()
            .expect("started");
        assert_eq!(raw.code, Some(3));
        assert_eq!(raw.signal, None);
        assert_eq!(raw.stdout, b"\xff\n");
        assert_eq!(raw.stderr, b"e");
    }

    /// A child ended by a signal has no exit code and reports the signal number.
    #[test]
    fn run_prepared_reports_the_signal_that_ended_the_child() {
        let mut command = Command::new("sh");
        // SIGKILL cannot be ignored, so the child ends by a signal even when the test process was started with SIGTERM ignored.
        command.args(["-c", "kill -KILL $$"]).stdin(Stdio::null());
        let raw = run_prepared(&mut command, crate::test_support::EVENT_LIMIT)
            .ok()
            .expect("started");
        assert_eq!(raw.code, None);
        assert_eq!(raw.signal, Some(SIGKILL));
    }

    /// Passing example is above; a child that does not end within the limit is `Timeout`, and one that cannot be started is `Spawn`.
    #[test]
    fn run_prepared_times_out_and_reports_a_spawn_failure() {
        let mut slow = Command::new("sleep");
        slow.arg("600").stdin(Stdio::null());
        assert!(matches!(
            run_prepared(&mut slow, Duration::from_millis(100)),
            Err(Failure::Timeout)
        ));
        let mut missing = Command::new("/nonexistent/agents-harness-no-such-command");
        assert!(matches!(
            run_prepared(&mut missing, Duration::from_secs(1)),
            Err(Failure::Spawn(_))
        ));
    }

    /// A timeout of `run_prepared_group()` stops what the child started, and `run_prepared()` still stops only the child. Passing example: a child that ends within the limit
    /// returns its output and is not stopped.
    #[test]
    fn run_prepared_group_stops_what_the_child_started_and_run_prepared_does_not() {
        let (_base, sleeper) = scratch_with_sleeper("timed-group");
        let script = format!("\"{}\" 600; echo unreachable", sleeper.display());
        let command = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]).stdin(Stdio::null());
            term_default(&mut command);
            command
        };
        // Passing example: within the limit, the output comes back and the exit code is kept.
        let raw = run_prepared_group(
            &mut command("echo out; echo err >&2; exit 3"),
            crate::test_support::EVENT_LIMIT,
        )
        .ok()
        .expect("started");
        assert_eq!(
            (raw.code, raw.stdout.as_slice(), raw.stderr.as_slice()),
            (Some(3), &b"out\n"[..], &b"err\n"[..])
        );
        // Failing example: the sleeper that the sh started goes with it.
        assert!(matches!(
            run_prepared_group(&mut command(&script), Duration::from_millis(300)),
            Err(Failure::Timeout)
        ));
        assert!(gone(&sleeper), "the process the child started stayed");
        // `run_prepared()` kills only the child, as before (the sleeper is the case the group version exists for). It is stopped by hand here.
        assert!(matches!(
            run_prepared(&mut command(&script), Duration::from_millis(300)),
            Err(Failure::Timeout)
        ));
        assert!(
            crate::test_support::appears(&sleeper),
            "run_prepared stopped more than the child"
        );
        let _ = Command::new("pkill").arg("-KILL").arg("-f").arg(&sleeper).status();
        assert!(gone(&sleeper));
    }

    /// A command that ended within the limit returns within `DRAIN_WAIT` of its end even when something it started holds the output pipe: the exit code and the output read until then
    /// come back, and it is not a `Timeout`. Passing example: an output with no holder, larger than a pipe buffer, is read to the end as before.
    #[test]
    fn a_grandchild_that_holds_the_pipe_does_not_hold_the_caller_past_the_drain_wait() {
        let (_base, sleeper) = scratch_with_sleeper("timed-holder");
        let command = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]).stdin(Stdio::null());
            term_default(&mut command);
            command
        };
        // The sleeper keeps the stdout and stderr of the sh, which is why the pipes stay open after the sh exits.
        let holder = format!("echo out; echo err >&2; \"{}\" 600 & exit 3", sleeper.display());
        // The limit of the run is past EVENT_LIMIT too: a call that waited for it would fail the check below.
        let timeout = Duration::from_secs(600);
        for grouped in [false, true] {
            let started = Instant::now();
            let raw = if grouped {
                run_prepared_group(&mut command(&holder), timeout)
            } else {
                run_prepared(&mut command(&holder), timeout)
            }
            .ok()
            .expect("the command ended within the limit");
            assert!(
                started.elapsed() < crate::test_support::EVENT_LIMIT,
                "grouped={grouped}: the caller waited for the holder of the pipe"
            );
            assert_eq!(
                (raw.code, raw.stdout.as_slice(), raw.stderr.as_slice()),
                (Some(3), &b"out\n"[..], &b"err\n"[..]),
                "grouped={grouped}"
            );
            // The holder is left running (a command that ended on its own is not a reason to stop what it started). It is stopped by hand here.
            assert!(
                crate::test_support::appears(&sleeper),
                "grouped={grouped}: the holder was stopped"
            );
            let _ = Command::new("pkill").arg("-KILL").arg("-f").arg(&sleeper).status();
            assert!(gone(&sleeper));
        }
        let whole = "head -c 300000 /dev/zero | tr '\\0' x; head -c 300000 /dev/zero | tr '\\0' y >&2";
        for grouped in [false, true] {
            let raw = if grouped {
                run_prepared_group(&mut command(whole), timeout)
            } else {
                run_prepared(&mut command(whole), timeout)
            }
            .ok()
            .expect("started");
            assert_eq!(
                (raw.stdout.len(), raw.stderr.len()),
                (300_000, 300_000),
                "grouped={grouped}: the output was cut"
            );
        }
    }
}
