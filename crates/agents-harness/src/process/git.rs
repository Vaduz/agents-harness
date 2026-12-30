//! The wrappers that start git: `git` (from a directory), `git_in` (`-C root`; `git_in_run` keeps why it failed), `git_clean_with_env` (without the inherited git variables, with variables for the child), and `ls_files` (the one place that starts `git ls-files`).
//! It also answers what git says about a clone: a path asked of git (`git_path`) and an operation in progress
//! (`operations_in_progress`).
//!
//! It is also the one place that knows git's environment variables (`is_git_variable`, `remove_git_variables`) and the one place that writes
//! `Command::new("git")` (`command`, `command_clean`), for the caller whose runner is not the wrapper's (bytes, a process group, a stdin file, an output cap,
//! an inherited terminal; → docs/decisions/architecture.md#git-の起動と-git_-を外す規則は-processgit-の-1-か所に置く).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::timed::{run, run_prepared, run_with_timeout};
use super::{Done, Failure, text_of};
use crate::pytext;

/// Time to wait for the questions `git_path` and `operations_in_progress` ask git (seconds).
pub const ASK_TIMEOUT: u64 = 60;

/// Whether the environment variable `name` is one of git's (`GIT_*`: `GIT_DIR`, `GIT_INDEX_FILE`, `GIT_WORK_TREE`, ...). **A process started from a git hook has them set**; a child that
/// works in another repository (a scratch one, a clone it names with `cwd`) must not inherit them, or it operates on the repository the environment points at. `GITHUB_*` is not git's.
pub fn is_git_variable(name: &str) -> bool {
    name.starts_with("GIT_")
}

/// Removes every inherited variable of git (`is_git_variable`) from `command`. Variables the caller sets on `command` **after** the call stay.
pub fn remove_git_variables(command: &mut Command) {
    remove_git_variables_among(command, std::env::vars_os().map(|(name, _)| name));
}

