//! How doctor starts an external process and reads its result, and where the records of the host's sessions are read.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::root;
use crate::data;
use crate::msg;
use crate::pin;

/// The root under which the records of the host's sessions are read (C01). It is `root()`, except in a test that runs
/// every process as a timeout: those tests give an empty directory, so the clone's own record (which changes with every
/// session) does not decide the result.
pub fn record_root() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = RECORD_ROOT.with(|slot| slot.borrow().clone()) {
        return dir;
    }
    root().to_path_buf()
}

/// The result of an external process.
pub struct Ran {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    /// True only when the process was cut off at the upper limit. A process that could not be launched, or that itself
    /// ended with 127, is false (the code is 127 for all three, so only this field tells them apart).
    pub timed_out: bool,
}

impl Ran {
    /// A process that could not be launched (or an argument error before launching): 127 and the reason.
    pub fn not_launched(why: String) -> Ran {
        Ran {
            code: 127,
            stdout: String::new(),
            stderr: why,
            timed_out: false,
        }
    }
}

/// The upper limit (seconds) for waiting on an external process.
pub(super) const RUN_TIMEOUT: u64 = 60;

/// Launches an external process with argv (it is not interpreted by a shell. Standard input is closed). If it cannot be
/// launched, it gives 127 and the reason. If it times out, it gives 127 and `timed_out` (a caller must look at
/// `timed_out` before it reads the code, since a launch failure and a real 127 are 127 too). If it ended by a signal, it
/// gives the negative signal number.
///
/// This runner takes the argv of any program: a `git` that a caller names as `argv[0]` is an argument, not a start by the git wrapper. It is the exception of the wrapper for the doctor's own runner (its
/// limit, its `timed_out`, and the standard error kept as evidence; → docs/decisions/architecture.md#git-の起動と-git_-を外す規則は-processgit-の-1-か所に置く).
pub fn run(argv: &[&str], cwd: &Path) -> Ran {
    run_with(argv, cwd, None, &[], false)
}

/// `run()` with standard input and overrides of environment variables added. If standard input is None, it is closed.
/// With `strip_git`, the GIT_* environment variables are not passed (when launching in a temporary repository, so that
/// the original repo is not touched even if it is launched from inside a git hook).
pub fn run_with(argv: &[&str], cwd: &Path, stdin: Option<&str>, env: &[(&str, String)], strip_git: bool) -> Ran {
    run_limited(
        &Launch {
            argv,
            cwd,
            stdin,
            env,
            strip_git,
        },
        RUN_TIMEOUT,
    )
}

/// What `run_with()` is asked to start: the arguments of `run_with()`, which travel together to `run_limited()`.
#[derive(Clone, Copy)]
struct Launch<'a> {
    argv: &'a [&'a str],
    cwd: &'a Path,
    stdin: Option<&'a str>,
    env: &'a [(&'a str, String)],
    strip_git: bool,
}

