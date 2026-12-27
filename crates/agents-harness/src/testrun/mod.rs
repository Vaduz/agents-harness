//! Every test executable of the workspace, several at a time, for this repository's own check
//! (→ docs/decisions/languages.md#check---harness-のテストは実行ファイルを-8-個ずつ同時に回す).
//!
//! `cargo test` builds and runs the executables one after another, and most of the time the tests wait. Here cargo builds them and hands over, for each, the
//! working directory and environment it would give it (`cargo`, `record`), and the harness runs them (`pool`).

mod cargo;
mod child;
mod interrupt;
mod order;
mod pool;
mod record;
mod report;

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub use child::Stop;
pub use interrupt::Guard;
pub use record::command as record_command;

use crate::languages::toolchain::{output_of, toolchain};
use crate::{msg, pin, tempdir};

/// How many executables run at the same time, and how many tests each runs at the same time. Fixed numbers: several clones run the check at the same time on
/// one machine, and tests that wait with a limit fail when it is overloaded.
const JOBS: usize = 8;
const THREADS: usize = 8;
/// The limit of one build and run (seconds).
const RUN_TIMEOUT: u64 = 1800;

/// One build and run.
pub struct Request<'a> {
    pub root: &'a Path,
    /// The harness that cargo starts in place of each executable.
    pub recorder: PathBuf,
    /// Variables of the build, on top of this process's.
    pub env: Vec<(String, OsString)>,
    /// Variables that the tests get as this process has them, whatever the build sets.
    pub restore: &'a [&'a str],
    /// The file that keeps the order (`order`), under the target directory.
    pub times: Option<PathBuf>,
    pub deadline: Instant,
}

/// The harness that is running now.
pub fn recorder() -> PathBuf {
    pin::exe::current_exe()
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from("harness"))
}

/// The deadline of a run that starts now.
pub fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(RUN_TIMEOUT)
}

/// The target directory of cargo, as `cargo metadata` says it.
pub fn target_dir(root: &Path) -> Option<PathBuf> {
    let mut metadata = toolchain("cargo");
    metadata.args(["metadata", "--no-deps", "--format-version", "1"]);
    let metadata: serde_json::Value = serde_json::from_str(&output_of(root, metadata)?).ok()?;
    Some(PathBuf::from(metadata["target_directory"].as_str()?))
}

/// The signal that has arrived while a `Guard` is held.
pub fn interrupted() -> Option<i32> {
    interrupt::received()
}

/// Why a step beside the tests gave no result.
pub enum Unfinished {
    Io(io::Error),
    Timeout,
    Signal(i32),
}

/// Runs a step beside the tests to its end, in a process group of its own and with its output kept, and ends the group as the tests are ended: on a signal or
/// at the deadline. The caller holds a `Guard`.
pub fn step(command: &mut Command, deadline: Instant) -> Result<Output, Unfinished> {
    let work = tempdir::TempDir::new("agents-harness-step-").map_err(Unfinished::Io)?;
    let (out, err) = (work.path.join("out"), work.path.join("err"));
    command
        .stdin(Stdio::null())
        .stdout(fs::File::create(&out).map_err(Unfinished::Io)?)
        .stderr(fs::File::create(&err).map_err(Unfinished::Io)?)
        .process_group(0);
    let mut child = command.spawn().map_err(Unfinished::Io)?;
    let status = child::wait(&mut child, deadline).map_err(|stop| match stop {
        Stop::Timeout => Unfinished::Timeout,
        Stop::Signal(signal) => Unfinished::Signal(signal),
    })?;
    Ok(Output {
        status,
        stdout: fs::read(out).map_err(Unfinished::Io)?,
        stderr: fs::read(err).map_err(Unfinished::Io)?,
    })
}

/// Prints a line while the run's signals are held. A write that fails does not stop here: the reader is gone, and the signal that said so ends the run.
pub fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// Says why the run was ended and returns its exit code.
pub fn stopped(stop: Stop) -> i32 {
    match stop {
        Stop::Timeout => {
            say(&format!(
                "✗ {}",
                msg!(
                    "testrun.timeout",
                    "テストが {seconds} 秒で終わらなかった",
                    seconds = RUN_TIMEOUT
                )
            ));
            1
        }
        Stop::Signal(signal) => {
            say(&format!(
                "✗ {}",
                msg!(
                    "testrun.interrupted",
                    "シグナル {signal} を受けて打ち切った",
                    signal = signal
                )
            ));
            128 + signal
        }
    }
}

/// Builds and runs, printing as it goes, and returns the exit code: 0 when every executable passed. The caller holds a `Guard`.
pub fn run(request: &Request) -> i32 {
    let Ok(work) = tempdir::TempDir::new("agents-harness-test-") else {
        say(&format!(
            "✗ {}",
            msg!("testrun.no_work_dir", "一時ディレクトリを作れない")
        ));
        return 1;
    };
    let mut tests = match cargo::build(request, &work.path, request.deadline) {
        Ok(tests) => tests,
        Err(cargo::Unbuilt::Failed(why)) => {
            say(&format!("✗ {why}"));
            return 1;
        }
        Err(cargo::Unbuilt::Stopped(stop)) => return stopped(stop),
    };
    if let Some(file) = &request.times {
        order::sort(&mut tests, file);
    }
    let limits = pool::Limits {
        jobs: JOBS,
        threads: THREADS,
        deadline: request.deadline,
    };
    let outcomes = match pool::run(tests, &work.path, &limits, &mut std::io::stdout()) {
        Ok(outcomes) => outcomes,
        Err(stop) => return stopped(stop),
    };
    if let Some(file) = &request.times {
        order::save(file, &outcomes);
    }
    say(&report::summary(&outcomes));
    i32::from(!outcomes.iter().all(pool::Outcome::passed))
}

/// `harness __test-run`: the run without measurement.
pub fn plain_command(root: &Path) -> i32 {
    let _guard = Guard::new();
    run(&Request {
        root,
        recorder: recorder(),
        env: Vec::new(),
        restore: &[],
        times: target_dir(root).map(|dir| dir.join("harness-test-times.tsv")),
        deadline: deadline(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ended_run_fails_and_a_signal_keeps_its_number_in_the_code() {
        assert_eq!(stopped(Stop::Timeout), 1);
        assert_eq!(stopped(Stop::Signal(15)), 128 + 15);
    }
}
