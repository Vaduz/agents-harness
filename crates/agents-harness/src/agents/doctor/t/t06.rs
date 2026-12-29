//! T06: the markup of documents.

use crate::agents::doctor::common::cases::{Cases, cases_evidence};
use crate::agents::doctor::common::cell::{timed_out_cell_after, timed_out_reason_after_in};
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::settings::{docs_disabled_reason, docs_settings, value_json};
use crate::agents::doctor::common::spawn::own_command;
use crate::agents::doctor::conditions::conds::Conds;
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{Origin, Row, disabled, skipped};
use crate::config::typed;
use crate::doc::common::TRACKED_TIMEOUT;
use crate::doc::ways;
use crate::here;
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

/// The decision table of T06 (the sets that launch the markup checker in a temporary repository).
const T06_CASES: Cases = Cases {
    file: "crates/agents-harness/tests/doc_markup.rs",
};

/// The listing of the targets did not end in time: the checker is not run, and the invocation cell is not checked. The listing is the
/// one the checker reads (`TRACKED_TIMEOUT` seconds), so the reason names that limit and not the limit of the other processes of doctor.
const LISTING_TIMED_OUT: Exc = Exc {
    name: "timed_out",
    outcome: Outcome::NotChecked,
    arg: Arg::Process,
    reason: listing_timed_out_reason,
};

fn listing_timed_out_reason(lang: crate::i18n::Lang, shown: &str) -> String {
    timed_out_reason_after_in(lang, shown, TRACKED_TIMEOUT)
}

static MARKUP_CLEAN: Decl = Decl {
    id: "markup.exit_zero",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t06.cond.markup_exit_zero",
            "`harness markup` と同じチェックを実行し、終了コードが 0 になる"
        )
    },
    exceptions: &[LISTING_TIMED_OUT],
    reach: Reach::Always,
};

// The checker is built into the executable, so the settings and the installed cell have nothing to check.
static CONFIGURED_FIXED: Decl = fixed_pass("configured.fixed", "configured", &[]);
static INSTALLED_FIXED: Decl = fixed_pass("installed.fixed", "installed", &[]);

/// The declarations of T06, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED_FIXED, &INSTALLED_FIXED, &MARKUP_CLEAN];

/// The conditions of the cells that are always `pass`, to which the condition of the invocation cell is put.
fn fixed_conds() -> Conds {
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED_FIXED, "", true);
    conds.check(&INSTALLED_FIXED, "", true);
    conds
}

/// T06: whether the allowed markup is limited to 6 kinds. The checker is `check_markup::collect()` of the `doc` module
/// (the same range as `markup`).
///
/// The steps, in order: read the `[docs]` settings and answer `disabled` when it is off; list the targets with the function the
/// checker itself uses (`check_markup::listed_targets`: the tracked `.md` files minus the two exemption tables) and answer
/// the not-checked row when the listing did not end in time (`listing_timed_out_row`); build the evidence from the tables and the
/// counts (`markup_evidence`); answer `skipped` when there is no target; run the checker and turn its result into the row
/// (`result_row`). Each step reads only its arguments, except the listing and the checker.
pub fn check_markup() -> Vec<Row> {
    let origin = here!("check_markup");
    let docs = docs_settings();
    if !typed::truthy(&docs, "ENABLED") {
        return vec![disabled("T06", &docs_disabled_reason(), None, origin)];
    }
    let Some(targets) = crate::doc::check_markup::listed_targets(&docs) else {
        return vec![listing_timed_out_row(origin)];
    };
    let evidence = markup_evidence(&docs, &targets, crate::delivery::tree::delivered_files());
    if targets.is_empty() {
        return vec![skipped(
            "T06",
            &msg!("doctor.t06.no_targets", "記法をチェックする .md が 1 つも無い"),
            Some(evidence),
            origin,
        )];
    }
    let collected = crate::doc::check_markup::collect();
    let files: Vec<&str> = collected.problems.iter().map(|problem| problem.from.as_str()).collect();
    let remediation = if files.is_empty() {
        String::new()
    } else {
        fix_remediation(&ways::settings_text(root()), &files)
    };
    result_row(
        evidence,
        collected.exit_code(),
        collected.headline(),
        remediation,
        origin,
    )
}

