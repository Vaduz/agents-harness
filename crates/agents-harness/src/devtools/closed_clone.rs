//! The parts that check-derived and harness-only share to build a clone in a closed mise environment: the environment
//! that closes mise's location under a temporary directory, launching a child in it, committing with git's hooks off,
//! and placing an executable in the location of the pinned version. Neither tool's body is read by the other; both read
//! this.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use crate::data;
use crate::pin;

pub(super) const WHO: [&str; 4] = [
    "-c",
    "user.email=harness-only@example.invalid",
    "-c",
    "user.name=harness-only",
];

/// Upper limit for waiting on a child (seconds).
const TIMEOUT: u64 = 900;

/// An environment that closes the mise location under `dest`. PATH holds only mise and `/usr/bin:/bin`.
pub(super) fn closed_env(dest: &Path, mise: &Path) -> Result<Vec<(String, String)>, String> {
    let bindir = dest.join("bin");
    let home = dest.join("home");
    std::fs::create_dir_all(&bindir).map_err(|err| format!("ディレクトリを作れない: {err}"))?;
    std::fs::create_dir_all(&home).map_err(|err| format!("ディレクトリを作れない: {err}"))?;
    let link = bindir.join("mise");
    if std::fs::symlink_metadata(&link).is_err() {
        std::os::unix::fs::symlink(mise, &link).map_err(|err| format!("mise の symlink を張れない: {err}"))?;
    }
    let mut env: Vec<(String, String)> = std::env::vars()
        .filter(|(key, _)| {
            !crate::process::git::is_git_variable(key)
                && !key.starts_with("MISE_")
                && !key.starts_with("PYTHON")
                && key != "CLAUDE_PROJECT_DIR"
                && key != "VIRTUAL_ENV"
        })
        .collect();
    let mut set = |key: &str, value: String| {
        env.retain(|(known, _)| known != key);
        env.push((key.to_string(), value));
    };
    set("PATH", format!("{}:/usr/bin:/bin", bindir.display()));
    set("HOME", home.display().to_string());
    set("MISE_OFFLINE", "1".to_string());
    // The pin of the closed clone is a made-up tag, and the copy of the executable that stands in for it has the version of this build, so the command must stay on it
    // and not be handed over to the clone's bootstrap (→ docs/decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ).
    set(crate::pin::handover::MARKER_ENV, "1".to_string());
    set("MISE_CEILING_PATHS", dest.display().to_string());
    for name in ["config", "data", "cache", "state"] {
        let place = dest.join("mise").join(name);
        std::fs::create_dir_all(&place).map_err(|err| format!("ディレクトリを作れない: {err}"))?;
        set(
            &format!("MISE_{}_DIR", name.to_uppercase()),
            place.display().to_string(),
        );
    }
    Ok(env)
}

/// Whether the environment of the child that launches mise is closed. If not, the reason (it is not run, so as not to
/// touch the user's mise).
pub(super) fn require_closed(env: &[(String, String)], base: &Path) -> Result<(), String> {
    let get = |key: &str| {
        env.iter()
            .find(|(known, _)| known == key)
            .map(|(_, value)| value.as_str())
    };
    let keys = [
        "MISE_CONFIG_DIR",
        "MISE_DATA_DIR",
        "MISE_CACHE_DIR",
        "MISE_STATE_DIR",
        "MISE_CEILING_PATHS",
        "HOME",
    ];
    let missing: Vec<&str> = keys
        .iter()
        .copied()
        .filter(|key| get(key).is_none_or(str::is_empty))
        .collect();
    let outside: Vec<&str> = keys[..4]
        .iter()
        .copied()
        .filter(|key| get(key).is_some_and(|value| !Path::new(value).starts_with(base)))
        .collect();
    if missing.is_empty() && outside.is_empty() && get("MISE_OFFLINE") == Some("1") {
        return Ok(());
    }
    Err(format!(
        "隔離した mise の環境がそろっていない（不足: {missing:?}・一時ディレクトリの外: {outside:?}・MISE_OFFLINE={:?}）。ユーザの mise を変更しないように、実行しない",
        get("MISE_OFFLINE")
    ))
}

