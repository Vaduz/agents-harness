//! git, asked from a hook: the variables git set for the hook are kept, and a long history gets time.

use std::process::Stdio;
use std::time::Duration;

use crate::process::{self, timed};
use crate::{msg, stdin_file};

const TIMEOUT: u64 = 300;

/// The standard output of `git <args>`, given `input`. Err says which git command failed; what git printed is left
/// out, because it can name the remote.
pub fn run(args: &[&str], input: Option<&str>) -> Result<String, String> {
    run_with_env(args, input, &[])
}

/// [`run`] with variables for git.
pub fn run_with_env(args: &[&str], input: Option<&str>, env: &[(&str, &str)]) -> Result<String, String> {
    let mut command = process::git::command();
    command
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .envs(env.iter().copied());
    command.stdin(match input {
        Some(input) => stdin_file::stdin_with(input.as_bytes()).map_err(|why| why.to_string())?,
        None => Stdio::null(),
    });
    let done = timed::run_prepared(&mut command, Duration::from_secs(TIMEOUT)).ok();
    match done {
        Some(done) if done.code == Some(0) => Ok(String::from_utf8_lossy(&done.stdout).into_owned()),
        _ => {
            let verb = args.iter().find(|arg| !arg.starts_with('-') && !arg.contains('='));
            Err(msg!(
                "publish_check.git_failed",
                "publish-check: `git {verb}` が失敗したので確認できない",
                verb = verb.copied().unwrap_or_default()
            ))
        }
    }
}
