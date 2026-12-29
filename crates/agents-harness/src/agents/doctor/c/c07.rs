//! C07: the regression check of the guard.

use crate::agents::doctor::common::cases::{Cases, cases_not_run_in};
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{bootstrap_missing, env_remediation, harness_install};
use crate::agents::doctor::common::seed::{absent_template_files, seed_fetch_hint, seed_placer};
use crate::agents::doctor::common::spawn::run;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::{
    ABSENT, INSTALL_PROBLEM, NO_BOOTSTRAP, PROCESS_TIMED_OUT, pin_launchable_text,
};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{MISSING, Origin, PASS, Row, not_set_up};
use crate::agents::doctor::words::list;
use crate::agents::guard_cases::CASES_REL;
use crate::config::{self};
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::launch::not_started_row;

/// The decision table of C07 (the decision table of the guard).
const C07_CASES: Cases = Cases {
    file: "crates/agents-harness/tests/hook_guard.rs",
};

fn no_cases_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c07.cascade_no_cases",
        "テーブルテストが無く、「設定」が fail なので確認していない"
    )
}

fn not_run_reason(lang: Lang, _: &str) -> String {
    cases_not_run_in(lang, &C07_CASES)
}

/// The reason in parentheses after "no case ran" in a given language: the disclaimer in full-width parentheses, empty if there is
/// none.
fn none_ran_reason_in(lang: Lang, note: &str) -> String {
    if note.is_empty() {
        String::new()
    } else {
        msg_in!(lang, "doctor.c07.reason", "（{note}）", note = note)
    }
}

fn none_ran_cond_reason(lang: Lang, note: &str) -> String {
    msg_in!(
        lang,
        "doctor.c07.cond.none_ran",
        "リポジトリ固有のケースが 1 件も実行されていない{reason}",
        reason = none_ran_reason_in(lang, note)
    )
}

const NO_CASES: Exc = Exc {
    name: "no_cases",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: no_cases_reason,
};

static HARNESS_CASES_EXIST: Decl = Decl {
    id: "harness.cases.exists",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c07.cond.harness_cases",
            "テーブルテストのファイル（{file}）がある",
            file = C07_CASES.file
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static HARNESS_INSTALLED: Decl = Decl {
    reach: Reach::Only(Form::Harness),
    ..fixed_pass("harness.installed.fixed", "installed", &[NO_CASES])
};

static HARNESS_RUN: Decl = Decl {
    id: "harness.cases.run",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.c07.cond.harness_run", "テーブルテストが成功する"),
    exceptions: &[
        NO_CASES,
        Exc {
            name: "not_run",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: not_run_reason,
        },
    ],
    reach: Reach::Only(Form::Harness),
};

static PACKAGE_CASES_EXIST: Decl = Decl {
    id: "cases.exists",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c07.cond.package_cases",
            "リポジトリ固有のテーブルテスト {path} がある",
            path = CASES_REL
        )
    },
    exceptions: &[ABSENT],
    reach: Reach::Only(Form::Package),
};

static PACKAGE_LAUNCHABLE: Decl = Decl {
    id: "install.launchable",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: pin_launchable_text,
    exceptions: &[ABSENT],
    reach: Reach::Only(Form::Package),
};

static PACKAGE_GUARD_CASES: Decl = Decl {
    id: "guard_cases.passes",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c07.cond.guard_cases",
            "配布した bootstrap の guard-cases が終了コード 0 で終わり、出力の 1 行目が `N config + M owner cases, K failures` の形式である"
        )
    },
    exceptions: &[ABSENT, INSTALL_PROBLEM, NO_BOOTSTRAP, PROCESS_TIMED_OUT],
    reach: Reach::Only(Form::Package),
};

/// All 3 cells are `missing` while no specific case runs (the seed alone is not the user's work).
static PACKAGE_CASES_RAN: Decl = Decl {
    id: "cases.ran",
    cell: CellOf::All3,
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c07.cond.cases_ran",
            "リポジトリ固有のケースが 1 件以上実行される（設定のケースと owner のケースの合計）"
        )
    },
    exceptions: &[Exc {
        name: "none_ran",
        outcome: Outcome::Missing,
        arg: Arg::Refusal,
        reason: none_ran_cond_reason,
    }],
    reach: Reach::Only(Form::Package),
};