/// The guidance for a failed check: fix the notation, or leave a file or a directory out (`files` holds the file of each
/// finding).
fn fix_remediation(settings: &str, files: &[&str]) -> String {
    let mut lines = vec![msg!("doctor.t06.fix", "harness markup を実行し、指摘された記法を直す")];
    lines.extend(files.first().map(|file| {
        msg!(
            "doctor.t06.fix_exempt",
            "直さないファイルは、{row}（1 ファイルに 1 行。そのファイルの記法を確認しなくなる）",
            row = ways::table_row(settings, "docs.markup_exempt", file)
        )
    }));
    lines.extend(ways::directory_row(
        settings,
        "docs.markup_exempt_dirs",
        files.iter().copied(),
    ));
    lines.join("\n")
}

/// The row for a listing of the targets that did not end in time: the targets are not known, so "there is no .md" cannot be said
/// and the checker is not run; the invocation cell is not checked (the settings and the installed cell keep their conditions).
fn listing_timed_out_row(origin: Origin) -> Row {
    let mut draft = Draft::of(fixed_conds(), J::obj());
    draft.evidence.set("checker", own_command("markup"));
    let shown = "git ls-files -- *.md";
    timed_out_cell_after(&mut draft.evidence, "invocation", shown, TRACKED_TIMEOUT);
    draft.conds.put_exc(&MARKUP_CLEAN, "", "timed_out", shown);
    draft.row("T06", origin)
}

/// The evidence before the checker runs: the checker, how the targets are chosen, the number of targets the checker
/// looks at (`targets` without the `delivered` files), and the two exemption tables as they are read. The number of
/// delivered files that were left out is added only when this clone has delivered files.
fn markup_evidence(docs: &[(String, crate::config::value::Value)], targets: &[String], delivered: &[String]) -> J {
    let checked = targets.iter().filter(|path| !delivered.contains(path)).count();
    let table_of = |name: &str| typed::get(docs, name).map_or_else(J::obj, value_json);
    let mut evidence = J::obj();
    evidence
        .set("checker", own_command("markup"))
        .set(
            "registry",
            if delivered.is_empty() {
                msg!(
                    "doctor.t06.registry",
                    "一覧は無い（追跡している .md の全部から [docs.markup_exempt] を除く）"
                )
            } else {
                msg!(
                    "doctor.t06.registry_without_delivered",
                    "一覧は無い（追跡している .md の全部から [docs.markup_exempt] と配布したファイルを除く）"
                )
            },
        )
        .set("targets", checked)
        .set("exempt", table_of("MARKUP_EXEMPT"))
        .set("exemptDirs", table_of("MARKUP_EXEMPT_DIRS"));
    if !delivered.is_empty() {
        evidence.set("deliveredExcluded", targets.len() - checked);
    }
    evidence
}

