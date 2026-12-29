//! The launch of guard for `guard-cases`: runs guard for each row and lists the rows whose decision differs.

use std::env;
use std::fmt::Display;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use super::{BashCase, Owner, OwnerCase};
use crate::config;
use crate::msg;
use crate::pin;
use crate::process;
use crate::tempdir::TempDir;

/// The hook for replacing the executable that launches guard (only for the decision tables; users do not use it). Only
/// guard-cases reads it, and only the decision table (crates/agents-harness/tests/agents_guard_cases.rs) uses it. The
/// decisions of the rules are checked with the real guard; only the forms that the real guard cannot produce (guard
/// ending in failure, or returning output that is not JSON) and the record of how it was launched (arguments, cwd,
/// CLAUDE_PROJECT_DIR, standard input, and the marker and settings of the temporary repository) are checked with a fake
/// guard (sh).
const GUARD_EXE_ENV: &str = "AGENTS_HARNESS_GUARD_CASES_EXE";
const PROJECT_DIR_ENV: &str = "CLAUDE_PROJECT_DIR";
/// The number of characters of standard error shown when guard fails (it differs per table).
const BASH_ERROR_CHARS: usize = 200;
const OWNER_ERROR_CHARS: usize = 120;

/// The time `git init` of an owner row's temporary repository may take (seconds). The call is best effort: a git that does not answer leaves the repository without `.git`, like a git that cannot be started.
const GIT_TIMEOUT: u64 = 10;

/// What came back from launching guard for a row: its decision, or why it could not give one.
#[derive(Debug, PartialEq)]
enum Verdict {
    /// The decision guard gave (`allow`, `ask` or `deny`).
    Decision(String),
    /// The text that stands for a launch that failed (`error(…)`). It never matches an expectation.
    Failed(String),
}

impl Verdict {
    fn text(&self) -> &str {
        match self {
            Verdict::Decision(text) | Verdict::Failed(text) => text,
        }
    }

    fn is(&self, expect: &str) -> bool {
        matches!(self, Verdict::Decision(decision) if decision == expect)
    }

    /// The verdict for a launch that did not start.
    fn not_started(why: impl Display) -> Verdict {
        Verdict::Failed(msg!("guard_cases.spawn", "error(起動できない): {err}", err = why))
    }
}

/// The line for a row whose decision differs from the expectation.
fn mismatch_line(expect: &str, actual: &Verdict, what: &str) -> String {
    format!("  expected={:5} actual={:5}  {what}", expect, actual.text())
}

/// How guard is launched for a row: the arguments after `hook guard`, the clone to judge (`tree`, which becomes the cwd),
/// and the number of characters of standard error shown when guard fails. If `project` is None, the inherited
/// CLAUDE_PROJECT_DIR is removed (`[[config]]` and `[[codex]]`); if it is given, CLAUDE_PROJECT_DIR points to it (the
/// temporary repository of `[[owner]]`).
struct Launch<'a> {
    args: &'a [&'a str],
    tree: &'a Path,
    project: Option<&'a Path>,
    error_chars: usize,
}

/// The executable that launches guard. The default is the executable of this process (`harness hook guard`), and only the
/// decision table replaces it with `AGENTS_HARNESS_GUARD_CASES_EXE`.
fn guard_program() -> Option<PathBuf> {
    match env::var_os(GUARD_EXE_ENV) {
        Some(program) if !program.is_empty() => Some(PathBuf::from(program)),
        _ => pin::exe::current_exe(),
    }
}

/// Passes a payload to guard and reads the decision. The decision is made on the clone `launch.tree`.
///
/// cwd is set to the clone to judge. The root is determined from cwd, and CLAUDE_PROJECT_DIR takes effect only when cwd is
/// inside it (→ `config::repo_root::find_root()`). Either way (`launch.project` removes the inherited CLAUDE_PROJECT_DIR or points it
/// to the temporary repository of `owner_failures()`), it cannot happen that an outer CLAUDE_PROJECT_DIR points to another
/// clone that contains the clone to judge and so the root is decided to be that one.
///
/// The payload is passed to standard input from a file in the temporary directory. With a pipe, writing to a guard that
/// ended without reading standard input would end this process with SIGPIPE (main restores the default handling of
/// SIGPIPE).
fn run_guard(scratch: &TempDir, launch: &Launch, payload: &serde_json::Value) -> Verdict {
    let Some(program) = guard_program() else {
        return Verdict::Failed(msg!(
            "guard_cases.no_executable",
            "error(起動できない): 実行ファイルの場所を取得できない"
        ));
    };
    let input = scratch.path.join("payload.json");
    let stdin = match fs::write(&input, payload.to_string()).and_then(|()| File::open(&input)) {
        Ok(file) => file,
        Err(err) => return Verdict::not_started(err),
    };
    let mut command = Command::new(&program);
    command
        .args(["hook", "guard"])
        .args(launch.args)
        .current_dir(launch.tree)
        .stdin(Stdio::from(stdin));
    match launch.project {
        Some(dir) => command.env(PROJECT_DIR_ENV, dir),
        None => command.env_remove(PROJECT_DIR_ENV),
    };
    match command.output() {
        Err(err) => Verdict::Failed(msg!(
            "guard_cases.spawn_program",
            "error(起動できない): {program}: {err}",
            program = program.display(),
            err = err
        )),
        Ok(out) if !out.status.success() => Verdict::Failed(format!(
            "error({}): {}",
            exit_code(out.status),
            String::from_utf8_lossy(&out.stderr)
                .trim()
                .chars()
                .take(launch.error_chars)
                .collect::<String>()
        )),
        Ok(out) => Verdict::Decision(crate::hooks::guard::decision_of(&String::from_utf8_lossy(&out.stdout))),
    }
}

