//! The decision tables of an item: which file holds them, and the reason doctor does not run them.

use super::is_harness;
use crate::i18n::{self, Lang};
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

/// In a clone in the package form, the decision tables (tests/) are not included in the package and are not delivered.
pub fn cases_not_delivered() -> String {
    msg!(
        "doctor.cases_not_delivered",
        "ハーネスを入れたリポジトリには、テーブルテストは導入されない（ハーネスのリポジトリのチェックが実行する）"
    )
}

/// The decision tables of an item (the Rust decision table file in the harness repository). doctor does not launch the decision
/// tables: the test stage of `check --harness` runs them.
/// The decision tables are run by the rust lane of `check --harness`, and if doctor launched the same decision tables,
/// they would contend for the cargo lock and become slow. The result of the decision table is excluded from the
/// invocation cell, and the reason it is not run is put in evidence.
pub struct Cases {
    pub file: &'static str,
}

/// The reason the decision tables are not launched in the harness repository (it names the decision table file and the
/// stage that runs it).
pub fn cases_not_run(cases: &Cases) -> String {
    cases_not_run_in(i18n::language::current(), cases)
}

/// `cases_not_run()` in a given language (a declaration of conditions renders its reasons in the language it is given).
pub fn cases_not_run_in(lang: Lang, cases: &Cases) -> String {
    msg_in!(
        lang,
        "doctor.cases_not_run",
        "テーブルテスト（{file}）は check --harness の rust-test のステップが実行する（doctor は実行しない。カバレッジのツールがある clone では rust-coverage のステップが実行する）",
        file = cases.file
    )
}

/// Adds to evidence that the decision tables were not run, and the reason. In a clone in the package form the decision
/// tables are not delivered, so only that reason is shown (it does not name the location in the harness repository).
pub fn cases_evidence(evidence: &mut J, cases: &Cases) {
    let reason = if is_harness() {
        cases_not_run(cases)
    } else {
        cases_not_delivered()
    };
    evidence.set("casesExit", J::Null).set("casesNotRun", reason);
}
