//! Decision table for the environment the executable passes to its children: the caller's `PYTHONPATH` does not reach a child or
//! a grandchild when `harness` is started directly, without the bootstrap (→
//! docs/decisions/sync.md#起動する-package-から呼び出し元の-pythonpath-を外す).
//!
//! The executable is started with PYTHONPATH in its environment, and the children (a fake linter and a step of a check) write
//! out the PYTHONPATH they received. Failing and passing examples are in pairs: the caller's value does not reach a child, and
//! a value that the step's own cmd sets does.
//!
//! The cases are in the files under tests/child_env/, one for each subcommand (`lint` and `check`). Cargo builds the test
//! executable `child_env` from this file alone.

mod common;

use std::fs;
use std::path::Path;

#[path = "child_env"]
mod cases {
    mod check;
    mod lint;
}

const CALLER: &str = "/nonexistent/caller-pythonpath";

fn received(root: &Path, name: &str) -> String {
    fs::read_to_string(root.join(name)).unwrap_or_else(|_| "<not run>".to_string())
}
