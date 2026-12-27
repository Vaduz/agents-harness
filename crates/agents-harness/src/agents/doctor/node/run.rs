//! Running one listed check: how it is run (a registered command or the bundled checker), and what running it came to.

use crate::agents::doctor::common::root;

/// How many seconds one check may run before doctor stops waiting (a larger limit than the 60 seconds of the other external processes: the
/// checkers read every tracked file).
pub(super) const RUN_TIMEOUT: u64 = 120;

/// How a listed check is run: the command registered in `[node.commands]`, or the bundled checker (`harness <name>` with no arguments).
pub(super) enum How {
    Registered(String),
    Bundled,
}

/// What running (or not running) one listed check came to.
pub(super) enum Outcome {
    /// The bundled checker is not in the package, so it is not run.
    NoScript,
    /// The clone has no `node_modules` (the dependencies are not installed), so it is not run.
    NoModules,
    /// It ended: the exit code, the elapsed milliseconds, and the output (standard output and then standard error).
    Ran {
        code: i32,
        elapsed_ms: u128,
        output: String,
    },
    /// It did not end within `RUN_TIMEOUT`.
    TimedOut,
}

/// Runs one listed check and returns what came of it. The bundled checker that is not in the package, and a clone without `node_modules`, are not
/// run. The command is `/bin/sh -c` for a registered one (`node_checks::registered_shell`), and this executable's `<name>` for the bundled one; standard input is
/// closed and `GIT_*` is not passed (doctor can run inside a git hook).
pub(super) fn execute(name: &str, how: &How, exists: bool) -> Outcome {
    let root = root();
    if matches!(how, How::Bundled) && !exists {
        return Outcome::NoScript;
    }
    if !root.join("node_modules").is_dir() {
        return Outcome::NoModules;
    }
    let mut command = match how {
        How::Registered(text) => crate::node_checks::registered_shell(name, text, root, &[]),
        How::Bundled => {
            let mut command = std::process::Command::new(
                crate::pin::exe::current_exe().unwrap_or_else(|| std::path::PathBuf::from("harness")),
            );
            command.arg(name).current_dir(root);
            command
        }
    };
    crate::process::git::remove_git_variables(&mut command);
    command.stdin(std::process::Stdio::null());
    let started = std::time::Instant::now();
    match crate::process::timed::run_prepared_group(&mut command, std::time::Duration::from_secs(RUN_TIMEOUT)) {
        Ok(raw) => Outcome::Ran {
            code: raw.code.or_else(|| raw.signal.map(|signal| -signal)).unwrap_or(1),
            elapsed_ms: started.elapsed().as_millis(),
            output: format!(
                "{}{}",
                String::from_utf8_lossy(&raw.stdout),
                String::from_utf8_lossy(&raw.stderr)
            ),
        },
        Err(crate::process::Failure::Timeout) => Outcome::TimedOut,
        Err(crate::process::Failure::Spawn(err)) => Outcome::Ran {
            code: 127,
            elapsed_ms: started.elapsed().as_millis(),
            output: err.to_string(),
        },
    }
}
