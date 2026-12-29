//! C09: the per-session ledger. Two sessions edit in the temporary repository, and each ledger holds only its own edit.

use crate::agents::doctor::conditions::words::Arg;
use std::path::{Path, PathBuf};

use crate::agents::doctor::c::launch::{env_problem_row, not_started_row};
use crate::agents::doctor::common::cell::timed_out_cell;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::{INSTALL_PROBLEM, NO_BOOTSTRAP, PROCESS_TIMED_OUT};
use crate::agents::doctor::row::{MISSING, Origin, Row};
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

use super::{CONFIGURED, LAUNCHABLE};

fn not_launched_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c09.cond.not_launched",
        "固定したバージョンを起動できないので、確認していない"
    )
}

static LEDGERS_EXIST: Decl = Decl {
    id: "ledgers.exist",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c09.cond.ledgers_exist",
            "一時リポジトリで 2 つのセッションが編集すると、セッションごとの編集の記録のファイルが作られる"
        )
    },
    exceptions: &[
        NO_BOOTSTRAP,
        PROCESS_TIMED_OUT,
        Exc {
            name: "not_launched",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: not_launched_reason,
        },
    ],
    reach: Reach::Always,
};

static LEDGERS_SEPARATE: Decl = Decl {
    id: "ledgers.separate",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c09.cond.ledgers_separate",
            "それぞれの編集の記録に、そのセッションの編集だけがある（別のセッションの編集が混ざらない）"
        )
    },
    exceptions: &[NO_BOOTSTRAP, PROCESS_TIMED_OUT, INSTALL_PROBLEM],
    reach: Reach::Always,
};

/// The declarations of C09, in the order they are shown.
pub static C09_DECLS: &[&Decl] = &[&CONFIGURED, &LAUNCHABLE, &LEDGERS_EXIST, &LEDGERS_SEPARATE];

/// The C09 row when the pinned version cannot be launched: the "installed" cell fails with `reason`, and the "invocation" cell is not checked
/// (`problems` are the problems of the install).
pub(super) fn install_problem_row(problems: &[String], reason: &str, origin: Origin) -> Row {
    let mut conds = Conds::new(C09_DECLS);
    conds.check(&CONFIGURED, "", true);
    conds.put(&LAUNCHABLE, "", Outcome::Fail, reason);
    conds.put_exc(&LEDGERS_EXIST, "", "not_launched", "");
    conds.put_exc(&LEDGERS_SEPARATE, "", "install_problem", "");
    env_problem_row("C09", problems, origin).judged(conds)
}

/// The C09 row when there is no bootstrap: not set up (all 3 cells are missing), and the remediation says that sync delivers bootstrap.
pub(super) fn no_bootstrap_row(why: &str, origin: Origin) -> Row {
    let mut conds = Conds::new(C09_DECLS);
    for decl in C09_DECLS {
        conds.put_exc(decl, "", "no_bootstrap", why);
    }
    not_started_row("C09", [MISSING, MISSING, MISSING], why, J::obj(), origin).judged(conds)
}

/// The first argument of the `format` calls (the formatted paths), sorted.
pub(super) fn formatted_paths(calls: &[Vec<String>]) -> Vec<String> {
    let mut formatted: Vec<String> = calls
        .iter()
        .filter(|call| call.len() > 1 && call[0] == "format")
        .map(|call| call[1].clone())
        .collect();
    formatted.sort();
    formatted
}

/// The ledger file of `session`.
pub(super) fn ledger_path(repo: &Path, session: &str) -> PathBuf {
    repo.join("log/agent").join(format!("{session}.paths"))
}

/// The paths recorded in the ledger of `session` (empty when it cannot be read).
pub(super) fn ledger_rows(repo: &Path, session: &str) -> Vec<String> {
    std::fs::read_to_string(ledger_path(repo, session))
        .map_or_default(|text| text.split_whitespace().map(str::to_string).collect())
}

/// What the two sessions left behind: the paths in each session's ledger, whether both ledger files exist, and the paths the
/// recording tool saw formatted.
pub(super) struct Ledgers {
    pub a: Vec<String>,
    pub b: Vec<String>,
    pub exist: bool,
    pub formatted: Vec<String>,
}

/// The C09 row: the ledgers of the two sessions exist (installed) and each holds only its own edit (invocation).
/// `timed_out` is the process that did not end in time, if any: the ledgers are then not known to be complete, so the
/// cells that depend on them are not checked (a ledger that exists, and ledgers already mixed, still count).
pub(super) fn c09_row(ledgers: Ledgers, timed_out: Option<&str>, origin: Origin) -> Row {
    let Ledgers {
        a: rows_a,
        b: rows_b,
        exist: ledgers_exist,
        formatted,
    } = ledgers;
    let separate = rows_a == ["a.txt"] && rows_b == ["b.txt"];
    let mixed = rows_a.iter().any(|path| path == "b.txt") || rows_b.iter().any(|path| path == "a.txt");
    let mut draft = Draft::new(C09_DECLS);
    draft
        .evidence
        .set("ledgerA", rows_a)
        .set("ledgerB", rows_b)
        .set("separate", separate)
        .set("formatInvoked", formatted);
    draft.conds.check(&CONFIGURED, "", true);
    draft.conds.check(&LAUNCHABLE, "", true);
    match timed_out {
        Some(shown) if !mixed => {
            // Put first so that `notCheckedHere` lists the invocation cell before the installed cell.
            timed_out_cell(&mut draft.evidence, "invocation", shown);
            if ledgers_exist {
                draft.conds.check(&LEDGERS_EXIST, "", true);
            } else {
                draft.put_timed_out(&LEDGERS_EXIST, "", shown);
            }
            draft.put_timed_out(&LEDGERS_SEPARATE, "", shown);
        }
        _ => {
            draft.conds.check(&LEDGERS_EXIST, "", ledgers_exist);
            draft.conds.check(&LEDGERS_SEPARATE, "", separate);
        }
    }
    let mixed_up = draft.conds.has("invocation", Outcome::Fail);
    draft.row("C09", origin).remediation(if mixed_up {
        msg!("doctor.c09.mixed", "編集の記録がセッションごとに正しく分かれていない。ハーネスを入れたリポジトリでは、まず harness sync --check を実行し、差があれば harness sync を実行する。差が無ければハーネスの不具合なので、`harness doctor --json` の C09 の evidence を添えてハーネスのリポジトリに報告する")
    } else {
        String::new()
    })
}