/// The declarations of C07, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &HARNESS_CASES_EXIST,
    &HARNESS_INSTALLED,
    &HARNESS_RUN,
    &PACKAGE_CASES_EXIST,
    &PACKAGE_LAUNCHABLE,
    &PACKAGE_GUARD_CASES,
    &PACKAGE_CASES_RAN,
];

/// The conditions of a clone in the package form whose decision table exists and whose pinned version can be launched.
fn launched_conds() -> Conds {
    let mut conds = Conds::new(DECLS);
    conds.check(&PACKAGE_CASES_EXIST, "", true);
    conds.check(&PACKAGE_LAUNCHABLE, "", true);
    conds
}

/// The row when the decision table (.toml) is missing: the item is not set up (all 3 cells are missing), because there
/// is no seed.
fn missing_cases_row(mut evidence: J, origin: Origin) -> Row {
    let absent = absent_template_files(&[CASES_REL]);
    evidence.set("absentSeed", absent.clone());
    let mut conds = Conds::new(DECLS);
    for decl in [&PACKAGE_CASES_EXIST, &PACKAGE_LAUNCHABLE, &PACKAGE_GUARD_CASES] {
        conds.put_exc(decl, "", "absent", CASES_REL);
    }
    not_set_up(
        "C07",
        evidence,
        msg!(
            "doctor.c07.absent_seed",
            "guard のリポジトリ固有のテーブルテスト（{path}）は{placer}（この clone には無い）。このリポジトリで止める規則をテストするには、このファイルを置く{hint}",
            path = CASES_REL,
            placer = seed_placer(""),
            hint = seed_fetch_hint(&absent)
        ),
        origin,
    )
    .judged(conds)
}

/// The row when the install of the harness has problems (the cells are pass, fail, not checked: the behavior is not
/// checked because the pinned version cannot be launched).
fn install_problem_row(problems: &[String], evidence: J, origin: Origin) -> Row {
    let mut draft = Draft::of(Conds::new(DECLS), evidence);
    draft.evidence.set("env", problems.to_vec());
    draft.conds.check(&PACKAGE_CASES_EXIST, "", true);
    draft.conds.put(&PACKAGE_LAUNCHABLE, "", Outcome::Fail, list(problems));
    draft.put_not_checked(&PACKAGE_GUARD_CASES, "", "install_problem", "");
    draft.row("C07", origin).remediation(env_remediation(problems))
}

/// The row when guard-cases did not end in time: not a failing guard-cases, since the cases did not finish and nothing is
/// known about them. The "invocation" cell is not checked, and there is no remediation.
fn timed_out_row(evidence: J, bootstrap: &str, origin: Origin) -> Row {
    let mut draft = Draft::of(launched_conds(), evidence);
    let shown = format!("{bootstrap} guard-cases");
    draft.put_timed_out(&PACKAGE_GUARD_CASES, "", &shown);
    draft.row("C07", origin)
}

/// The lines of the standard output of guard-cases, trimmed at both ends. The first line is the headline.
fn output_lines(stdout: &str) -> Vec<String> {
    stdout.trim().lines().map(str::to_string).collect()
}

/// The numbers of the config and owner cases that ran, read from the headline (`None` when the headline is not in the
/// form `N config + M owner cases, K failures`).
fn ran_counts(headline: &str) -> Option<(u64, u64)> {
    let headline_re = regex::Regex::new(r"^(\d+) config \+ (\d+) owner cases, (\d+) failures").expect("regex");
    let matched = headline_re.captures(headline)?;
    Some((matched[1].parse().unwrap_or(0), matched[2].parse().unwrap_or(0)))
}

/// The head of the failing sentence: the headline, or `exit N` when the headline is empty.
fn failing_head(headline: &str, code: i32) -> String {
    if headline.is_empty() {
        format!("exit {code}")
    } else {
        headline.to_string()
    }
}

/// The detail of the failing sentence: `: ` and the first 5 lines after the headline (empty if there are none).
fn failing_detail(lines: &[String]) -> String {
    let shown: Vec<String> = lines
        .iter()
        .skip(1)
        .take(5)
        .map(|line| line.trim().to_string())
        .collect();
    if shown.is_empty() {
        String::new()
    } else {
        format!(": {}", list(&shown))
    }
}

