//! Decision table for the periodic review of leftover identifiers and countable claims (`harness claims`)
//! (→ docs/decisions/docs-checks.md#doc-の出力は文面終了コード--json-の形を判定表で固定する).
//!
//! Launches the tool in a temporary git clone and checks that only the identifier side blocks a commit and how the
//! settings tables take effect. The functions (the 6 conditions for narrowing down, and countable claims) are covered
//! by the crate's unit tests (the tests in src/doc/doc_claims/extract.rs). Each case that fails is paired with one that
//! does not (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The cases are in the files under tests/doc_claims/: `claims` alone, and `claims` and `docs` run on the same clone. Cargo
//! builds the test executable `doc_claims` from this file alone.

mod common;
mod doc_tree;

#[path = "doc_claims"]
mod cases {
    mod check_docs_doc_claims;
    mod doc_claims;
}

use doc_tree::field;
use serde_json::Value;

const SOURCE: &str = "KNOWN_NAME = 1\n";

fn froms(report: &Value) -> Vec<String> {
    let mut out: Vec<String> = report["missing"].as_array().map_or_else(Vec::new, |rows| {
        rows.iter().map(|row| field(row, "from").to_string()).collect()
    });
    out.sort();
    out.dedup();
    out
}
