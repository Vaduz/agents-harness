//! Decision tables for `install` and `git-hooks`. Each table holds failing and passing
//! examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The tables are in the files under tests/agents_install/, one file for each subcommand. Cargo builds the test executable
//! `agents_install` from this file alone, so the files below are modules of it, not executables of their own.

mod common;

// The files are under tests/agents_install/ (a `mod` in this file would look for them in tests/).
#[path = "agents_install"]
mod cases {
    mod git_hooks;
    mod install;
}
