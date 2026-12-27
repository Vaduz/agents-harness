//! A linter chosen by file extension (`lint`) and a syntax check of the bundled TypeScript (`ts-syntax`).
//!
//! - `targets` — what is asked to be looked at: the paths, `--max-files`, the files that exist.
//! - `launch` — starts the linters (batches, the time limit) and installs their tools.
//! - `probe` — the probe that doctor (C32) starts a linter with.
//! - `report` — what is printed (text and JSON) and the exit code.
//! - `run` — the subcommand.
//! - `ts_syntax` — the syntax check of the bundled TypeScript.

mod launch;
pub mod probe;
mod report;
pub mod run;
mod targets;
pub mod ts_syntax;