/// The exit code (when the process ended by a signal, it is the negative signal number).
fn exit_code(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return -signal;
        }
    }
    status.code().unwrap_or(-1)
}

/// Runs a table of `(expectation, command)` and lists the rows that differ. If `args` is non-empty, it is treated as the
/// Codex path.
pub(super) fn bash_failures(scratch: &TempDir, cases: &[BashCase], args: &[&str], root: &Path) -> Vec<String> {
    let label = if args.is_empty() { "" } else { "codex: " };
    let launch = Launch {
        args,
        tree: root,
        project: None,
        error_chars: BASH_ERROR_CHARS,
    };
    let mut failures = Vec::new();
    for case in cases {
        let payload = serde_json::json!({"tool_name": "Bash", "tool_input": {"command": case.command}});
        let actual = run_guard(scratch, &launch, &payload);
        if !actual.is(&case.expect) {
            failures.push(mismatch_line(
                &case.expect,
                &actual,
                &format!("{label}{}", case.command),
            ));
        }
    }
    failures
}

/// Checks the rules that depend on whether the session owns the DB, with a temporary repository for each row.
///
/// Ownership is decided by a fact of the working tree (whether `repoRoot` in `<git-common-dir>/<db_owner_marker>` points
/// to that working tree). If owner is true, the marker is placed for this temporary repository; if false, it is not
/// placed; if "other", a marker pointing to another working tree is placed (a marker exists but the session is not the
/// owner).
pub(super) fn owner_failures(scratch: &TempDir, cases: &[OwnerCase]) -> Vec<String> {
    let mut failures = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let repo = scratch.path.join(format!("owner-{index}"));
        let actual = owner_verdict(scratch, &repo, case);
        let _ = fs::remove_dir_all(&repo);
        if !actual.is(&case.expect) {
            failures.push(mismatch_line(
                &case.expect,
                &actual,
                &format!("OWNER: {}", case.description),
            ));
        }
    }
    failures
}

/// Makes the temporary repository `repo` of an owner row and launches guard on it.
fn owner_verdict(scratch: &TempDir, repo: &Path, case: &OwnerCase) -> Verdict {
    if let Err(err) = prepare_owner_repo(repo, case) {
        return Verdict::not_started(err);
    }
    // The settings are read from the TOML of the root decided by the cwd (and CLAUDE_PROJECT_DIR) at launch, so guard is
    // launched with the temporary repository as cwd.
    let payload = serde_json::json!({
        "cwd": repo.display().to_string(),
        "tool_name": "Bash",
        "tool_input": {"command": case.command},
    });
    let launch = Launch {
        args: &[],
        tree: repo,
        project: Some(repo),
        error_chars: OWNER_ERROR_CHARS,
    };
    run_guard(scratch, &launch, &payload)
}

/// Creates the temporary repository of an owner row (git init, the settings TOML and the marker).
fn prepare_owner_repo(repo: &Path, case: &OwnerCase) -> std::io::Result<()> {
    fs::create_dir(repo)?;
    let _ = process::git::git(&["init", "-q", "."], repo, GIT_TIMEOUT);
    fs::create_dir(repo.join(".config"))?;
    fs::write(repo.join(config::load::CONFIG_REL), &case.config.toml)?;
    let marker = &case.config.marker;
    if !marker.is_empty() && case.owner != Owner::Absent {
        let points_at = if case.owner == Owner::Here {
            repo.to_path_buf()
        } else {
            repo.join("elsewhere")
        };
        let body = format!(
            "{{\"repoRoot\": {}}}",
            serde_json::to_string(&points_at.display().to_string()).unwrap_or_default()
        );
        fs::write(repo.join(".git").join(marker), body)?;
    }
    Ok(())
}