/// The T06 row after the checker ran: `exit` 0 passes, any other exit fails with `remediation` (empty when there is no
/// finding). `headline` is the summary line of the checker. The evidence from `markup_evidence` gets the exit, the headline and the note on the
/// decision table.
fn result_row(mut evidence: J, exit: i32, headline: String, remediation: String, origin: Origin) -> Vec<Row> {
    evidence.set("exit", i64::from(exit)).set("headline", vec![headline]);
    cases_evidence(&mut evidence, &T06_CASES);
    let ok = exit == 0;
    let mut conds = fixed_conds();
    conds.check(&MARKUP_CLEAN, "", ok);
    vec![
        Row::new("T06", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(remediation),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::conds::Outcome;
    use crate::agents::doctor::row::{FAIL, PASS};
    use crate::config::value::Value;
    use crate::test_support::strings;

    fn origin() -> Origin {
        here!("tests")
    }

    fn table(keys: &[&str]) -> Value {
        Value::Table(keys.iter().map(|key| ((*key).to_string(), Value::Bool(true))).collect())
    }

    // Without delivered files, `targets` counts every target and `deliveredExcluded` is absent. With delivered files, the
    // count leaves them out, `deliveredExcluded` counts them (only those that are targets), and the registry text differs.
    #[test]
    fn evidence_counts_targets_without_delivered_files() {
        let docs = vec![
            ("MARKUP_EXEMPT".to_string(), table(&["a.md"])),
            ("MARKUP_EXEMPT_DIRS".to_string(), table(&["docs/old/"])),
        ];
        let targets = strings(&["README.md", "x.md", "y.md"]);

        let plain = markup_evidence(&docs, &targets, &[]);
        assert_eq!(plain.get("targets"), Some(&J::from(3_i64)));
        assert!(plain.get("deliveredExcluded").is_none());
        assert_eq!(plain.get("exempt"), Some(&value_json(&table(&["a.md"]))));
        assert_eq!(plain.get("exemptDirs"), Some(&value_json(&table(&["docs/old/"]))));
        assert!(format!("{:?}", plain.get("checker")).contains("markup"));

        let delivered = strings(&["x.md", "y.md", "z.md"]);
        let with = markup_evidence(&docs, &targets, &delivered);
        assert_eq!(with.get("targets"), Some(&J::from(1_i64)));
        assert_eq!(with.get("deliveredExcluded"), Some(&J::from(2_i64)));
        assert_ne!(plain.get("registry"), with.get("registry"));
    }

    // A missing table is shown as an empty table, not left out.
    #[test]
    fn evidence_shows_a_missing_table_as_empty() {
        let evidence = markup_evidence(&[], &strings(&["a.md"]), &[]);
        assert_eq!(evidence.get("exempt"), Some(&J::obj()));
        assert_eq!(evidence.get("exemptDirs"), Some(&J::obj()));
    }

    // Exit 0 passes with no remediation; any other exit fails the last cell and has the remediation. Both keep the earlier
    // cells passing and put the exit and the headline in the evidence.
    #[test]
    fn the_row_follows_the_exit_of_the_checker() {
        let pass = result_row(J::obj(), 0, "ok".to_string(), String::new(), origin()).remove(0);
        assert_eq!(pass.id, "T06");
        assert_eq!((pass.configured, pass.installed, pass.invocation), (PASS, PASS, PASS));
        assert!(pass.remediation.is_empty());
        assert_eq!(pass.evidence.get("exit"), Some(&J::from(0_i64)));
        assert_eq!(pass.evidence.get("headline"), Some(&J::from(vec!["ok".to_string()])));
        assert!(pass.evidence.get("casesNotRun").is_some());

        let fail = result_row(J::obj(), 1, "bad".to_string(), fix_remediation("", &["a.md"]), origin()).remove(0);
        assert_eq!((fail.configured, fail.installed, fail.invocation), (PASS, PASS, FAIL));
        assert!(!fail.remediation.is_empty());
        assert_eq!(fail.evidence.get("exit"), Some(&J::from(1_i64)));
    }

    // The guidance has the way to fix and the row that leaves the first file out; the header is said to be there only when
    // it is.
    #[test]
    fn fix_remediation_names_the_row_of_the_first_file() {
        let written = fix_remediation("[docs.markup_exempt]\n", &["docs/a.md"]);
        assert!(written.contains("\"docs/a.md\" = \"<reason>\""), "{written}");
        assert!(written.contains("にある [docs.markup_exempt] の下に"), "{written}");
        assert_eq!(written.lines().count(), 3, "{written}");
        assert!(written.contains("\"docs/\" = \"<reason>\""), "{written}");
        assert_eq!(fix_remediation("", &["a.md"]).lines().count(), 2);
        let absent = fix_remediation("# [docs.markup_exempt]\n", &["docs/a.md"]);
        assert!(absent.contains("の見出しを足して"), "{absent}");
    }

    // A listing that did not end in time leaves the invocation cell not checked, with the process as the reason, and the other
    // two cells pass (the pair: a checker that ran has a condition that passes or fails by the exit code, in the test above).
    #[test]
    fn a_listing_that_timed_out_leaves_the_invocation_not_checked() {
        let row = listing_timed_out_row(origin());
        assert_eq!(
            (row.configured, row.installed, row.invocation),
            (PASS, PASS, crate::agents::doctor::row::UNCHECKED)
        );
        let last = row.conditions.last().expect("condition");
        assert_eq!(
            (last.id.as_str(), last.outcome),
            ("markup.exit_zero", Outcome::NotChecked)
        );
        assert!(last.reason.contains("git ls-files -- *.md"), "{}", last.reason);
        // The reason names the limit of the listing the checker reads, not the 60 seconds of the other processes of doctor.
        assert!(last.reason.contains(&TRACKED_TIMEOUT.to_string()), "{}", last.reason);
        assert!(!last.reason.contains("60"), "{}", last.reason);
        let ran = result_row(J::obj(), 1, "bad".to_string(), String::new(), origin()).remove(0);
        let ids: Vec<(&str, Outcome)> = ran.conditions.iter().map(|c| (c.id.as_str(), c.outcome)).collect();
        assert_eq!(
            ids,
            [
                ("configured.fixed", Outcome::Pass),
                ("installed.fixed", Outcome::Pass),
                ("markup.exit_zero", Outcome::Fail)
            ]
        );
    }
}
