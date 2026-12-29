//! Decision table for the inter-document link ledger (`harness link-inventory`) and the tool that sweeps the ledger
//! (`harness link-sweep`) (→ docs/decisions/docs-checks.md#doc-の出力は文面終了コード--json-の形を判定表で固定する).
//!
//! Neither tool looks at git, so the temporary clone is built just by placing files. For the sweep tool, each form has
//! a case that fails paired with one that does not (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The cases are in the files under tests/doc_links/, one file for each tool: `link_inventory` (the ledger) and `link_sweep` (the tool
//! that sweeps it). Cargo builds the test executable `doc_links` from this file alone, so the files below are modules of
//! it, not executables of their own.

mod common;
mod doc_tree;

// The files are under tests/doc_links/ (a `mod` in this file would look for them in tests/).
#[path = "doc_links"]
mod cases {
    mod link_inventory;
    mod link_sweep;
}
