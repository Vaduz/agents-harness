//! C10: the check at the end of a turn. The Stop of a session checks only its own edit, and a second Stop does nothing.

use crate::agents::doctor::c::launch::{env_problem_row, not_started_row};
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::{INSTALL_PROBLEM, NO_BOOTSTRAP, PROCESS_TIMED_OUT};
use crate::agents::doctor::row::{MISSING, Origin, Row};
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

use super::{CONFIGURED, LAUNCHABLE};

static STOP_OWN: Decl = Decl {
    id: "stop.own_edits_only",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c10.cond.own_edits_only",
            "ターンの終わりのチェック（Stop）に渡されるファイルのパスが、そのセッション自身が編集したファイルだけである"
        )
    },
    exceptions: &[NO_BOOTSTRAP, PROCESS_TIMED_OUT, INSTALL_PROBLEM],
    reach: Reach::Always,
};

static STOP_SECOND: Decl = Decl {
    id: "stop.second_skipped",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c10.cond.second_skipped",
            "続けて 2 回目の Stop を実行しても、何もしない"
        )
    },
    exceptions: &[NO_BOOTSTRAP, PROCESS_TIMED_OUT, INSTALL_PROBLEM],
    reach: Reach::Always,
};

/// The declarations of C10, in the order they are shown.
pub static C10_DECLS: &[&Decl] = &[&CONFIGURED, &LAUNCHABLE, &STOP_OWN, &STOP_SECOND];

/// The C10 row when the pinned version cannot be launched: the "installed" cell fails with `reason`, and the "invocation" cell is not checked
/// (`problems` are the problems of the install).
pub(super) fn install_problem_row(problems: &[String], reason: &str, origin: Origin) -> Row {
    let mut conds = Conds::new(C10_DECLS);
    conds.check(&CONFIGURED, "", true);
    conds.put(&LAUNCHABLE, "", Outcome::Fail, reason);
    conds.put_exc(&STOP_OWN, "", "install_problem", "");
    conds.put_exc(&STOP_SECOND, "", "install_problem", "");
    env_problem_row("C10", problems, origin).judged(conds)
}

/// The C10 row when there is no bootstrap: not set up (all 3 cells are missing), and the remediation says that sync delivers bootstrap.
pub(super) fn no_bootstrap_row(why: &str, origin: Origin) -> Row {
    let mut conds = Conds::new(C10_DECLS);
    for decl in C10_DECLS {
        conds.put_exc(decl, "", "no_bootstrap", why);
    }
    not_started_row("C10", [MISSING, MISSING, MISSING], why, J::obj(), origin).judged(conds)
}

/// The arguments of the first `lint` call (the paths that Stop checked); empty when there was no `lint` call.
fn lint_targets(calls: &[Vec<String>]) -> Vec<String> {
    calls
        .iter()
        .find(|call| call.first().map(String::as_str) == Some("lint"))
        .map_or_default(|call| call[1..].to_vec())
}

/// The `format` calls among `calls`, as JSON arrays.
fn format_calls(calls: &[Vec<String>]) -> Vec<J> {
    calls
        .iter()
        .filter(|call| call.first().map(String::as_str) == Some("format"))
        .map(|call| J::from(call.clone()))
        .collect()
}

/// The C10 row from the calls that the first Stop added (`new_calls`) and whether the second Stop was skipped. It passes
/// only when the checked paths are exactly this session's own edit and the second Stop did nothing.
pub(super) fn c10_row(new_calls: &[Vec<String>], skipped_second: bool, timed_out: Option<&str>, origin: Origin) -> Row {
    let targets = lint_targets(new_calls);
    let only_own = targets == ["a.txt"];
    let mut draft = Draft::new(C10_DECLS);
    draft
        .evidence
        .set("lintTargets", targets)
        .set("onlyOwnEdits", only_own)
        .set("secondStopSkipped", skipped_second)
        .set("formatCalls", J::Array(format_calls(new_calls)));
    let ok = only_own && skipped_second;
    draft.conds.check(&CONFIGURED, "", true);
    draft.conds.check(&LAUNCHABLE, "", true);
    // A Stop that did not end in time leaves no calls to judge. Lint targets that are already wrong still count.
    match timed_out {
        Some(shown) if !ok && (new_calls.is_empty() || only_own) => {
            if only_own {
                draft.conds.check(&STOP_OWN, "", true);
            } else {
                draft.put_timed_out(&STOP_OWN, "", shown);
            }
            draft.put_timed_out(&STOP_SECOND, "", shown);
        }
        _ => {
            draft.conds.check(&STOP_OWN, "", only_own);
            draft.conds.check(&STOP_SECOND, "", skipped_second);
        }
    }
    let wrong = draft.conds.has("invocation", Outcome::Fail);
    draft.row("C10", origin).remediation(if wrong {
        msg!("doctor.c10.not_own", "ターンの終わりのチェック（Stop）が、そのセッションが編集したファイルだけを対象にしていないか、2 回目も実行している。ハーネスを入れたリポジトリでは、まず harness sync --check を実行し、差があれば harness sync を実行する。差が無ければハーネスの不具合なので、`harness doctor --json` の C10 の evidence を添えてハーネスのリポジトリに報告する")
    } else {
        String::new()
    })
}

