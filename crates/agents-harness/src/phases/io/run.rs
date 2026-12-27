//! Running one command of a phase: in the root of the clone, in a process group of its own, with the environment `mise env` resolves and the `HARNESS_PHASE*` variables, standard input closed, and a time limit
//! after which the command and its children are stopped (→ docs/decisions/phases.md#コマンドに渡す変数と出力は決まった形にする).

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::mise_env::{self, Level};
use crate::phases::core::plan::{Context, Ended, environment};
use crate::phases::core::spec::Row;
use crate::process::{Failure, timed::run_prepared_group};

/// A command that has ended.
#[derive(Debug)]
pub struct Ran {
    pub ended: Ended,
    /// Standard output, then standard error.
    pub output: String,
    pub elapsed: Duration,
}

/// The `Command` for a row: the program and the arguments as written (no shell), the clone's root as the directory, `mise env`'s variables, and then the `HARNESS_PHASE*` ones.
fn prepared(context: &Context, row: &Row, clone: &Path) -> Command {
    let mut command = Command::new(&row.command);
    command
        .args(&row.args)
        .current_dir(clone)
        .stdin(std::process::Stdio::null());
    // What `mise env` says about its own trouble is for the owner of the machine, who runs the command: one line on standard error.
    mise_env::apply(&mut command, clone, &|level, text| {
        if level == Level::Warn {
            eprintln!("{text}");
        }
    });
    command.envs(environment(context, &row.label));
    command
}

/// Runs the row to its end or to its limit.
pub fn run_row(context: &Context, row: &Row) -> Ran {
    let started = Instant::now();
    let mut command = prepared(context, row, &context.clone);
    let result = run_prepared_group(&mut command, Duration::from_secs(row.timeout_seconds));
    let elapsed = started.elapsed();
    match result {
        Ok(raw) => Ran {
            ended: match raw.code {
                Some(code) => Ended::Exit(code),
                None => Ended::Signal(raw.signal.unwrap_or(0)),
            },
            output: format!(
                "{}{}",
                String::from_utf8_lossy(&raw.stdout),
                String::from_utf8_lossy(&raw.stderr)
            ),
            elapsed,
        },
        Err(Failure::Timeout) => Ran {
            ended: Ended::TimedOut(row.timeout_seconds),
            output: String::new(),
            elapsed,
        },
        Err(Failure::Spawn(err)) => Ran {
            ended: Ended::NotStarted(err.to_string()),
            output: String::new(),
            elapsed,
        },
    }
}

#[cfg(test)]
mod tests;
