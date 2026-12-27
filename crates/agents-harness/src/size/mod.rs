//! The code size check (`harness size`): stop a file, a function or an argument list over its limit, for the languages that
//! are present.
//!
//! - `finding` — one measured fact, and the JSON that the measurers hand over.
//! - `judge` — the decision, from the findings, the limits and the exemption table.
//! - `measure` — what a measurer is given and hands back, and the branch for each language.
//! - `rust` — the Rust measurer.
//! - `typescript` — the TypeScript measurer.
//! - `run` — the subcommand.
//! - `tools` — what the measurers need, for doctor to look at without measuring.

pub mod finding;
pub mod judge;
pub mod measure;
pub mod run;
mod rust;
pub mod tools;
mod typescript;