/// Launches one and returns (exit code, standard output and standard error mixed together). Only `env` is passed as the
/// environment, and standard input is closed. It is cut off after `TIMEOUT` seconds. Failing to launch or timing out
/// gives 127.
///
/// This runner takes the argv of any program: a `git` that a caller names as `argv[0]` is an argument, not a start by the git wrapper. It is the exception of the wrapper for a runner of its own (→
/// docs/decisions/architecture.md#git-の起動と-git_-を外す規則は-processgit-の-1-か所に置く), and the closed `env` has no `GIT_*` (`closed_env`).
pub(super) fn run(argv: &[&str], cwd: &Path, env: &[(String, String)]) -> (i32, String) {
    let split = run_split(argv, cwd, env);
    (split.code, format!("{}{}", split.stdout, split.stderr))
}

/// What `run_split` came to: the exit code, the standard output, and the standard error.
pub(super) struct Split {
    pub(super) code: i32,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

impl Split {
    /// A run that did not end normally: 127, with the reason on the standard error side.
    fn failed(reason: String) -> Split {
        Split {
            code: 127,
            stdout: String::new(),
            stderr: reason,
        }
    }
}

/// Launches the same way as `run` and returns the exit code, the standard output, and the standard error separately. The
/// reason for failing to launch or timing out goes to the standard error side.
pub(super) fn run_split(argv: &[&str], cwd: &Path, env: &[(String, String)]) -> Split {
    let Some((program, args)) = argv.split_first() else {
        return Split::failed(String::new());
    };
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).env_clear();
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdin(Stdio::null());
    let raw = match crate::process::timed::run_prepared_group(&mut command, std::time::Duration::from_secs(TIMEOUT)) {
        Ok(raw) => raw,
        Err(crate::process::Failure::Spawn(err)) => return Split::failed(err.to_string()),
        Err(crate::process::Failure::Timeout) => {
            return Split::failed(format!("{program} が {TIMEOUT} 秒で終わらなかった"));
        }
    };
    Split {
        code: raw.code.unwrap_or(1),
        stdout: String::from_utf8_lossy(&raw.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&raw.stderr).into_owned(),
    }
}

/// The last `count` characters (after removing surrounding whitespace).
pub(super) fn tail(text: &str, count: usize) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    chars[chars.len().saturating_sub(count)..].iter().collect()
}

/// Returns the output of `git status --porcelain -uall`.
pub(super) fn status(tree: &Path, env: &[(String, String)]) -> String {
    run(&["git", "status", "--porcelain", "-uall"], tree, env).1
}

/// The argv of a `git commit` with git's hooks off (`core.hooksPath=/dev/null`), for the commits that build a clone. With
/// `paths`, only those paths are committed.
pub(super) fn commit_argv<'a>(message: &'a str, paths: &[&'a str]) -> Vec<&'a str> {
    let mut argv: Vec<&str> = vec!["git"];
    argv.extend_from_slice(&WHO);
    argv.extend(["-c", "core.hooksPath=/dev/null", "commit", "-q", "-m", message]);
    if !paths.is_empty() {
        argv.push("--");
        argv.extend_from_slice(paths);
    }
    argv
}

/// Why `commit_all` failed: the output of `git commit`, and the output of `git status` after it (not empty when the
/// working tree is not clean).
pub(super) struct CommitFailure {
    pub(super) output: String,
    pub(super) dirty: String,
}

/// Stages everything, commits it with git's hooks off, and checks that the working tree is clean afterwards.
pub(super) fn commit_all(tree: &Path, env: &[(String, String)], message: &str) -> Result<(), CommitFailure> {
    run(&["git", "add", "--all"], tree, env);
    let (code, output) = run(&commit_argv(message, &[]), tree, env);
    let dirty = status(tree, env);
    if code != 0 || !dirty.is_empty() {
        return Err(CommitFailure { output, dirty });
    }
    Ok(())
}

/// Places the executable in the location for `version` (in tag form), the form that mise's github backend installs, and
/// returns the executable in that location. The name of the location's directory strips the leading v to match mise's
/// install (the same as `ClosedMise::place` in tests/common → docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む). harness-only places it in the
/// location of a provisional version; check-derived has init apply the seeds, which init does only when the version to
/// pin equals the version currently running, so it places it in the location of the version currently running.
pub(super) fn place_at(scratch: &Path, source: &Path, version: &str) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;

    let tool = scratch.join("mise/data/installs").join("github-vaduz-agents-harness");
    let dir = tool.join(version.trim_start_matches('v'));
    std::fs::create_dir_all(&dir).map_err(|err| format!("ディレクトリを作れない: {err}"))?;
    let backend = format!("short = \"{0}\"\nfull = \"{0}\"\nexplicit_backend = true", pin::TOOL);
    std::fs::write(tool.join(".mise.backend.toml"), backend).map_err(|err| format!("ディレクトリに書けない: {err}"))?;
    let placed = dir.join(data::EXECUTABLE);
    std::fs::copy(source, &placed).map_err(|err| format!("実行ファイルを置けない（{}）: {err}", source.display()))?;
    std::fs::set_permissions(&placed, std::fs::Permissions::from_mode(0o755))
        .map_err(|err| format!("実行権限を付けられない: {err}"))?;
    Ok(placed)
}

