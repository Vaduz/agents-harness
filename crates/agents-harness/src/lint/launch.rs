//! Starting the linters: one linter on its files (split into batches, with a time limit), and every linter of a run.

use std::path::Path;

use crate::languages;
use crate::msg;
use crate::process;

/// The upper limit of paths passed to one launch (split so that argv does not become too long).
const BATCH: usize = 200;
const LINT_TIMEOUT: u64 = 300;

/// One line for a linter that was run.
pub(super) struct Row {
    pub(super) name: &'static str,
    pub(super) files: usize,
    pub(super) source: &'static str,
    pub(super) exit: i32,
    pub(super) output: String,
    /// Other tools that this linter calls and that could not be resolved.
    pub(super) linked_missing: Vec<String>,
}

/// What one launch of a linter runs: the linter, its resolved binary, and the paths it is given.
#[derive(Clone, Copy)]
pub(super) struct Job<'a> {
    pub(super) name: &'static str,
    pub(super) binary: &'a str,
    pub(super) paths: &'a [String],
}

/// What one run of a linter came to: the exit code, the output, the integrations that could not be resolved, and whether
/// it was cut off at the upper limit. A run that was cut off has exit 1 and the sentence of the timeout as its output, so
/// that `harness lint` reports it as a failure; only `timed_out` tells it from a real exit 1.
pub(super) struct LinterRun {
    pub(super) exit: i32,
    pub(super) output: String,
    linked_missing: Vec<String>,
    pub(super) timed_out: bool,
}

/// Runs one linter. The tools (the linter and what it calls) are resolved from `resolve_root`, where the mise settings
/// of the clone are; the process starts in `cwd`. The directory of the integration target's binary is put at the head of
/// PATH.
pub(super) fn run_linter_in(resolve_root: &Path, cwd: &Path, job: Job, timeout: u64) -> LinterRun {
    let Job { name, binary, paths } = job;
    let spec = languages::linters::linter(name).expect("a linter in the table");
    let (linked, missing) = languages::tools::linked_tools(resolve_root, name);
    let path = languages::tools::path_with(&linked, "");
    let mut worst = 0;
    let mut output: Vec<String> = Vec::new();
    for chunk in paths.chunks(BATCH) {
        let mut args: Vec<&str> = spec.command[1..].to_vec();
        args.extend(chunk.iter().map(String::as_str));
        match process::timed::run_grouped_with_env(Path::new(binary), &args, cwd, timeout, &[("PATH", path.as_str())]) {
            Err(process::Failure::Timeout) => {
                return LinterRun {
                    exit: 1,
                    output: msg!(
                        "lint.timeout",
                        "{name} が {seconds} 秒で終わらなかった",
                        name = name,
                        seconds = timeout
                    ),
                    linked_missing: missing,
                    timed_out: true,
                };
            }
            Err(process::Failure::Spawn(err)) => {
                return LinterRun {
                    exit: 1,
                    output: msg!("lint.spawn", "{name} を起動できない: {err}", name = name, err = err),
                    linked_missing: missing,
                    timed_out: false,
                };
            }
            Ok(done) if !done.success() => {
                worst = done.code.unwrap_or(1);
                output.push(format!("{}{}", done.stdout, done.stderr));
            }
            Ok(_) => {}
        }
    }
    LinterRun {
        exit: worst,
        output: output.join("\n").trim().to_string(),
        linked_missing: missing,
        timed_out: false,
    }
}

/// Installs the tools of the linters in `groups` that are missing (`--install`; does nothing with `[linters] install = false`).
/// The message is printed unless the output is JSON.
pub(super) fn install_absent(root: &Path, groups: &[(&'static str, Vec<String>)], as_json: bool) {
    if !languages::linters::install_enabled() {
        return;
    }
    // Only tools not provided by mise are installed (both the decision and the way to install go through the one place in languages).
    let names: Vec<String> = groups.iter().map(|(name, _)| name.to_string()).collect();
    let absent = languages::tools::missing_tools(root, &names);
    if absent.is_empty() {
        return;
    }
    let (_ok, message) = languages::tools::install(root, &absent, languages::tools::INSTALL_TIMEOUT);
    if !message.is_empty() && !as_json {
        println!("{message}");
    }
}

/// Runs each linter in `groups` on its files. Returns the rows of those that were run and the names of those whose tool could not be resolved.
pub(super) fn run_groups(root: &Path, groups: &[(&'static str, Vec<String>)]) -> (Vec<Row>, Vec<&'static str>) {
    let mut rows: Vec<Row> = Vec::new();
    let mut missing: Vec<&'static str> = Vec::new();
    for (name, files) in groups {
        let tool = languages::linters::linter(name).expect("a linter in the table").tool;
        let (binary, source) = languages::tools::resolve(root, tool);
        if binary.is_empty() {
            missing.push(name);
            continue;
        }
        let run = run_linter_in(
            root,
            root,
            Job {
                name,
                binary: &binary,
                paths: files,
            },
            LINT_TIMEOUT,
        );
        rows.push(Row {
            name,
            files: files.len(),
            source,
            exit: run.exit,
            output: run.output,
            linked_missing: run.linked_missing,
        });
    }
    (rows, missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A run that is cut off at the upper limit is told apart from a real exit 1 by `timed_out`, and `harness lint` still
    // gets the same result for both (exit 1 and a sentence; commit-time handling of a linter's timeout is unchanged).
    // Failing example: a linter that does not end within 1 second. Passing example: one that ends with 1 at once.
    #[test]
    fn a_cut_off_run_is_told_apart_from_a_real_exit_1() {
        let dir = crate::tempdir::TempDir::new("lint-run-timeout").expect("temporary directory");
        let root = &dir.path;
        let slow = root.join("slow");
        let failing = root.join("failing");
        crate::process::test_exec::write_exec(&slow, "#!/bin/sh\nsleep 5\nexit 0\n");
        crate::process::test_exec::write_exec(&failing, "#!/bin/sh\nexit 1\n");
        let paths = ["a.py".to_string()];
        let cut = run_linter_in(
            root,
            root,
            Job {
                name: "ruff",
                binary: &slow.display().to_string(),
                paths: &paths,
            },
            1,
        );
        assert_eq!((cut.exit, cut.timed_out), (1, true));
        assert!(
            cut.output.contains("ruff") && cut.output.contains('1'),
            "{}",
            cut.output
        );
        let real = run_linter_in(
            root,
            root,
            Job {
                name: "ruff",
                binary: &failing.display().to_string(),
                paths: &paths,
            },
            1,
        );
        assert_eq!((real.exit, real.timed_out), (1, false));
    }
}