/// `remove_git_variables()` over the given names (the inherited environment) instead of the environment of this process, so that a test can show the removal without setting a variable on the process.
pub fn remove_git_variables_among(command: &mut Command, names: impl Iterator<Item = std::ffi::OsString>) {
    for name in names {
        if is_git_variable(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
}

/// The one `Command::new("git")` of the product code, with the environment inherited (no argument, no directory). For the caller whose runner is its own: it adds
/// the arguments, the directory and the stdio, and starts it.
pub fn command() -> Command {
    Command::new("git")
}

/// `command()` with every inherited variable of git removed (`remove_git_variables`), so that `current_dir` alone decides which repository git works in.
pub fn command_clean() -> Command {
    let mut command = command();
    remove_git_variables(&mut command);
    command
}

/// `git args` in `cwd` with the variables of git removed, standard input closed, cut off after `timeout` seconds. None if git cannot be started or times out; a non-zero
/// exit is still `Some` (look at `Done::success`).
pub fn git_clean(args: &[&str], cwd: &Path, timeout: u64) -> Option<Done> {
    git_clean_with_env(args, cwd, timeout, &[])
}

/// `git_clean()` with environment variables (overrides) set for the child, for the caller that reads **another repository** and tells git where to stop looking for
/// one (`GIT_CEILING_DIRECTORIES`). The inherited variables of git are removed first and the overrides are set after, so an override named like a variable of git stays.
pub fn git_clean_with_env(args: &[&str], cwd: &Path, timeout: u64, env: &[(&str, &str)]) -> Option<Done> {
    let mut command = clean_prepared(args, cwd, env);
    let raw = run_prepared(&mut command, Duration::from_secs(timeout)).ok()?;
    Some(Done {
        code: raw.code,
        stdout: text_of(raw.stdout),
        stderr: text_of(raw.stderr),
    })
}

/// The command that `git_clean_with_env()` starts: the inherited variables of git removed, then the overrides set.
fn clean_prepared(args: &[&str], cwd: &Path, env: &[(&str, &str)]) -> Command {
    let mut command = command_clean();
    command.args(args).current_dir(cwd).stdin(Stdio::null());
    for (name, value) in env {
        command.env(name, value);
    }
    command
}

/// Starts `git args` in `cwd` and cuts it off after `timeout` seconds (`run_with_timeout()` for git). None if git cannot be
/// started or times out; a non-zero exit is still `Some` (look at `Done::success`).
pub fn git(args: &[&str], cwd: &Path, timeout: u64) -> Option<Done> {
    run_with_timeout(Path::new("git"), args, cwd, timeout)
}

/// `git -C root args`, started from the current directory (for callers that name the clone with `-C`).
pub fn git_in(root: &Path, args: &[&str], timeout: u64) -> Option<Done> {
    git_in_run(root, args, timeout).ok()
}

/// `git_in()` that keeps why it failed: `Failure::Timeout` for a time-out, `Failure::Spawn` for a git that cannot be started. A non-zero exit is still `Ok` (look at
/// `Done::success`). For the caller that must tell a time-out from the other failures (`config::committed`: it names the failure in what it says).
pub fn git_in_run(root: &Path, args: &[&str], timeout: u64) -> Result<Done, Failure> {
    let root_text = root.to_string_lossy();
    let mut full = vec!["-C", root_text.as_ref()];
    full.extend_from_slice(args);
    run(Path::new("git"), &full, Path::new("."), timeout)
}

/// The one place that starts `git ls-files` in `root`: `ls-files <flags> [-- <pathspecs>]`, with `core.quotePath=false` so
/// that a name that is not ASCII is printed as it is without `-z`. None if git cannot be started, times out, or exits
/// non-zero.
pub fn ls_files(root: &Path, flags: &[&str], pathspecs: &[&str], timeout: u64) -> Option<Done> {
    ls_files_run(root, flags, pathspecs, timeout).ok().filter(Done::success)
}

/// `ls_files()` that keeps why it failed: `Failure::Timeout` for a time-out, `Failure::Spawn` for a git that cannot be started.
/// A non-zero exit is still `Ok` (look at `Done::success`). For the caller that must tell a time-out from the other failures
/// (T06 of doctor: a listing that did not end cannot say "there is no .md").
pub fn ls_files_run(root: &Path, flags: &[&str], pathspecs: &[&str], timeout: u64) -> Result<Done, Failure> {
    let mut args = vec!["-c", "core.quotePath=false", "ls-files"];
    args.extend_from_slice(flags);
    if !pathspecs.is_empty() {
        args.push("--");
        args.extend_from_slice(pathspecs);
    }
    run(Path::new("git"), &args, root, timeout)
}

/// A path asked of git (the answer of `rev-parse`; if relative, from the root of the clone). None if it cannot be looked
/// up.
pub fn git_path(root: &Path, args: &[&str]) -> Option<PathBuf> {
    let mut full = vec!["rev-parse"];
    full.extend_from_slice(args);
    let done = git_in(root, &full, ASK_TIMEOUT).filter(Done::success)?;
    let path = PathBuf::from(done.stdout.trim());
    Some(if path.is_absolute() { path } else { root.join(path) })
}

/// The location where git records an operation in progress (inside the git-dir).
const OPERATIONS: &[&str] = &[
    "MERGE_HEAD",
    "rebase-merge",
    "rebase-apply",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
];

/// If a merge, rebase, cherry-pick, revert, or bisect is in progress in the clone, its mark (a file name inside the
/// git-dir).
pub fn operations_in_progress(root: &Path) -> Vec<String> {
    let Some(git_dir) = git_path(root, &["--git-dir"]) else {
        return Vec::new();
    };
    OPERATIONS
        .iter()
        .filter(|name| git_dir.join(name).exists())
        .map(std::string::ToString::to_string)
        .collect()
}

/// The standard output of `git -C <root> <args>` (leading and trailing whitespace removed). Empty if unreadable.
pub fn git_out(root: &Path, args: &[&str]) -> String {
    match git_in(root, args, 10) {
        Some(done) if done.success() => pytext::strip(&done.stdout).to_string(),
        _ => String::new(),
    }
}

/// The top of the working tree that contains `dir` (`git rev-parse --show-toplevel`, waiting 10 seconds like `git_out`). None if it is not inside a working tree or git cannot be read. This is git's own answer for
/// another process's working directory; `config::repo_root::find_root_from` is not the same question (it follows `CLAUDE_PROJECT_DIR` and looks for `.git` by name), and `git_path` waits 60 seconds.
pub fn toplevel(dir: &Path) -> Option<PathBuf> {
    let top = git_out(dir, &["rev-parse", "--show-toplevel"]);
    (!top.is_empty()).then(|| PathBuf::from(top))
}

/// The sorted, deduplicated first commits (root commits) of the git history at `root`.
pub fn first_commits(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = pytext::split_whitespace(&git_out(root, &["rev-list", "--max-parents=0", "HEAD"]))
        .into_iter()
        .map(str::to_string)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Whether the target's first commits show a clone of the same repository: they must be taken (not empty) and equal to the caller's.
pub fn is_same_repository(target_first: &[String], own_first: &[String]) -> bool {
    !target_first.is_empty() && target_first == own_first
}

#[cfg(test)]
mod tests {
    use super::*;

    // Decision table of `is_git_variable()`: every `GIT_*` is git's; `GITHUB_*`, a lower-case name and a name that only contains the letters are not.
    #[test]
    fn every_git_underscore_variable_is_git_s_and_nothing_else_is() {
        for name in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_CONFIG_GLOBAL",
            "GIT_TERMINAL_PROMPT",
        ] {
            assert!(is_git_variable(name), "{name}");
        }
        for name in ["GITHUB_TOKEN", "GITX", "git_dir", "MY_GIT_DIR", "PATH", ""] {
            assert!(!is_git_variable(name), "{name}");
        }
    }

    // `command_clean()` removes the variables the process has, and `command()` leaves them: the removals are the `None` values `get_envs()` lists.
    #[test]
    fn the_clean_builder_removes_what_the_plain_one_leaves() {
        let own: Vec<String> = std::env::vars_os()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .filter(|name| is_git_variable(name))
            .collect();
        let removed: Vec<String> = command_clean()
            .get_envs()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        assert_eq!(removed, own);
        assert_eq!(command().get_envs().count(), 0);
    }

    // The overrides of the caller are set after the removal: a `GIT_CEILING_DIRECTORIES` or even a `GIT_DIR` that the caller names reaches the child, and the child starts in `cwd`.
    #[test]
    fn the_overrides_of_the_clean_start_are_set_after_the_removal() {
        let command = clean_prepared(
            &["status"],
            Path::new("/w/origin"),
            &[("GIT_CEILING_DIRECTORIES", "/w"), ("GIT_DIR", "/w/own")],
        );
        let set: Vec<(String, Option<String>)> = command
            .get_envs()
            .filter(|(_, value)| value.is_some())
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert_eq!(
            set,
            [
                ("GIT_CEILING_DIRECTORIES".to_string(), Some("/w".to_string())),
                ("GIT_DIR".to_string(), Some("/w/own".to_string())),
            ]
        );
        assert_eq!(command.get_current_dir(), Some(Path::new("/w/origin")));
    }

    fn commits(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn same_repository_needs_equal_non_empty_first_commits() {
        assert!(is_same_repository(&commits(&["a1", "b2"]), &commits(&["a1", "b2"])));
        assert!(!is_same_repository(&commits(&["a1"]), &commits(&["a1", "b2"])));
        assert!(!is_same_repository(&commits(&["c3"]), &commits(&["a1"])));
        assert!(!is_same_repository(&[], &[]));
    }
}