/// Elapsed seconds (one decimal place).
pub(super) fn seconds(start: Instant) -> String {
    format!("{:.1}", start.elapsed().as_secs_f64())
}

/// The executable to place: the one in `package_dir` if given, else the one running now.
pub(super) fn source_executable(package_dir: Option<&Path>) -> Result<PathBuf, String> {
    match package_dir {
        Some(dir) => Ok(dir.join(data::EXECUTABLE)),
        None => pin::exe::current_exe().ok_or_else(|| "この実行ファイルのパスを取得できない".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    #[test]
    fn commit_argv_turns_the_hooks_off_and_lists_the_paths_only_when_given() {
        assert_eq!(
            commit_argv("msg", &[]),
            [
                "git",
                "-c",
                "user.email=harness-only@example.invalid",
                "-c",
                "user.name=harness-only",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-q",
                "-m",
                "msg"
            ]
        );
        assert_eq!(&commit_argv("msg", &["a", "b"])[11..], ["--", "a", "b"]);
    }

    /// An empty git clone and the environment to run git in (`git` is found on `PATH`).
    fn empty_clone() -> (TempDir, Vec<(String, String)>) {
        let dir = TempDir::new("agents-harness-commit-all-").expect("temp dir");
        let env: Vec<(String, String)> = ["PATH", "HOME"]
            .iter()
            .filter_map(|key| std::env::var(key).ok().map(|value| ((*key).to_string(), value)))
            .collect();
        assert_eq!(run(&["git", "init", "-q", "."], &dir.path, &env).0, 0);
        (dir, env)
    }

    // Passing example: a file written to the clone is committed and the working tree is clean afterwards. Failing example:
    // a pre-commit hook that rejects every commit is not run (the hooks are off), so the commit still passes; a commit
    // with nothing to commit fails, and the failure carries the output of git.
    #[test]
    fn commit_all_commits_everything_with_the_hooks_off_and_reports_a_failed_commit() {
        let (dir, env) = empty_clone();
        let hooks = dir.path.join(".git/hooks");
        std::fs::create_dir_all(&hooks).expect("hooks dir");
        let hook = hooks.join("pre-commit");
        crate::process::test_exec::write_exec(&hook, "#!/bin/sh\nexit 1\n");
        std::fs::write(dir.path.join("a.txt"), "a\n").expect("write file");
        assert!(commit_all(&dir.path, &env, "first").is_ok());
        assert_eq!(status(&dir.path, &env), "");
        let failure = commit_all(&dir.path, &env, "nothing").expect_err("nothing to commit");
        assert!(failure.output.contains("nothing to commit"), "{}", failure.output);
        assert_eq!(failure.dirty, "");
    }

    #[test]
    fn source_executable_prefers_the_package_dir() {
        assert_eq!(
            source_executable(Some(Path::new("/pkg"))),
            Ok(Path::new("/pkg").join(data::EXECUTABLE))
        );
    }
}
