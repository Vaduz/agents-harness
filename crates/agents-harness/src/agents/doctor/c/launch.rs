//! Launching the hooks and subcommands that the C items probe, and the rows returned when they cannot be launched.

use std::path::{Path, PathBuf};

use crate::agents::doctor::common::cell::note_not_checked;
use crate::agents::doctor::common::install::{env_cascade_reason, env_remediation, harness_install};
use crate::agents::doctor::common::spawn::{Ran, run, run_with};
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::row::{FAIL, PASS, Row, UNCHECKED};
use crate::config::{self};
use crate::msg;
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::tempdir::TempDir;

/// Launches a subcommand of this executable at the root of this clone.
pub(super) fn own_run(args: &[&str]) -> Ran {
    let exe = pin::exe::current_exe().map_or_default(|path| path.to_string_lossy().into_owned());
    let mut argv = vec![exe.as_str()];
    argv.extend_from_slice(args);
    run(&argv, root())
}

/// The first line of standard output (after trimming whitespace at both ends).
pub(super) fn headline(stdout: &str) -> Vec<String> {
    stdout.trim().lines().take(1).map(str::to_string).collect()
}

/// The executable that launches hooks. In the harness repository, the executable that is running the doctor; in a clone
/// in the package form, the delivered bootstrap (which hands them to the binary in the pinned version's location; →
/// docs/decisions/doctor.md#派生の-clone-の確認は固定したバージョンの-bootstrap-を通して行う). None if it cannot be launched (also when a clone in the
/// package form has no bootstrap).
fn hook_program() -> Option<PathBuf> {
    if is_harness() {
        return pin::exe::current_exe();
    }
    Some(root().join(crate::githooks::ENTRY)).filter(|bootstrap| bootstrap.is_file())
}

/// Whether the body of the hook exists. The executable holds the hooks, so this is judged by
/// whether the executable that holds the hooks (in the harness repository, the executable that is running the doctor;
/// in a clone in the package form, the binary in the pinned version's location) exists.
pub(super) fn hook_exists() -> bool {
    let body = if is_harness() {
        pin::exe::current_exe()
    } else {
        let install = harness_install();
        install
            .place
            .as_ref()
            .filter(|_| install.problems.is_empty())
            .map(|place| pin::exe::place_executable(place))
    };
    body.is_some_and(|program| program.is_file())
}

/// Where a hook is launched: the directory, the environment variables to add, and whether GIT_* is withheld.
#[derive(Clone, Copy)]
pub(super) struct HookSpot<'a> {
    pub cwd: &'a Path,
    pub env: &'a [(&'a str, String)],
    /// If set, GIT_* is not passed (a temporary repository).
    pub clean: bool,
}

/// Launches `hook <name> [args]` at `spot` (`payload` on standard input).
pub(super) fn hook_call(name: &str, args: &[&str], payload: &serde_json::Value, spot: HookSpot) -> Ran {
    let Some(program) = hook_program() else {
        return Ran::not_launched(msg!("doctor.hook.no_program", "hook を起動する実行ファイルが無い"));
    };
    let program = program.to_string_lossy().into_owned();
    let mut argv = vec![program.as_str(), "hook", name];
    argv.extend_from_slice(args);
    run_with(&argv, spot.cwd, Some(&payload.to_string()), spot.env, spot.clean)
}

/// Reads the verdict from the stdout of a guard (no output, and JSON that has no verdict, are allow;
/// anything that cannot be read as a JSON object is bad-output).
pub(super) fn decision_of(stdout: &str) -> String {
    if stdout.trim().is_empty() {
        return "allow".to_string();
    }
    match serde_json::from_str::<serde_json::Value>(stdout) {
        Ok(serde_json::Value::Object(parsed)) => parsed
            .get("hookSpecificOutput")
            .and_then(|specific| specific.get("permissionDecision"))
            .map_or_else(
                || "allow".to_string(),
                |decision| decision.as_str().map_or_else(|| decision.to_string(), str::to_string),
            ),
        _ => "bad-output".to_string(),
    }
}

/// The verdict that `guard_decision` returns when the guard did not end in time. It is not one of the verdicts of the guard,
/// and a caller must not compare it with an expected verdict (a timeout is not a wrong answer).
pub(super) const TIMED_OUT: &str = "timed-out";

