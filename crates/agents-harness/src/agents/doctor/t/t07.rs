//! T07: the periodic review of documents.

use crate::agents::doctor::common::cases::{Cases, cases_evidence};
use crate::agents::doctor::common::is_harness;
use crate::agents::doctor::common::settings::{docs_disabled_reason, docs_settings, value_json};
use crate::agents::doctor::common::spawn::own_command;
use crate::agents::doctor::conditions::conds::Conds;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, fixed_pass};
use crate::agents::doctor::row::{Row, disabled, skipped};
use crate::config::typed;
use crate::here;
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

/// The decision table of T07 (the periodic review of leftover identifiers and countable claims).
const T07_CASES: Cases = Cases {
    file: "crates/agents-harness/tests/doc_claims.rs",
};

static REVIEW_RUNS: Decl = Decl {
    id: "claims.counted_docs",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t07.cond.counted_docs",
            "定期精査（`harness claims`）の対象の .md が 1 件以上ある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

// The review is built into the executable, so the settings and the installed cell have nothing to check.
static CONFIGURED_FIXED: Decl = fixed_pass("configured.fixed", "configured", &[]);
static INSTALLED_FIXED: Decl = fixed_pass("installed.fixed", "installed", &[]);

/// The declarations of T07, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED_FIXED, &INSTALLED_FIXED, &REVIEW_RUNS];

/// T07: whether the periodic review that finds leftover identifiers runs. The tool is `doc_claims::report()` of the `doc`
/// module (the same value as `claims --json`). It does not fail on the count; it only looks at
/// whether the tool runs.
pub fn check_doc_claims() -> Vec<Row> {
    let origin = || here!("check_doc_claims");
    let docs = docs_settings();
    if !typed::truthy(&docs, "ENABLED") {
        return vec![disabled("T07", &docs_disabled_reason(), None, origin())];
    }
    let units = match typed::get(&docs, "COUNT_UNITS") {
        Some(value @ (crate::config::value::Value::List(_) | crate::config::value::Value::Set(_))) => value_json(value),
        _ => J::Array(Vec::new()),
    };
    let mut evidence = J::obj();
    evidence
        .set("tool", own_command("claims"))
        .set("gate", false)
        .set("countUnits", units);
    let report = crate::doc::doc_claims::report();
    let count = |key: &str| match report.get(key) {
        Some(J::Int(number)) => *number,
        _ => 0,
    };
    let length = |key: &str| match report.get(key) {
        Some(J::Array(items)) => items.len(),
        _ => 0,
    };
    let documents = count("docs");
    // `claims --json` without a named file always ends with 0 (it is not run in a form that stops a commit).
    evidence
        .set("exit", 0i64)
        .set("docs", documents)
        .set("missing", length("missing"))
        .set("claims", length("claims"));
    if !is_harness() && documents == 0 {
        return vec![skipped(
            "T07",
            &msg!(
                "doctor.t07.no_targets",
                "定期精査の対象の .md が 1 つも無い（配布したファイルは対象にしない）"
            ),
            Some(evidence),
            origin(),
        )];
    }
    cases_evidence(&mut evidence, &T07_CASES);
    let ok = documents >= 1;
    let remediation = if ok {
        String::new()
    } else {
        msg!(
            "doctor.t07.not_working",
            "harness claims が対象の .md を 1 件も読んでいない。harness claims を実行して原因を確認する"
        )
    };
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED_FIXED, "", true);
    conds.check(&INSTALLED_FIXED, "", true);
    conds.check(&REVIEW_RUNS, "", ok);
    vec![
        Row::new("T07", origin())
            .judged(conds)
            .evidence(evidence)
            .remediation(remediation),
    ]
}