/// The row when guard-cases did not end with exit 0 and a readable headline (the cells are pass, pass, fail). The
/// first 10 lines after the headline go in the evidence.
fn failing_row(mut evidence: J, code: i32, lines: &[String], origin: Origin) -> Row {
    evidence.set("failures", lines.iter().skip(1).take(10).cloned().collect::<Vec<_>>());
    let headline = lines.first().map_or("", String::as_str);
    let mut conds = launched_conds();
    conds.put(&PACKAGE_GUARD_CASES, "", Outcome::Fail, failing_head(headline, code));
    Row::new("C07", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.c07.failing",
            "guard のリポジトリ固有のテーブルテストが失敗している（{head}）{detail}。{bootstrap} guard-cases を実行して、失敗したケースを直す",
            head = failing_head(headline, code),
            detail = failing_detail(lines),
            bootstrap = crate::githooks::ENTRY
        ))
}

/// The reason in parentheses after "no case ran": the disclaimer in full-width parentheses, empty if there is none.
fn none_ran_reason(note: &str) -> String {
    none_ran_reason_in(i18n::language::current(), note)
}

/// The row when guard-cases passed but no specific case ran: the item is not set up (all 3 cells are missing), the same
/// as the other items whose rules the user has not written (the seed alone is not the user's work; →
/// docs/decisions/doctor.md#c07-は固有ケースが-0-件のあいだ-3-欄とも-missing-にする).
/// The remediation says where to write the cases.
fn none_ran_row(evidence: J, note: &str, origin: Origin) -> Row {
    let mut conds = launched_conds();
    conds.check(&PACKAGE_GUARD_CASES, "", true);
    conds.put_exc(&PACKAGE_CASES_RAN, "", "none_ran", note);
    not_set_up(
        "C07",
        evidence,
        msg!(
            "doctor.c07.none_ran",
            "リポジトリ固有のケースが 1 件も実行されていない{reason}。{config} の [guard] name を書き、{cases} の config の表にケースを書く",
            reason = none_ran_reason(note),
            config = config::load::CONFIG_REL,
            cases = CASES_REL
        ),
        origin,
    )
    .judged(conds)
}

/// C07 (a clone in the package form): whether the decision table of the guard specific to a derived repository passes.
/// If .toml exists, launches the delivered bootstrap's guard-cases (the binary in the pinned version's location; →
/// docs/decisions/doctor.md#派生の-clone-の確認は固定したバージョンの-bootstrap-を通して行う) and reads the count on the first
/// line. A clone without .toml is not set up (`missing`) because there is no seed. The stages are called in this order: `missing_cases_row` (no .toml) →
/// `install_problem_row` (problems of the install) → `not_started_row` (no bootstrap) → launch guard-cases and read
/// the lines (`output_lines`) and the counts (`ran_counts`) → `failing_row` (not exit 0 or an unreadable headline) →
/// `headline_note` and `none_ran_row` (no case ran) → the pass row.
fn check_c07_package() -> Vec<Row> {
    let origin = || here!("check_c07_package");
    let root = root();
    let mut evidence = J::obj();
    evidence.set("treeForm", "package").set("repoCases", CASES_REL);
    if !root.join(CASES_REL).is_file() {
        return vec![missing_cases_row(evidence, origin())];
    }
    let problems = &harness_install().problems;
    if !problems.is_empty() {
        return vec![install_problem_row(problems, evidence, origin())];
    }
    if let Some(why) = bootstrap_missing() {
        let mut conds = launched_conds();
        conds.put_exc(&PACKAGE_GUARD_CASES, "", "no_bootstrap", &why);
        return vec![not_started_row("C07", [PASS, PASS, MISSING], &why, evidence, origin()).judged(conds)];
    }
    // Launches bootstrap directly (guard-cases in the pinned version's location).
    let bootstrap = root.join(crate::githooks::ENTRY).to_string_lossy().into_owned();
    let out = run(&[bootstrap.as_str(), "guard-cases"], root);
    if out.timed_out {
        return vec![timed_out_row(evidence, &bootstrap, origin())];
    }
    let lines = output_lines(&out.stdout);
    let headline = lines.first().cloned().unwrap_or_default();
    evidence
        .set("exit", i64::from(out.code))
        .set("headline", headline.as_str())
        .set("stderr", out.stderr.trim().chars().take(300).collect::<String>());
    let Some((config_ran, owner_ran)) = ran_counts(&headline).filter(|_| out.code == 0) else {
        return vec![failing_row(evidence, out.code, &lines, origin())];
    };
    evidence
        .set("configCasesRan", config_ran as i64)
        .set("ownerCasesRan", owner_ran as i64);
    let note = headline_note(&headline);
    if config_ran + owner_ran == 0 {
        return vec![none_ran_row(evidence, &note, origin())];
    }
    let mut conds = launched_conds();
    conds.check(&PACKAGE_GUARD_CASES, "", true);
    conds.put(&PACKAGE_CASES_RAN, "", Outcome::Pass, "");
    vec![
        Row::new("C07", origin())
            .judged(conds)
            .evidence(evidence)
            .remediation(note),
    ]
}