#[cfg(test)]
thread_local! {
    /// True while a unit test makes every process that `run_with()` would start end as a timeout, so that an item can be
    /// run in its real clone and shown to treat a timeout as one (nothing waits 60 seconds).
    static ALL_TIME_OUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };

    /// The directory `record_root()` gives while `ALL_TIME_OUT` is on (an empty one: no session has left a record).
    static RECORD_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Runs `body` with every process of `run_with()` timing out (the thread's own; it is restored afterwards).
#[cfg(test)]
pub fn with_every_process_timing_out<T>(body: impl FnOnce() -> T) -> T {
    let empty = crate::tempdir::TempDir::new("doctor-no-record").expect("temp directory");
    ALL_TIME_OUT.with(|flag| flag.set(true));
    RECORD_ROOT.with(|slot| *slot.borrow_mut() = Some(empty.path.clone()));
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
    RECORD_ROOT.with(|slot| *slot.borrow_mut() = None);
    ALL_TIME_OUT.with(|flag| flag.set(false));
    out.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
}

/// `run_with()` with the upper limit (seconds) given by the caller (the tests pass a short one).
fn run_limited(launch: &Launch, limit: u64) -> Ran {
    let Launch {
        argv,
        cwd,
        stdin,
        env,
        strip_git,
    } = *launch;
    let failed = Ran::not_launched;
    #[cfg(test)]
    if ALL_TIME_OUT.with(std::cell::Cell::get) {
        return Ran {
            timed_out: true,
            ..failed(format!("Command {argv:?} timed out after {limit} seconds"))
        };
    }
    let Some((program, args)) = argv.split_first() else {
        return failed(String::new());
    };
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd);
    if strip_git {
        crate::process::git::remove_git_variables(&mut command);
    }
    for (key, value) in env {
        command.env(key, value);
    }
    // Standard input is passed from a temporary file (so that the parent does not end silently with SIGPIPE even if the
    // child ends without reading. →
    // docs/decisions/architecture.md#子の標準入力にはパイプでなく一時ファイルを開いて渡す).
    let input = match stdin.map(|text| crate::stdin_file::stdin_with(text.as_bytes())) {
        None => Stdio::null(),
        Some(Ok(input)) => input,
        Some(Err(err)) => {
            return failed(msg!(
                "doctor.stdin_file",
                "標準入力の一時ファイルを作れない: {err}",
                err = err
            ));
        }
    };
    command.stdin(input);
    let raw = match crate::process::timed::run_prepared_group(&mut command, std::time::Duration::from_secs(limit)) {
        Ok(raw) => raw,
        Err(crate::process::Failure::Spawn(err)) => return failed(err.to_string()),
        Err(crate::process::Failure::Timeout) => {
            return Ran {
                timed_out: true,
                ..failed(format!("Command {argv:?} timed out after {limit} seconds"))
            };
        }
    };
    Ran {
        timed_out: false,
        code: raw.code.or_else(|| raw.signal.map(|signal| -signal)).unwrap_or(1),
        stdout: String::from_utf8_lossy(&raw.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&raw.stderr).into_owned(),
    }
}

/// Whether git tracks it (`git ls-files --error-unmatch` exits 0 only for a tracked path). A git that does not end in time
/// is `Err` with the process as the reader would type it: whether the path is tracked is not known then, so a caller must
/// not read it as "not tracked".
pub fn tracked(rel: &str) -> Result<bool, String> {
    let ran = run(&["git", "ls-files", "--error-unmatch", "--", rel], root());
    if ran.timed_out {
        return Err(format!("git ls-files --error-unmatch -- {rel}"));
    }
    Ok(ran.code == 0)
}

/// The subcommands of this executable (shown in evidence as checker, runner, and so on).
pub fn own_command(sub: &str) -> String {
    let exe = pin::exe::current_exe().map_or_else(|| data::EXECUTABLE.to_string(), |path| path.display().to_string());
    format!("{exe} {sub}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // A process cut off at the limit, a process that ended with 127 by itself, and a process that could not be launched all
    // have code 127; only the cut-off one has `timed_out` (a real wait of 1 second, with a limit of 1 second).
    #[test]
    fn a_timeout_is_told_apart_from_a_real_127_and_from_a_launch_failure() {
        let cwd = std::env::temp_dir();
        let limited = |argv: &[&str]| {
            run_limited(
                &Launch {
                    argv,
                    cwd: &cwd,
                    stdin: None,
                    env: &[],
                    strip_git: false,
                },
                1,
            )
        };
        let slow = limited(&["sleep", "5"]);
        assert_eq!((slow.code, slow.timed_out), (127, true));
        let real = limited(&["sh", "-c", "exit 127"]);
        assert_eq!((real.code, real.timed_out), (127, false));
        let absent = limited(&["/nonexistent/doctor-tool"]);
        assert_eq!((absent.code, absent.timed_out), (127, false));
        assert!(!absent.stderr.is_empty());
        let done = limited(&["true"]);
        assert_eq!((done.code, done.timed_out), (0, false));
    }

    // Failing example: what the process cut off at the limit started goes with it (a sh that waits for a sleeper). Passing example: a process that ends within the limit
    // is not stopped (the test above).
    #[test]
    fn a_timeout_stops_what_the_process_started() {
        let (_base, sleeper) = crate::process::test_exec::scratch_with_sleeper("doctor-spawn");
        let script = format!("\"{}\" 600; echo unreachable", sleeper.display());
        let cwd = std::env::temp_dir();
        let slow = run_limited(
            &Launch {
                argv: &["sh", "-c", &script],
                cwd: &cwd,
                stdin: None,
                env: &[],
                strip_git: false,
            },
            1,
        );
        assert!(slow.timed_out);
        assert!(
            crate::test_support::gone(&sleeper),
            "the process the cut off one started stayed"
        );
    }
}
