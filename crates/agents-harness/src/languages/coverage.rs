//! Test coverage: which languages have their coverage measured, how, and the limits the measured share is judged by (→
//! src/agents_harness/docs/code-checks.md#テストのカバレッジ).

use std::path::Path;

use crate::config::{self, defaults, typed, value::Value};

/// One row of the coverage table (→ src/agents_harness/docs/code-checks.md#テストのカバレッジ).
pub struct Coverage {
    pub name: &'static str,
    /// File names that make the language present when a tracked file has one of them (at any depth).
    pub markers: &'static [&'static str],
    /// Extensions of the source files whose changed lines are counted.
    pub extensions: &'static [&'static str],
    /// The name of the measuring tool as a command (resolved with mise first, then PATH).
    pub tool: &'static str,
    /// The arguments that make the tool print its version (doctor starts it with them to see that it starts).
    pub version_args: &'static [&'static str],
    /// The name that mise installs the tool by (the tool is declared under this name in the harness's mise settings).
    pub mise_tool: &'static str,
    /// The toolchain component the tool needs, installed with rustup. Empty when there is none.
    pub component: &'static str,
}

/// Language → how its coverage is measured. This table is the source of truth, and is not copied into documents or the
/// distributed settings (→ src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない). A report is read
/// in the lcov format; a language whose tool writes another format adds a reader for it. How a language is measured is
/// in `crates/agents-harness/src/coverage/measure.rs`.
pub const COVERAGES: &[Coverage] = &[Coverage {
    name: "rust",
    markers: super::RUST_MARKERS,
    extensions: super::RUST_EXTENSIONS,
    tool: "cargo-llvm-cov",
    version_args: &["llvm-cov", "--version"],
    mise_tool: "github:taiki-e/cargo-llvm-cov",
    component: "llvm-tools",
}];

fn settings() -> Vec<(String, Value)> {
    config::section::values("coverage", &defaults::defaults("coverage"))
}

pub fn enabled() -> bool {
    typed::truthy(&settings(), "ENABLED")
}

/// Whether the session start installs the tools of the languages that are present (`[coverage] install`).
pub fn install_enabled() -> bool {
    let values = settings();
    typed::truthy(&values, "ENABLED") && typed::truthy(&values, "INSTALL")
}

/// The numbers of `[coverage]` as written (`min_changed`, `min_lines`), before they are clamped. None when the value is not
/// an integer (doctor reports it).
pub fn written_number(name: &str) -> Option<i64> {
    match typed::get(&settings(), name) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

/// The share of changed lines below which the commit is stopped, in percent (`[coverage] min_changed`). 0 or less: not stopped.
pub fn min_changed() -> i64 {
    typed::int(&settings(), "MIN_CHANGED").clamp(0, 100)
}

/// The count of changed lines under which the share is not judged (`[coverage] min_lines`).
pub fn min_lines() -> usize {
    usize::try_from(typed::int(&settings(), "MIN_LINES").max(0)).unwrap_or(0)
}

/// The regular expressions of `[coverage] exclude` as written (one that is not a string is dropped; doctor reports it).
pub fn exclude() -> Vec<String> {
    typed::strings(&settings(), "EXCLUDE")
}

/// The languages whose coverage is measured in that repository. The trigger is a tracked file named in `markers`. If there is none (or
/// `[coverage] enabled = false`), nothing is active, so a repository without the language is told nothing.
pub fn active(root: &Path) -> Vec<&'static Coverage> {
    if !enabled() {
        return Vec::new();
    }
    let tracked = super::tracked_files(root);
    COVERAGES
        .iter()
        .filter(|spec| {
            tracked.iter().any(|rel| {
                let name = rel.rsplit('/').next().unwrap_or(rel);
                spec.markers.contains(&name)
            })
        })
        .collect()
}
