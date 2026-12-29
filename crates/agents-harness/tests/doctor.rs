//! Decision table for doctor
//! (→ docs/decisions/doctor.md#doctor-の項目の並びと行の形は判定表で固定する).
//! Holds failing and passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The built binary cannot be rewritten, so examples that break a decision are made on the input side (the T03 pair is
//! a unit test of the crate). Clones are built in a temporary directory: the derived form (a git clone without the
//! harness marker), the harness form (a clone with crates/agents-harness/Cargo.toml named agents-harness), and a
//! derived clone whose location is in a closed mise (`DerivedTree`).
//!
//! The pairs are in the files under tests/doctor/, one file for each item or group of items, and a failing example is in the
//! same file as its passing example. The helpers that several files share are in `support`. Cargo builds the test executable
//! `doctor` from this file alone, so the files below are modules of it, not executables of their own.

mod common;

// The files are under tests/doctor/ (a `mod` in this file would look for them in tests/).
#[path = "doctor"]
mod cases {
    mod c01;
    mod c01_c06;
    mod c02;
    mod c03;
    mod c04;
    mod c04_c11;
    mod c05;
    mod c06;
    mod c07;
    mod c08;
    mod c09_c10;
    mod c11;
    mod c12;
    mod c12_c13;
    mod c13;
    mod c21;
    mod c23;
    mod c24;
    mod c25;
    mod c30;
    mod c31;
    mod c32;
    mod c33;
    mod c34;
    mod c35;
    mod cases_in_check_harness;
    mod conditions_doc;
    mod derived_tree;
    mod exit_state;
    mod gh;
    mod gh_token;
    mod gh_token_conditions;
    mod node;
    mod rows;
    mod support;
    mod t01;
    mod t02;
    mod t04;
    mod t05;
    mod t06_t07;
    mod t07;
    mod t08;
    mod t09;
    mod t10;
    mod t12;
    mod t13;
    mod t14;
    mod t15;
    mod t16;
    mod t17;
    mod t18;
    mod verbose;
}