#[cfg(test)]
mod tests {
    use super::{Ledgers, c09_row, formatted_paths};
    use crate::agents::doctor::c::c09_c10::repo::split_calls;
    use crate::agents::doctor::conditions::conds::Outcome;
    use crate::agents::doctor::row::{FAIL, PASS, Row, UNCHECKED};
    use crate::here;
    use crate::test_support::strings;

    fn calls(text: &str) -> Vec<Vec<String>> {
        split_calls(text)
    }

    fn ledgers(a: &[&str], b: &[&str], exist: bool) -> Ledgers {
        Ledgers {
            a: strings(a),
            b: strings(b),
            exist,
            formatted: vec![],
        }
    }

    #[test]
    fn formatted_paths_are_sorted_and_only_from_format_calls_with_an_argument() {
        let all = calls("format\tb.txt\nlint\tz.txt\nformat\nformat\ta.txt\n");
        assert_eq!(formatted_paths(&all), strings(&["a.txt", "b.txt"]));
    }

    #[test]
    fn c09_passes_when_each_ledger_holds_only_its_own_path() {
        let row = c09_row(ledgers(&["a.txt"], &["b.txt"], true), None, here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, PASS, PASS));
        assert!(row.remediation.is_empty());
    }

    #[test]
    fn c09_fails_when_the_ledgers_are_mixed_and_the_installed_cell_follows_their_existence() {
        let mixed = c09_row(ledgers(&["a.txt", "b.txt"], &["b.txt"], true), None, here!("test"));
        assert_eq!(mixed.invocation, FAIL);
        assert!(!mixed.remediation.is_empty());
        let missing = c09_row(ledgers(&[], &[], false), None, here!("test"));
        assert_eq!((missing.installed, missing.invocation), (FAIL, FAIL));
    }

    // Each failing condition falls alone: mixed ledgers fail only that they are separate (the ledgers exist). A timeout leaves the
    // conditions it hides not checked, with the process as the reason, and the conditions already settled keep their result.
    #[test]
    fn each_condition_of_c09_falls_alone() {
        let outcome = |row: &Row, id: &str| {
            row.conditions
                .iter()
                .find(|c| c.id == id)
                .map_or_else(|| panic!("{id}"), |c| (c.outcome, c.reason.clone()))
        };
        let mixed = c09_row(ledgers(&["a.txt", "b.txt"], &["b.txt"], true), None, here!("test"));
        assert_eq!(outcome(&mixed, "ledgers.exist").0, Outcome::Pass);
        assert_eq!(outcome(&mixed, "ledgers.separate").0, Outcome::Fail);
        let slow = c09_row(
            ledgers(&["a.txt"], &[], true),
            Some("harness hook post-format"),
            here!("test"),
        );
        assert_eq!(outcome(&slow, "ledgers.exist").0, Outcome::Pass);
        let (result, reason) = outcome(&slow, "ledgers.separate");
        assert_eq!(result, Outcome::NotChecked);
        assert!(reason.contains("harness hook post-format"), "{reason}");
    }

    // A hook that did not end in time leaves a ledger that is not known to be complete: the cells that depend on it are not
    // checked and there is no remediation. A ledger that is already mixed still fails, and with no timeout the pair of
    // examples above holds.
    #[test]
    fn a_timeout_leaves_c09_not_checked_unless_a_finding_already_stands() {
        let shown = Some("harness hook post-format");
        let slow = c09_row(ledgers(&["a.txt"], &[], true), shown, here!("test"));
        assert_eq!((slow.installed, slow.invocation), (PASS, UNCHECKED));
        assert!(slow.remediation.is_empty());
        let no_ledger = c09_row(ledgers(&[], &[], false), shown, here!("test"));
        assert_eq!((no_ledger.installed, no_ledger.invocation), (UNCHECKED, UNCHECKED));
        assert_eq!(
            no_ledger.evidence.get("timedOut"),
            Some(&crate::pyjson::value::Json::Bool(true))
        );
        let mixed = c09_row(ledgers(&["a.txt", "b.txt"], &["b.txt"], true), shown, here!("test"));
        assert_eq!(mixed.invocation, FAIL);
        assert!(!mixed.remediation.is_empty());
    }
}