/// The disclaimer after the count and the naming of the decision table on the first line of guard-cases (empty if
/// none). The naming becomes "(...)" or " (...)" depending on the display language of the child guard-cases, and the
/// disclaimer starts with "・" or "; ". The count part does not depend on the language (→
/// docs/decisions/i18n.md#出力の文面は-msg-に移し機械が読む値は言語で変えない).
fn headline_note(headline: &str) -> String {
    [format!("（{CASES_REL}）"), format!(" ({CASES_REL})")]
        .iter()
        .find_map(|marker| headline.split_once(marker.as_str()))
        .map_or_default(|(_, rest)| rest.trim_start_matches('・').trim_start_matches("; ").to_string())
}

/// C07: whether the decision table of the guard passes and runs up to the specific cases. In a derived repository,
/// launches the bootstrap's guard-cases. The harness repository does not launch the decision table. The behavior column
/// of this clone is only the result of the decision table, so the doctor does not check it (not checked: running it is
/// the work of another stage). The reason (notCheckedHere) shows the `check --harness` stage that runs the decision
/// table. The settings column looks at whether the decision table file exists; if it does not, the other two cells are
/// not checked either (a cascade).
pub fn check_c07() -> Vec<Row> {
    if !is_harness() {
        return check_c07_package();
    }
    let origin = || here!("check_c07");
    let mut evidence = J::obj();
    evidence.set("cases", C07_CASES.file).set("stage", "rust-test");
    if !root().join(C07_CASES.file).is_file() {
        let mut draft = Draft::of(Conds::new(DECLS), evidence);
        draft.conds.put(&HARNESS_CASES_EXIST, "", Outcome::Fail, C07_CASES.file);
        draft.put_not_checked(&HARNESS_INSTALLED, "", "no_cases", "");
        draft.put_not_checked(&HARNESS_RUN, "", "no_cases", "");
        return vec![draft.row("C07", origin()).remediation(msg!(
            "doctor.c07.no_cases",
            "テーブルテストのファイル（{file}）が無い。git で元に戻す",
            file = C07_CASES.file
        ))];
    }
    let mut draft = Draft::of(Conds::new(DECLS), evidence);
    draft.conds.check(&HARNESS_CASES_EXIST, "", true);
    draft.conds.check(&HARNESS_INSTALLED, "", true);
    draft.put_not_checked(&HARNESS_RUN, "", "not_run", "");
    vec![draft.row("C07", origin())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::NOT_CHECKED;
    use crate::agents::doctor::row::{FAIL, UNCHECKED};
    use crate::test_support::strings;

    // The first line of the child guard-cases changes how the naming and disclaimer are written depending on the
    // display language. A pair of examples: extracting only the disclaimer in either Japanese or
    // English, and returning empty for a line with no disclaimer and a line with no naming.
    #[test]
    fn headline_note_reads_both_languages() {
        let cases = [
            (
                "0 config + 0 owner cases, 0 failures（.config/agent-harness-cases.toml）・設定に依存する行は実行していない（TOML の guard.name が空）",
                "設定に依存する行は実行していない（TOML の guard.name が空）",
            ),
            (
                "0 config + 0 owner cases, 0 failures (.config/agent-harness-cases.toml); rows that depend on the settings were not run (guard.name in the TOML is empty)",
                "rows that depend on the settings were not run (guard.name in the TOML is empty)",
            ),
            (
                "0 config + 0 owner cases, 0 failures（.config/agent-harness-cases.toml）",
                "",
            ),
            (
                "0 config + 0 owner cases, 0 failures (.config/agent-harness-cases.toml)",
                "",
            ),
            ("2 config + 0 owner cases, 0 failures", ""),
        ];
        for (headline, want) in cases {
            assert_eq!(headline_note(headline), want, "{headline}");
        }
    }

    // The numbers are read only from a headline in the form `N config + M owner cases, K failures`. A pair of
    // examples: the numbers of a headline in the form, and `None` for an empty line, a line of another form and a line
    // with a non-numeric count.
    #[test]
    fn ran_counts_reads_only_the_headline_form() {
        assert_eq!(ran_counts("2 config + 3 owner cases, 0 failures"), Some((2, 3)));
        assert_eq!(ran_counts("0 config + 0 owner cases, 1 failures (x)"), Some((0, 0)));
        assert_eq!(ran_counts(""), None);
        assert_eq!(ran_counts("error: no such file"), None);
        assert_eq!(ran_counts("x config + 3 owner cases, 0 failures"), None);
    }

    // The head of the failing sentence is the headline, and `exit N` only when the headline is empty.
    #[test]
    fn failing_head_falls_back_to_the_exit_code_only_without_a_headline() {
        assert_eq!(
            failing_head("1 config + 0 owner cases, 1 failures", 1),
            "1 config + 0 owner cases, 1 failures"
        );
        assert_eq!(failing_head("", 127), "exit 127");
    }

    // The detail is the 5 lines after the headline, trimmed, and empty when there is only the headline (or no line).
    #[test]
    fn failing_detail_shows_at_most_5_lines_after_the_headline() {
        let lines = strings(&["head", "  a", "b  ", "c", "d", "e", "f"]);
        let want = format!(": {}", list(&strings(&["a", "b", "c", "d", "e"])));
        assert_eq!(failing_detail(&lines), want);
        assert_eq!(failing_detail(&strings(&["head"])), "");
        assert_eq!(failing_detail(&[]), "");
    }

    // The standard output is trimmed at both ends before it is split into lines.
    #[test]
    fn output_lines_trims_both_ends_of_the_output() {
        assert_eq!(output_lines("\n head\nx\n\n"), strings(&["head", "x"]));
        assert!(output_lines("  \n").is_empty());
    }

    // The reason in parentheses is empty without a disclaimer.
    #[test]
    fn none_ran_reason_is_empty_without_a_note() {
        assert_eq!(none_ran_reason(""), "");
        assert!(none_ran_reason("guard.name が空").contains("guard.name が空"));
    }

    // A pinned version that cannot be launched fails "installed" and leaves "invocation" unchecked, with the reason; a
    // run with no specific case leaves all 3 cells missing (the user has not written the cases), with what to write.
    #[test]
    fn the_unlaunchable_install_and_the_run_with_no_case_have_their_cells() {
        let problem = install_problem_row(&strings(&["x"]), J::obj(), here!("test"));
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
        let none = none_ran_row(J::obj(), "", here!("test"));
        assert_eq!(
            (none.configured, none.installed, none.invocation),
            (MISSING, MISSING, MISSING)
        );
        assert!(!none.remediation.is_empty());
    }

    // A guard-cases that did not end in time is not a failing guard-cases: the cell is not checked and there is no
    // remediation. The pair is a guard-cases that ended with 127, which fails.
    #[test]
    fn a_guard_cases_that_timed_out_is_not_a_failing_one() {
        let slow = timed_out_row(J::obj(), "bootstrap", here!("test"));
        assert_eq!(
            (slow.configured, slow.installed, slow.invocation),
            (PASS, PASS, UNCHECKED)
        );
        assert!(slow.remediation.is_empty());
        assert_eq!(slow.evidence.get("timedOut"), Some(&J::Bool(true)));
        let failed = failing_row(J::obj(), 127, &[], here!("test"));
        assert_eq!(failed.invocation, FAIL);
        assert!(failed.evidence.get("timedOut").is_none());
    }
}
