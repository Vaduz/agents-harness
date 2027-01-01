//! Launching a subcommand of the built binary at the root of this repository, and the fake package directory it is given.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use super::{LANG_ENV, LANG_JA, Scratch, bin, repo_root, write_exec};

/// Launches `subcommand` with `args` at the root of this repository: Japanese, stdin closed, the variables of git, of the host's project directory and of the host homes (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`) removed,
/// and TMPDIR pointing to an empty directory in `scratch`. `configure` sets the rest of the environment. Returns (result, what remained in that directory after it finished).
pub fn run_at_repo_root(
    scratch: &Scratch,
    subcommand: &str,
    args: &[&str],
    configure: impl FnOnce(&mut Command),
) -> (Output, Vec<String>) {
    let tmpdir = scratch.path.join("tmpdir");
    fs::create_dir_all(&tmpdir).unwrap();
    let mut command = Command::new(bin());
    command
        .arg(subcommand)
        .args(args)
        .current_dir(repo_root())
        .env(LANG_ENV, LANG_JA)
        .stdin(Stdio::null());
    for (key, _) in std::env::vars() {
        if key.starts_with("GIT_") || ["CLAUDE_PROJECT_DIR", "CLAUDE_CONFIG_DIR", "CODEX_HOME"].contains(&key.as_str())
        {
            command.env_remove(key);
        }
    }
    command.env("TMPDIR", &tmpdir);
    configure(&mut command);
    let done = command.output().expect("cannot start");
    let mut left: Vec<String> = fs::read_dir(&tmpdir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    (done, left)
}

/// The executable (sh) placed in `--package-dir`. `body` uses the built binary as `$real`.
pub fn package_dir(scratch: &Scratch, name: &str, body: &str) -> PathBuf {
    let dir = scratch.path.join(name);
    write_exec(
        &dir.join("harness"),
        &format!("#!/bin/sh\nreal=\"{}\"\n{body}", bin().display()),
    );
    dir
}

/// Runs `run` on every element of `inputs` at the same time, each on its own thread, and returns the results in the order of
/// `inputs`. Each run needs its own `Scratch`, because `run_at_repo_root` checks that the directory TMPDIR points to is empty.
pub fn in_parallel<T: Sync, R: Send>(inputs: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = inputs
            .iter()
            .map(|input| crate::common::parallel::spawn_named(scope, || run(input)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    })
}
