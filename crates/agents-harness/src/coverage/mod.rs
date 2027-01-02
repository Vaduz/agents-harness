//! The test coverage guard (`harness coverage`; → src/agents_harness/docs/code-checks.md#テストのカバレッジ): measure the
//! tests of the languages that are present, and stop a commit whose changed lines the tests do not run.
//!
//! - `lcov` — reads the report (the format all the measuring tools write or convert to).
//! - `scope` — decides which lines count (test code and generated code do not).
//! - `diff` — reads the lines a diff adds.
//! - `judge` — the decision, from the changed lines and the counted lines.
//! - `measure` — says how to run the measuring tool of a language and installs its tools.
//! - `stale` — removes the executables of an older build before the measurement, so the report does not hold their lines.
//! - `launch` — starts the measuring tool and reads its report.
//! - `language` — the flow for one language, from the changed lines to the decision.
//! - `report` — what is said about a language: notices, the verdict, the uncovered lines.
//! - `run` — the subcommand.

pub mod diff;
pub mod judge;
mod language;
mod launch;
pub mod lcov;
pub mod measure;
mod parallel;
mod report;
pub mod run;
pub mod scope;
mod stale;

/// The line that says that the changed lines of `spec` are not judged because of `missing`, for a run whose tests run
/// without the measurement.
pub fn not_measured(spec: &crate::languages::coverage::Coverage, missing: &[measure::Missing]) -> String {
    let names = measure::missing_names(spec, missing);
    let install = measure::install_hint(spec, missing);
    launch::missing_line(spec.name, &names, &install, false)
}
