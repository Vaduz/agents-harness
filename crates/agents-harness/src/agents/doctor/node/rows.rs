//! The rows of C16 to C19: one row per checker, judged by the conditions of `decls` from what running it came to.

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::conditions::conds::{Conds, Outcome as Cond};
use crate::agents::doctor::row::{Origin, Row};
use crate::msg;
use crate::pyjson::value::Json as J;
use crate::pytext::py_repr_str;

use super::decls::{CHECKER_FILE, DECLS, EXIT_ZERO, LISTED, MODULES_PRESENT};
use super::run::{How, Outcome, RUN_TIMEOUT};
use super::{NodeGuard, guard_off_row};

/// How much of the end of the output goes to evidence (lines, characters), and how many lines go to the remediation.
const TAIL_LINES: usize = 20;
const TAIL_CHARS: usize = 2000;
const REMEDIATION_LINES: usize = 5;

/// What a row needs besides the checker: the command that installs the dependencies.
pub(super) struct Setup {
    pub(super) install: String,
}

/// One checker of `NODE_CHECKS` as the row builders see it.
pub(super) struct Checker<'a> {
    pub(super) ident: &'a str,
    pub(super) name: &'a str,
    pub(super) script: &'a str,
    pub(super) exists: bool,
}

/// The command that installs the dependencies: `[node] install` when it is written, otherwise `<runner> install`.
pub(super) fn install_command(runner: &str) -> String {
    let written = crate::languages::node::settings("node")
        .map_or_default(|values| crate::config::typed::python_text(&values, "INSTALL"));
    if written.trim().is_empty() {
        format!("{runner} install")
    } else {
        written
    }
}

/// The row of a checker when the language guard turns Node off: out of scope (`skipped`, or `disabled` when
/// `[node] enabled = false`), with the reason of the guard.
pub(super) fn guard_off_checker_row(ident: &str, name: &str, script: &str, guard: &NodeGuard, origin: Origin) -> Row {
    let mut extra = J::obj();
    extra.set("check", name).set("script", script);
    guard_off_row(ident, guard, Some(extra), origin)
}

/// The row of a checker when nothing is listed in `[node] checks` and nothing is registered in `[node.commands]`: nothing is set up yet
/// (`missing`), and the remediation tells to write the name in `[node] checks` or register a command.
pub(super) fn not_set_up_row(ident: &str, name: &str, script: &str, origin: Origin) -> Row {
    let mut evidence = J::obj();
    evidence.set("check", name).set("script", script);
    // Nothing is listed, so no checker is looked at: every cell is `missing` by the condition that waits for the setting.
    let mut conds = Conds::new(DECLS);
    conds.put_exc(&LISTED, "", "not_set_up", "");
    conds.put_exc(&MODULES_PRESENT, "", "not_set_up", "");
    conds.put_exc(&EXIT_ZERO, "", "not_set_up", "");
    Row::new(ident, origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.node.checks_empty",
            "[node] checks が空。{name} を実行するには、[node] checks に {name} を書くか、[node.commands] に {name} のコマンドを書く",
            name = py_repr_str(name)
        ))
}

/// The row of a checker that is neither in `[node] checks` nor in `[node.commands]` while something else is (the setting says not to run
/// it): `disabled`.
pub(super) fn unlisted_row(ident: &str, name: &str, script: &str, origin: Origin) -> Row {
    let mut extra = J::obj();
    extra.set("script", script);
    let why = msg!(
        "doctor.node.not_listed",
        "[node] checks に {name} が無い（実行しない設定）",
        name = py_repr_str(name)
    );
    crate::agents::doctor::row::disabled(ident, &why, Some(extra), origin)
}

/// The last `lines` non-empty lines of `output`, cut to the last `chars` characters.
fn tail(output: &str, lines: usize, chars: usize) -> String {
    let kept: Vec<&str> = output.lines().filter(|line| !line.trim().is_empty()).collect();
    let text = kept[kept.len().saturating_sub(lines)..].join("\n");
    let count = text.chars().count();
    text.chars().skip(count.saturating_sub(chars)).collect()
}

