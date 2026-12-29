//! Running a bundled checker to its end and reading its standard output (for `size`, which has its own core and reads the
//! JSON the checker prints). `launch` in the parent replaces the process instead and passes the output through.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::{
    Refusal, cache_dir_or_refuse, checker_body, find_bun, gate_typescript, node_path, spawn_refusal, write_checkers,
};
use crate::msg;

/// How long a captured run of a bundled checker may take (seconds).
const CAPTURE_TIMEOUT: u64 = 600;
/// How many lines of the checker's standard error are kept when it fails.
const FAILURE_TAIL: usize = 20;

/// Runs the bundled checker `target` in `root` to its end and returns what it printed on standard output, for a subcommand
/// that has its own core and reads the output (`size`). The steps before the run are those of `launch` (bun, then typescript,
/// then writing the checkers out), so a missing bun or typescript is the same refusal: the message and exit code 127. A
/// checker that exits with other than 0 gives the message with the end of its standard error and exit code 1.
pub fn capture(name: &str, target: &str, root: &Path, rest: &[String]) -> Result<String, Refusal> {
    checker_body(name, target)?;
    let bun = find_bun(name, root)?;
    let dir = cache_dir_or_refuse(name)?;
    let node_path = node_path(root);
    gate_typescript(name, target, &dir, root, &node_path)?;
    write_checkers(name, &dir)?;
    run_bun(
        name,
        &bun,
        &dir.join(target),
        rest,
        root,
        &node_path,
        Duration::from_secs(CAPTURE_TIMEOUT),
    )
}

/// Starts `bun --no-install <entry> <rest>` in `root`, waits at most `timeout`, and returns its standard output. A bun that cannot
/// start, a run that does not end in time, and an exit with other than 0 are refusals (the last with the end of the standard error).
fn run_bun(
    name: &str,
    bun: &str,
    entry: &Path,
    rest: &[String],
    root: &Path,
    node_path: &std::ffi::OsStr,
    timeout: Duration,
) -> Result<String, Refusal> {
    let mut command = Command::new(bun);
    command
        .arg("--no-install")
        .arg(entry)
        .args(rest)
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .env("NODE_PATH", node_path)
        .env(crate::i18n::language::ENV, crate::i18n::language::current().code());
    match crate::process::timed::run_prepared_group(&mut command, timeout) {
        Err(crate::process::Failure::Spawn(err)) => Err(spawn_refusal(name, bun, &err)),
        Err(crate::process::Failure::Timeout) => Err((
            msg!(
                "node_checks.capture_timeout",
                "{name} が {seconds} 秒で終わらなかった",
                name = name,
                seconds = timeout.as_secs()
            ),
            1,
        )),
        Ok(raw) if raw.code != Some(0) => {
            let stderr = String::from_utf8_lossy(&raw.stderr);
            let lines: Vec<&str> = stderr.lines().filter(|line| !line.trim().is_empty()).collect();
            let tail = lines[lines.len().saturating_sub(FAILURE_TAIL)..].join("\n");
            let head = msg!(
                "node_checks.capture_failed",
                "{name} のチェッカーが失敗した（終了コード {code}）",
                name = name,
                code = raw.code.map_or("signal".to_string(), |code| code.to_string())
            );
            Err((
                if tail.is_empty() {
                    head
                } else {
                    format!("{head}\n{tail}")
                },
                1,
            ))
        }
        Ok(raw) => Ok(String::from_utf8_lossy(&raw.stdout).into_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An executable shell script in a temporary directory, to stand in for bun. A child process writes the content, so that this
    /// process does not hold open for writing the file it starts right after (ETXTBSY; `process::test_exec`).
    fn fake_bun(dir: &Path, body: &str) -> String {
        let path = dir.join("bun");
        crate::process::test_exec::write_exec(&path, &format!("#!/bin/sh\n{body}\n"));
        path.display().to_string()
    }

    fn run(bun: &str, dir: &Path, timeout: u64) -> Result<String, Refusal> {
        run_bun(
            "size",
            bun,
            Path::new("entry.ts"),
            &["--x".to_string()],
            dir,
            std::ffi::OsStr::new(""),
            Duration::from_secs(timeout),
        )
    }

    /// Passing example: the standard output of a run that exits with 0 is returned, and the arguments reach the program in
    /// order. Failing example: any other exit gives code 1, the end of the standard error (only the last 20 non-blank lines),
    /// and no standard output; an exit with no standard error gives the first line only.
    #[test]
    fn the_output_is_returned_and_a_failure_gives_the_end_of_the_standard_error() {
        let tmp = crate::tempdir::TempDir::new("capture-run-").expect("tmp");
        let ok = fake_bun(&tmp.path, "echo \"$@\"");
        assert_eq!(run(&ok, &tmp.path, 10).unwrap(), "--no-install entry.ts --x\n");
        let failing = fake_bun(
            &tmp.path,
            "echo out; for i in $(seq 1 30); do echo \"e$i\" >&2; echo >&2; done; exit 3",
        );
        let (message, code) = run(&failing, &tmp.path, 10).unwrap_err();
        assert_eq!(code, 1);
        assert!(
            message.contains("e30") && message.contains("e11") && !message.contains("e10\n"),
            "{message}"
        );
        assert!(!message.contains("out"), "{message}");
        let silent = fake_bun(&tmp.path, "exit 2");
        let (message, code) = run(&silent, &tmp.path, 10).unwrap_err();
        assert_eq!((code, message.lines().count()), (1, 1));
    }

    /// Failing examples: a program that cannot start, and one that does not end in time, are code 1 with a message that names
    /// the cause. Passing example: the same fast program ends within a longer limit (the failing one has 1 second).
    #[test]
    fn a_program_that_cannot_start_or_does_not_end_is_refused() {
        let tmp = crate::tempdir::TempDir::new("capture-refuse-").expect("tmp");
        let (message, code) = run("/nonexistent/bun", &tmp.path, 10).unwrap_err();
        assert_eq!(code, 1);
        assert!(message.contains("/nonexistent/bun"), "{message}");
        let slow = fake_bun(&tmp.path, "sleep 20");
        let (message, code) = run(&slow, &tmp.path, 1).unwrap_err();
        assert_eq!(code, 1);
        assert!(message.contains("1 秒") || message.contains("1 seconds"), "{message}");
        let fast = fake_bun(&tmp.path, "echo done");
        assert_eq!(run(&fast, &tmp.path, 10).unwrap(), "done\n");
    }
}
