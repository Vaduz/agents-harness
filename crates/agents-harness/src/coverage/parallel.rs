//! The Rust measurement with the test executables run several at a time (`--parallel`, for this repository's own check): the tool gives the environment of an
//! instrumented build (`show-env`), `crate::testrun` builds and runs under it, and the tool writes the report. The directory of the build, and the cleaning
//! before it, are the ones of the one-command form.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::languages::toolchain::toolchain;
use crate::testrun::{self, Stop, Unfinished};
use crate::{msg, process, pyshlex};

/// What the measuring build sets and the tests of the one-command form do not see.
const BUILD_ONLY: [&str; 4] = [
    "CARGO_TARGET_DIR",
    "CARGO_LLVM_COV_SHOW_ENV",
    "CARGO_LLVM_COV_TARGET_DIR",
    "CARGO_LLVM_COV_BUILD_DIR",
];

/// The `export NAME=value` lines of `show-env --sh`.
fn exports(text: &str) -> Vec<(String, OsString)> {
    text.lines()
        .filter_map(|line| {
            let words = pyshlex::split(line.strip_prefix("export ")?).ok()?;
            let (name, value) = words.first()?.split_once('=')?;
            Some((name.to_string(), OsString::from(value)))
        })
        .collect()
}

/// `cargo llvm-cov <args>` from `root` under `env`.
fn tool(root: &Path, env: &[(String, OsString)], args: &[&str], output: Option<&Path>) -> Command {
    let mut command = toolchain("cargo");
    command.arg("llvm-cov").args(args);
    if let Some(output) = output {
        command.arg(output);
    }
    command.envs(env.iter().map(|(key, value)| (key, value)));
    process::git::remove_git_variables(&mut command);
    command.current_dir(root);
    command
}

/// Runs a step of the tool to its end and returns what it printed. The exit code when it failed or the run was ended, after saying which.
fn step(mut command: Command, name: &str) -> Result<Vec<u8>, i32> {
    let why = match testrun::step(&mut command, Instant::now() + Duration::from_secs(STEP_TIMEOUT)) {
        Ok(done) if done.status.success() => return Ok(done.stdout),
        Ok(done) => String::from_utf8_lossy(&done.stderr).into_owned(),
        Err(Unfinished::Signal(signal)) => return Err(testrun::stopped(Stop::Signal(signal))),
        Err(Unfinished::Timeout) => "timeout".to_string(),
        Err(Unfinished::Io(err)) => err.to_string(),
    };
    testrun::say(&format!(
        "✗ {}",
        msg!(
            "coverage.step_failed",
            "cargo llvm-cov {name} が失敗した: {why}",
            name = name,
            why = why.trim()
        )
    ));
    Err(1)
}

/// The upper limit of one step of the tool other than the tests (seconds).
const STEP_TIMEOUT: u64 = 600;

/// The directory the one-command form builds in; `cargo_target` is cargo's own.
fn build_dir(root: &Path, cargo_target: &Path) -> PathBuf {
    match std::env::var_os("CARGO_LLVM_COV_TARGET_DIR").filter(|dir| !dir.is_empty()) {
        Some(dir) => root.join(dir),
        None => cargo_target.join("llvm-cov-target"),
    }
}

/// Runs the tests under measurement and writes the lcov report to `output`. The exit code when there is no report: a test or a step failed, or the run was
/// ended.
pub(super) fn measure(root: &Path, output: &Path) -> Result<(), i32> {
    let _guard = testrun::Guard::new();
    let Some(cargo_target) = testrun::target_dir(root) else {
        testrun::say(&format!(
            "✗ {}",
            msg!("coverage.no_target_dir", "cargo の target ディレクトリが分からない")
        ));
        return Err(1);
    };
    let target = build_dir(root, &cargo_target).into_os_string();
    let mut env = vec![("CARGO_TARGET_DIR".to_string(), target)];
    if std::env::var_os("CARGO_PROFILE_DEV_DEBUG").is_none() {
        env.push(("CARGO_PROFILE_DEV_DEBUG".to_string(), "0".into()));
    }
    let shown = step(tool(root, &env, &["show-env", "--sh"], None), "show-env")?;
    let shown = exports(&String::from_utf8_lossy(&shown));
    if shown.is_empty() {
        testrun::say(&format!(
            "✗ {}",
            msg!("coverage.no_show_env", "cargo llvm-cov show-env の出力を読めない")
        ));
        return Err(1);
    }
    env.extend(shown);
    // The one-command form starts by cleaning the workspace: raw files of an interrupted run would count as lines that ran.
    step(tool(root, &env, &["clean", "--workspace"], None), "clean")?;
    let code = testrun::run(&testrun::Request {
        root,
        recorder: testrun::recorder(),
        env: env.clone(),
        restore: &BUILD_ONLY,
        times: Some(cargo_target.join("harness-test-times-coverage.tsv")),
        deadline: testrun::deadline(),
    });
    if code != 0 {
        return Err(code);
    }
    step(
        tool(root, &env, &["report", "--lcov", "--output-path"], Some(output)),
        "report",
    )?;
    // A signal that arrived as the last step ended: the handlers are still held, so nothing else would act on it.
    match testrun::interrupted() {
        Some(signal) => Err(testrun::stopped(Stop::Signal(signal))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_lines_are_read_with_their_quoting() {
        let text = "info: x\nexport A='/a b/%p.profraw'\nexport B=1\nexport C='it'\\''s'\n";
        let read = exports(text);
        let expected = [("A", "/a b/%p.profraw"), ("B", "1"), ("C", "it's")];
        assert_eq!(
            read,
            expected.map(|(name, value)| (name.to_string(), OsString::from(value)))
        );
        assert!(exports("nothing here\n").is_empty());
    }
}