/// The row of a listed checker, judged by its conditions (`LISTED`, `CHECKER_FILE` for a bundled one, `MODULES_PRESENT`, `EXIT_ZERO`): `configured` passes (it is listed or registered); `installed` is whether it can run (the bundled checker is in
/// the package, and the clone has `node_modules`); `invocation` is the exit code of the run (0 `pass`, 127 `missing`, other `fail`), and is not checked when it was not run or
/// timed out (the reason is in `notCheckedHere`; a timeout depends on the load of the machine, so it is a note, not a failure; the same as
/// the timeouts of mise in C08 and C31).
pub(super) fn listed_row(checker: &Checker, how: &How, outcome: Outcome, setup: &Setup, origin: Origin) -> Row {
    let name = checker.name;
    let shown = match how {
        How::Registered(command) => command.clone(),
        How::Bundled => format!("harness {name}"),
    };
    let mut draft = Draft::new(DECLS);
    draft.evidence.set("check", name);
    // `script` and `exists` are about the bundled checker, so a registered command, which does not run it, has neither.
    if matches!(how, How::Bundled) {
        draft
            .evidence
            .set("script", checker.script)
            .set("exists", checker.exists);
    }
    draft
        .evidence
        .set("command", shown.as_str())
        .set("registered", matches!(how, How::Registered(_)));
    let mut reasons = J::obj();
    draft.conds.put(&LISTED, "", Cond::Pass, "");
    if matches!(how, How::Bundled) {
        draft
            .conds
            .check(&CHECKER_FILE, "", !matches!(outcome, Outcome::NoScript));
    }
    let remediation = match outcome {
        Outcome::NoScript => {
            reasons.set(
                "invocation",
                msg!("doctor.node.no_script_reason", "チェッカーが無いので実行しない"),
            );
            draft.conds.put_exc(&MODULES_PRESENT, "", "script_missing", "");
            draft.conds.put_exc(&EXIT_ZERO, "", "no_script", "");
            msg!(
                "doctor.node.missing_script",
                "同梱のチェッカー {script} が無い。ハーネスのリポジトリでは git で元に戻し、派生リポジトリではハーネスの不具合として報告する",
                script = checker.script
            )
        }
        Outcome::NoModules => {
            draft.evidence.set("nodeModules", false);
            reasons.set(
                "invocation",
                msg!("doctor.node.no_modules_reason", "node_modules が無いので実行しない"),
            );
            draft.conds.put_exc(&MODULES_PRESENT, "", "no_modules", "");
            draft.conds.put_exc(&EXIT_ZERO, "", "no_modules", "");
            msg!(
                "doctor.node.no_modules",
                "node_modules が無い。依存パッケージをインストールする: {install}",
                install = setup.install
            )
        }
        Outcome::TimedOut => {
            // The item stays `implemented` (a check that did not end in time is not a finding), and an `implemented` item of this kind
            // keeps no remediation (T03), so what to change goes into the reason, the only text of the not-checked cell. Doctor cannot see
            // the result of a check that did not end in time, and asking the reader to run it would hand the check back.
            reasons.set(
                "invocation",
                msg!(
                    "doctor.node.timed_out",
                    "{command} が {seconds} 秒以内に終了しなかったので、確認していない（doctor は {seconds} 秒より長いチェックを待たない。doctor に確認させるには、{seconds} 秒以内に終わる範囲に絞ったコマンドを [node.commands] の {name} に書く）",
                    command = shown,
                    seconds = RUN_TIMEOUT,
                    name = checker.name
                ),
            );
            draft.conds.put(&MODULES_PRESENT, "", Cond::Pass, "");
            draft.conds.put_exc(&EXIT_ZERO, "", "timed_out", &shown);
            String::new()
        }
        Outcome::Ran {
            code,
            elapsed_ms,
            output,
        } => {
            draft.conds.put(&MODULES_PRESENT, "", Cond::Pass, "");
            draft
                .evidence
                .set("exitCode", i64::from(code))
                .set("elapsedMs", i64::try_from(elapsed_ms).unwrap_or(i64::MAX));
            ran_remediation(&mut draft, &shown, code, &output)
        }
    };
    if reasons.get("invocation").is_some() {
        draft.evidence.set(crate::agents::doctor::row::NOT_CHECKED, reasons);
    }
    draft.row(checker.ident, origin).remediation(remediation)
}