#[cfg(test)]
mod tests {
    use super::{c10_row, format_calls, lint_targets};
    use crate::agents::doctor::c::c09_c10::repo::split_calls;
    use crate::agents::doctor::conditions::conds::Outcome;
    use crate::agents::doctor::row::{FAIL, PASS, Row, UNCHECKED};
    use crate::here;
    use crate::test_support::strings;

    fn calls(text: &str) -> Vec<Vec<String>> {
        split_calls(text)
    }

    #[test]
    fn the_lint_targets_are_the_arguments_of_the_first_lint_call() {
        let all = calls("format\ta.txt\nlint\ta.txt\nlint\tb.txt\n");
        assert_eq!(lint_targets(&all), strings(&["a.txt"]));
        assert!(lint_targets(&calls("format\ta.txt\n")).is_empty());
    }

    #[test]
    fn format_calls_keep_only_the_format_lines() {
        assert_eq!(format_calls(&calls("format\ta.txt\nlint\ta.txt\n")).len(), 1);
        assert!(format_calls(&calls("lint\ta.txt\n")).is_empty());
    }

    // A second Stop that ran fails only that it was skipped (the own-edit condition passes), and another session's edit fails only the
    // own-edit condition. A timeout leaves the condition it hides not checked, with the process as the reason, and the condition already
    // settled keeps its result.
    #[test]
    fn each_condition_of_c10_falls_alone() {
        let outcome = |row: &Row, id: &str| {
            row.conditions
                .iter()
                .find(|c| c.id == id)
                .map_or_else(|| panic!("{id}"), |c| (c.outcome, c.reason.clone()))
        };
        let ran_twice = c10_row(&calls("lint\ta.txt\n"), false, None, here!("test"));
        assert_eq!(outcome(&ran_twice, "stop.own_edits_only").0, Outcome::Pass);
        assert_eq!(outcome(&ran_twice, "stop.second_skipped").0, Outcome::Fail);
        let other = c10_row(&calls("lint\ta.txt\tb.txt\n"), true, None, here!("test"));
        assert_eq!(outcome(&other, "stop.own_edits_only").0, Outcome::Fail);
        assert_eq!(outcome(&other, "stop.second_skipped").0, Outcome::Pass);
        let timed = c10_row(
            &calls("lint\ta.txt\n"),
            false,
            Some("harness hook session-stop"),
            here!("test"),
        );
        assert_eq!(outcome(&timed, "stop.own_edits_only").0, Outcome::Pass);
        assert_eq!(outcome(&timed, "stop.second_skipped").0, Outcome::NotChecked);
        let none = c10_row(&[], true, Some("harness hook session-stop"), here!("test"));
        assert_eq!(outcome(&none, "stop.own_edits_only").0, Outcome::NotChecked);
    }

    #[test]
    fn c10_passes_when_only_the_own_edit_is_checked_and_the_second_stop_is_skipped() {
        let row = c10_row(&calls("lint\ta.txt\n"), true, None, here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, PASS, PASS));
        assert!(row.remediation.is_empty());
    }

    #[test]
    fn c10_fails_for_another_sessions_edit_no_lint_call_or_a_second_stop_that_ran() {
        assert_eq!(
            c10_row(&calls("lint\ta.txt\tb.txt\n"), true, None, here!("test")).invocation,
            FAIL
        );
        assert_eq!(
            c10_row(&calls("format\ta.txt\n"), true, None, here!("test")).invocation,
            FAIL
        );
        let ran_twice = c10_row(&calls("lint\ta.txt\n"), false, None, here!("test"));
        assert_eq!(ran_twice.invocation, FAIL);
        assert!(!ran_twice.remediation.is_empty());
    }

    // A Stop that did not end in time leaves no calls to judge: the cells that depend on it are not checked and there is no remediation.
    // Lint targets that are already wrong still fail, and with no timeout the pair of examples above holds.
    #[test]
    fn a_timeout_leaves_c10_not_checked_unless_a_finding_already_stands() {
        let stop = Some("harness hook session-stop");
        let no_calls = c10_row(&[], true, stop, here!("test"));
        assert_eq!(no_calls.invocation, UNCHECKED);
        assert!(no_calls.remediation.is_empty());
        let own = c10_row(&calls("lint\ta.txt\n"), false, stop, here!("test"));
        assert_eq!(own.invocation, UNCHECKED);
        let wrong = c10_row(&calls("lint\ta.txt\tb.txt\n"), true, stop, here!("test"));
        assert_eq!(wrong.invocation, FAIL);
        assert_eq!(c10_row(&[], true, None, here!("test")).invocation, FAIL);
    }
}