/// Feeds JSON directly to the guard and obtains only the verdict (the command is not run in a shell). Has it judge
/// in the clone of `root` (the cwd and the cwd of the payload). Returns (verdict, exit code).
pub(super) fn guard_decision(command: &str, args: &[&str], root: &Path, clean: bool) -> (String, i32) {
    let payload =
        serde_json::json!({"cwd": root.display().to_string(), "tool_name": "Bash", "tool_input": {"command": command}});
    let spot = HookSpot {
        cwd: root,
        env: &[],
        clean,
    };
    let out = hook_call("guard", args, &payload, spot);
    if out.timed_out {
        return (TIMED_OUT.to_string(), out.code);
    }
    if out.code != 0 {
        return (format!("error({})", out.code), out.code);
    }
    (decision_of(&out.stdout), 0)
}

/// A temporary directory for a probe (removed on drop, canonical path).
pub(super) fn probe_dir(label: &str) -> TempDir {
    let mut dir = TempDir::new(&format!("agents-harness-doctor-{label}-")).expect("temporary directory");
    let _ = dir.resolve();
    dir
}

/// A temporary clone that has the same settings as `root` but no mid-way marks such as a merge (→
/// docs/decisions/guard.md#guard-の判定表と-doctor-の-c05-は作業ツリーの途中の状態に依らない仮の-clone-で回す).
/// Even if this clone is in the middle of a merge, the probes of the generic rules are not affected by the in-progress
/// state.
pub(super) fn clean_tree(root: &Path) -> TempDir {
    let scratch = probe_dir("clean");
    run_with(&["git", "init", "-q", "."], &scratch.path, None, &[], true);
    let source = root.join(config::load::CONFIG_REL);
    if source.is_file() {
        let dest = scratch.path.join(config::load::CONFIG_REL);
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::copy(&source, &dest);
    }
    scratch
}

/// The row when a clone in the package form cannot launch the pinned version (C05 and others. The clone's form and the
/// reason go to evidence). The "installed" cell fails, so the "invocation" cell is not checked (a cascade), with the
/// reason in `notCheckedHere`.
pub(super) fn env_problem_row(id: &str, problems: &[String], origin: crate::agents::doctor::row::Origin) -> Row {
    let mut evidence = J::obj();
    evidence.set("treeForm", "package").set("env", problems.to_vec());
    note_not_checked(&mut evidence, "invocation", env_cascade_reason());
    Row::new(id, origin)
        .cells(PASS, FAIL, UNCHECKED)
        .evidence(evidence)
        .remediation(env_remediation(problems))
}

/// The row when a clone in the package form has no bootstrap and therefore does not launch hooks (→
/// docs/decisions/doctor.md#bootstrap-が無い-clone-では-hook-を起動せず-t10-の-1-件に数える).
/// The absence is counted as a fail at one place, T10; here the cell that cannot be checked without bootstrap is
/// `missing` (what to do, `why`, which says that sync delivers bootstrap, is the remediation), and a cell that the caller
/// does not check gets `why` in `notCheckedHere`.
pub(super) fn not_started_row(
    id: &str,
    cells: [crate::agents::doctor::row::Verdict; 3],
    why: &str,
    mut evidence: J,
    origin: crate::agents::doctor::row::Origin,
) -> Row {
    evidence.set("treeForm", "package");
    for (cell, value) in crate::agents::doctor::row::CELLS.iter().zip(cells) {
        if value == UNCHECKED {
            note_not_checked(&mut evidence, cell, why);
        }
    }
    Row::new(id, origin)
        .cells(cells[0], cells[1], cells[2])
        .evidence(evidence)
        .remediation(why)
}

#[cfg(test)]
mod tests {
    use super::{env_problem_row, not_started_row};
    use crate::agents::doctor::row::{FAIL, MISSING, NOT_CHECKED, PASS, UNCHECKED};
    use crate::here;
    use crate::pyjson::value::Json as J;

    // A pinned version that cannot be launched fails "installed" and leaves "invocation" unchecked, with the reason in
    // `notCheckedHere` (the neighbour, a missing bootstrap, has no reason there because its cell is missing, and keeps what
    // to do as the remediation).
    #[test]
    fn an_unlaunchable_pin_fails_installed_and_a_missing_bootstrap_leaves_invocation_missing() {
        let problem = env_problem_row("C05", &["x".to_string()], here!("test"));
        assert_eq!(
            (problem.configured, problem.installed, problem.invocation),
            (PASS, FAIL, UNCHECKED)
        );
        assert!(
            problem
                .evidence
                .get(NOT_CHECKED)
                .and_then(|reasons| reasons.get("invocation"))
                .is_some()
        );
        let started = not_started_row("C05", [PASS, PASS, MISSING], "sync で届ける", J::obj(), here!("test"));
        assert_eq!(
            (started.configured, started.installed, started.invocation),
            (PASS, PASS, MISSING)
        );
        assert_eq!(started.remediation, "sync で届ける");
        assert!(started.evidence.get(NOT_CHECKED).is_none());
    }
}