/// The `invocation` condition and the remediation of a checker that ran and ended with `code`: 0 passes; 127 is `missing` (the
/// command or its tool is not found); any other code fails. The tail of the output goes to evidence, and a short tail to the
/// remediation.
fn ran_remediation(draft: &mut Draft, shown: &str, code: i32, output: &str) -> String {
    if code == 0 {
        draft.conds.put(&EXIT_ZERO, "", Cond::Pass, "");
        return String::new();
    }
    draft.evidence.set("output", tail(output, TAIL_LINES, TAIL_CHARS));
    let brief = tail(output, REMEDIATION_LINES, TAIL_CHARS).replace('\n', " / ");
    if code == 127 {
        draft.conds.put_exc(&EXIT_ZERO, "", "not_found", shown);
        msg!(
            "doctor.node.not_found",
            "{command} か、bun か typescript が見つからない（終了コード 127）。見つからないものをインストールするか、[node.commands] のコマンドを直す。出力の末尾: {tail}",
            command = shown,
            tail = brief
        )
    } else {
        draft.conds.put(&EXIT_ZERO, "", Cond::Fail, format!("exit {code}"));
        msg!(
            "doctor.node.failed",
            "{command} が終了コード {code} で終わった。出力の指摘を直す。出力の末尾: {tail}",
            command = shown,
            code = code,
            tail = brief
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::{FAIL, MISSING, PASS, UNCHECKED};
    use crate::here;

    fn origin() -> Origin {
        here!("tests")
    }

    fn guard(by_setting: bool) -> NodeGuard {
        NodeGuard {
            enabled: false,
            reason: "no package.json".to_string(),
            by_setting,
            runner: "npm".to_string(),
        }
    }

    // When the guard is off because the language is absent, the row is `skipped`; when `[node] enabled = false` is the
    // cause, it is `disabled`. Both keep the reason of the guard and have no checked cell, whether or not the script
    // exists. A pair: the same guard text gives a different state by the cause.
    #[test]
    fn a_guard_that_is_off_gives_skipped_or_disabled_by_its_cause() {
        let skipped = guard_off_checker_row("C16", "exports", "a/check-exports.ts", &guard(false), origin());
        assert_eq!(skipped.id, "C16");
        assert_eq!(
            crate::agents::doctor::row::item_state(&skipped),
            crate::agents::doctor::row::State::Skipped
        );
        assert_eq!(
            (skipped.configured, skipped.installed, skipped.invocation),
            (UNCHECKED, UNCHECKED, UNCHECKED)
        );
        assert_eq!(skipped.evidence.get("reason"), Some(&J::from("no package.json")));
        assert_eq!(skipped.evidence.get("check"), Some(&J::from("exports")));
        assert_eq!(skipped.evidence.get("script"), Some(&J::from("a/check-exports.ts")));

        let disabled = guard_off_checker_row("C16", "exports", "a/check-exports.ts", &guard(true), origin());
        assert_eq!(
            crate::agents::doctor::row::item_state(&disabled),
            crate::agents::doctor::row::State::Disabled
        );
        assert_eq!(disabled.evidence.get("reason"), Some(&J::from("no package.json")));
    }

    // An empty `[node] checks` gives `missing` (all 3 cells missing, with what to write); a list that has other names
    // and not this one gives `disabled` with the reason and no `check` in evidence. A pair on the same checker.
    #[test]
    fn an_empty_list_is_missing_and_a_list_without_the_name_is_disabled() {
        let empty = not_set_up_row("C17", "cycles", "a/check-cycles.ts", origin());
        assert_eq!(
            crate::agents::doctor::row::item_state(&empty),
            crate::agents::doctor::row::State::Missing
        );
        assert!(empty.remediation.contains("cycles") && empty.remediation.contains("[node] checks"));
        assert_eq!(empty.evidence.get("script"), Some(&J::from("a/check-cycles.ts")));

        let unlisted = unlisted_row("C17", "cycles", "a/check-cycles.ts", origin());
        assert_eq!(
            crate::agents::doctor::row::item_state(&unlisted),
            crate::agents::doctor::row::State::Disabled
        );
        assert!(unlisted.evidence.get("check").is_none());
        assert_eq!(unlisted.evidence.get("script"), Some(&J::from("a/check-cycles.ts")));
        let reason = unlisted.evidence.get("reason").expect("reason");
        assert!(format!("{reason:?}").contains("cycles"));
    }

    fn setup() -> Setup {
        Setup {
            install: "bun install".to_string(),
        }
    }

    fn checker(exists: bool) -> Checker<'static> {
        Checker {
            ident: "C18",
            name: "mocks",
            script: "a/check-mocks.ts",
            exists,
        }
    }

    fn ran(code: i32, output: &str) -> Outcome {
        Outcome::Ran {
            code,
            elapsed_ms: 12,
            output: output.to_string(),
        }
    }

    // A listed checker that ran is judged by its exit code: 0 passes every cell (implemented, nothing to fix), another code
    // fails the invocation cell (defect; the end of the output is in evidence and the remediation), and 127 is `missing`
    // (partial; the command, bun or typescript is not there yet). A bundled checker and a registered command are judged the same way,
    // and the command shown is the registered one or `harness <name>`.
    #[test]
    fn a_checker_that_ran_is_judged_by_its_exit_code() {
        let state = crate::agents::doctor::row::item_state;
        let bundled = How::Bundled;
        let found = listed_row(&checker(true), &bundled, ran(0, "ok\n"), &setup(), origin());
        assert_eq!(
            (found.configured, found.installed, found.invocation),
            (PASS, PASS, PASS)
        );
        assert_eq!(state(&found), crate::agents::doctor::row::State::Implemented);
        assert!(found.remediation.is_empty());
        assert_eq!(found.evidence.get("command"), Some(&J::from("harness mocks")));
        assert_eq!(found.evidence.get("registered"), Some(&J::from(false)));
        assert_eq!(found.evidence.get("script"), Some(&J::from("a/check-mocks.ts")));
        assert_eq!(found.evidence.get("exists"), Some(&J::from(true)));
        assert_eq!(found.evidence.get("exitCode"), Some(&J::from(0_i64)));
        assert!(found.evidence.get("output").is_none());

        let registered = How::Registered("bun scripts/check-mocks.ts".to_string());
        let lost = listed_row(&checker(true), &registered, ran(1, "a\n✗ 3 件\n"), &setup(), origin());
        assert_eq!((lost.configured, lost.installed, lost.invocation), (PASS, PASS, FAIL));
        assert_eq!(state(&lost), crate::agents::doctor::row::State::Defect);
        assert_eq!(lost.evidence.get("registered"), Some(&J::from(true)));
        assert!(lost.evidence.get("script").is_none() && lost.evidence.get("exists").is_none());
        assert_eq!(lost.evidence.get("output"), Some(&J::from("a\n✗ 3 件")));
        assert!(lost.remediation.contains("bun scripts/check-mocks.ts") && lost.remediation.contains("✗ 3 件"));

        let absent = listed_row(
            &checker(true),
            &registered,
            ran(127, "sh: bun: not found\n"),
            &setup(),
            origin(),
        );
        assert_eq!(
            (absent.configured, absent.installed, absent.invocation),
            (PASS, PASS, MISSING)
        );
        assert_eq!(state(&absent), crate::agents::doctor::row::State::Partial);
        assert!(absent.remediation.contains("127") && absent.remediation.contains("bun: not found"));
    }

    // A checker that was not run, or did not end in time, has no checked invocation cell and says why in `notCheckedHere`.
    // No `node_modules` is `missing` for `installed` (partial) and the remediation is the install command; a timeout is a note, not
    // a failure (implemented); a bundled checker that is not in the package is a defect with the script named. A pair on one checker:
    // with `node_modules` it runs (above), without it does not.
    #[test]
    fn a_checker_that_did_not_run_says_why() {
        let state = crate::agents::doctor::row::item_state;
        let bundled = How::Bundled;
        let none = listed_row(&checker(true), &bundled, Outcome::NoModules, &setup(), origin());
        assert_eq!(
            (none.configured, none.installed, none.invocation),
            (PASS, MISSING, UNCHECKED)
        );
        assert_eq!(state(&none), crate::agents::doctor::row::State::Partial);
        assert!(none.remediation.contains("bun install"));
        assert!(none.evidence.get(crate::agents::doctor::row::NOT_CHECKED).is_some());
        assert!(none.evidence.get("exitCode").is_none());

        let slow = listed_row(&checker(true), &bundled, Outcome::TimedOut, &setup(), origin());
        assert_eq!(
            (slow.configured, slow.installed, slow.invocation),
            (PASS, PASS, UNCHECKED)
        );
        assert_eq!(state(&slow), crate::agents::doctor::row::State::Implemented);
        // The reason names the command, the seconds and what to register; the item keeps no remediation, so T03 (which fails an `implemented`
        // item that hands the user something to do) passes it, and doctor's exit code is not changed by a slow check. Failing example: the
        // same row with a remediation fails T03.
        let reason = slow
            .evidence
            .get(crate::agents::doctor::row::NOT_CHECKED)
            .and_then(|part| part.get("invocation"))
            .map_or_default(|v| format!("{v:?}"));
        assert!(
            reason.contains("harness mocks")
                && reason.contains("120")
                && reason.contains("[node.commands]")
                && reason.contains("mocks に書く"),
            "{reason}"
        );
        assert!(slow.remediation.is_empty());
        let passed = crate::agents::doctor::t::t03::check_t03(std::slice::from_ref(&slow));
        assert_eq!(
            (passed.configured, passed.installed, passed.invocation),
            (PASS, PASS, PASS)
        );
        let noted = listed_row(&checker(true), &bundled, Outcome::TimedOut, &setup(), origin())
            .remediation("登録する".to_string());
        let caught = crate::agents::doctor::t::t03::check_t03(&[noted]);
        assert_eq!(caught.invocation, FAIL);

        let lost = listed_row(&checker(false), &bundled, Outcome::NoScript, &setup(), origin());
        assert_eq!(
            (lost.configured, lost.installed, lost.invocation),
            (PASS, FAIL, UNCHECKED)
        );
        assert_eq!(state(&lost), crate::agents::doctor::row::State::Defect);
        assert!(lost.remediation.contains("a/check-mocks.ts"));
    }

    // The conditions follow the same cases. A missing bundled checker fails `checker.file` and `node_modules.present` is not looked at
    // (not checked, the checker being the cause), so is `exit.zero`; a clone without `node_modules` passes `checker.file` and is `missing` for
    // `node_modules.present`; a timeout is not checked for `exit.zero` only, with the guidance of what to register in the reason (the only text
    // of that line in `-v`); a registered command has no `checker.file`.
    #[test]
    fn the_conditions_follow_the_outcome_of_the_run() {
        let result = |row: &Row, id: &str| {
            row.conditions
                .iter()
                .find(|c| c.id == id)
                .map(|c| (c.outcome, c.reason.clone()))
        };
        let bundled = How::Bundled;
        let lost = listed_row(&checker(false), &bundled, Outcome::NoScript, &setup(), origin());
        assert_eq!(result(&lost, "checker.file").map(|r| r.0), Some(Cond::Fail));
        assert_eq!(
            result(&lost, "node_modules.present").map(|r| r.0),
            Some(Cond::NotChecked)
        );
        assert_eq!(result(&lost, "exit.zero").map(|r| r.0), Some(Cond::NotChecked));

        let none = listed_row(&checker(true), &bundled, Outcome::NoModules, &setup(), origin());
        assert_eq!(result(&none, "checker.file").map(|r| r.0), Some(Cond::Pass));
        assert_eq!(result(&none, "node_modules.present").map(|r| r.0), Some(Cond::Missing));

        let slow = listed_row(&checker(true), &bundled, Outcome::TimedOut, &setup(), origin());
        assert_eq!(result(&slow, "node_modules.present").map(|r| r.0), Some(Cond::Pass));
        let (outcome, reason) = result(&slow, "exit.zero").expect("condition");
        assert_eq!(outcome, Cond::NotChecked);
        assert!(
            reason.contains("harness mocks") && reason.contains("120") && reason.contains("[node.commands]"),
            "{reason}"
        );

        let registered = How::Registered("bun a.ts".to_string());
        let row = listed_row(&checker(true), &registered, ran(0, ""), &setup(), origin());
        assert!(result(&row, "checker.file").is_none());
        assert_eq!(result(&row, "exit.zero").map(|r| r.0), Some(Cond::Pass));
    }

    // Only the end of the output is kept: the last non-empty lines, cut to the last characters.
    #[test]
    fn only_the_end_of_the_output_is_kept() {
        assert_eq!(tail("a\n\nb\nc\n", 2, 100), "b\nc");
        assert_eq!(tail("a\nb\n", 5, 100), "a\nb");
        assert_eq!(tail("abcdef\n", 5, 3), "def");
        assert_eq!(tail("", 5, 3), "");
    }
}
