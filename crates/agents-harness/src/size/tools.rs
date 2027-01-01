//! What the measurers of `harness size` need, and whether the tool starts, for doctor (C35) to look at without measuring.
//!
//! Rust needs `cargo clippy` for the length and the arguments of a function only (the size of a file is counted without a tool),
//! and TypeScript needs bun and the `typescript` package for every item. A language none of whose items is judged needs nothing.

use std::path::Path;
use std::time::Duration;

use super::typescript::{NAME, TARGET};
use crate::languages;
use crate::languages::size::{Limits, Size};
use crate::languages::toolchain::toolchain;
use crate::languages::tools::{self, Answer, ask_version};
use crate::{msg, node_checks, process};

/// How long starting a tool to ask its version may take (seconds).
pub const PROBE_TIMEOUT: u64 = 20;

/// What a language needs and the machine does not have.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Missing {
    Cargo,
    Clippy,
    Bun,
    Typescript,
}

/// What looking at the tools of one language found. `needed` is false when nothing is judged for it that needs a tool (then the
/// rest is empty). `answer` is `None` when the tool could not be asked because something it starts from is missing.
#[derive(Debug, PartialEq, Eq)]
pub struct Inspection {
    pub needed: bool,
    pub missing: Vec<Missing>,
    pub answer: Option<Answer>,
}

/// Whether any item judged by `limits` needs a tool of `spec`.
pub fn needed(spec: &Size, limits: &Limits) -> bool {
    match spec.name {
        "rust" => limits.function_lines.is_some() || limits.arguments.is_some(),
        _ => limits.file_lines.is_some() || limits.function_lines.is_some() || limits.arguments.is_some(),
    }
}

/// The sentence for a tool that cannot be started.
fn cannot_start(tool: &str, err: &std::io::Error) -> String {
    msg!(
        "size.tools.probe_spawn",
        "{tool} を起動できない。ツールを再インストールする: {err}",
        tool = tool,
        err = err
    )
}

/// Rust: `cargo`, then the clippy component of its toolchain. `cargo clippy --version` that exits with other than 0 is a missing
/// component, which is what the measurer says too.
fn inspect_rust(root: &Path) -> (Vec<Missing>, Option<Answer>) {
    if tools::resolve(root, "cargo").0.is_empty() {
        return (vec![Missing::Cargo], None);
    }
    let mut command = toolchain("cargo");
    command
        .args(["clippy", "--version"])
        .current_dir(root)
        .stdin(std::process::Stdio::null());
    match process::timed::run_prepared(&mut command, Duration::from_secs(PROBE_TIMEOUT)) {
        Ok(raw) if raw.code == Some(0) => (Vec::new(), Some(Answer::Works)),
        Ok(_) => (vec![Missing::Clippy], None),
        Err(process::Failure::Timeout) => (Vec::new(), Some(Answer::CutOff)),
        Err(process::Failure::Spawn(err)) => (Vec::new(), Some(Answer::Fails(cannot_start("cargo clippy", &err)))),
    }
}

/// TypeScript: bun, and the `typescript` package that bun resolves from the clone (a version it does not support is a fault of the
/// package, which the answer says, not a missing one).
fn inspect_typescript(root: &Path) -> (Vec<Missing>, Option<Answer>) {
    let mut missing = Vec::new();
    let (bun, _) = tools::resolve(root, "bun");
    if bun.is_empty() {
        missing.push(Missing::Bun);
    }
    let mut version_fault = None;
    match node_checks::typescript_problem(NAME, TARGET, root) {
        Some((_, 127)) => missing.push(Missing::Typescript),
        Some((message, _)) => version_fault = Some(message),
        None => {}
    }
    if bun.is_empty() {
        return (missing, None);
    }
    let answer = ask_version(
        Path::new(&bun),
        &["--version"],
        root,
        PROBE_TIMEOUT,
        "bun",
        cannot_start,
    );
    match (version_fault, answer) {
        (Some(message), Answer::Works) => (missing, Some(Answer::Fails(message))),
        (_, answer) => (missing, Some(answer)),
    }
}

/// Looks at the tools that `spec` needs here, for the limits that apply to it.
pub fn inspect(root: &Path, spec: &Size) -> Inspection {
    if !needed(spec, &languages::size::limits(spec.name)) {
        return Inspection {
            needed: false,
            missing: Vec::new(),
            answer: None,
        };
    }
    let (missing, answer) = match spec.name {
        "rust" => inspect_rust(root),
        _ => inspect_typescript(root),
    };
    Inspection {
        needed: true,
        missing,
        answer,
    }
}

/// The tool of `spec` that is asked its version, as the command people know it by.
pub fn tool_name(spec: &Size) -> &'static str {
    match spec.name {
        "rust" => "cargo clippy",
        _ => "bun",
    }
}

/// What is missing, in words.
pub fn missing_names(missing: &[Missing]) -> Vec<&'static str> {
    missing
        .iter()
        .map(|item| match item {
            Missing::Cargo => "cargo",
            Missing::Clippy => "clippy",
            Missing::Bun => "bun",
            Missing::Typescript => "typescript",
        })
        .collect()
}

/// The command that installs what is missing, as one line for people.
pub fn install_hint(missing: &[Missing]) -> String {
    let mut hints = Vec::new();
    let mut notes = String::new();
    let mut command = |tool: &str| {
        let (command, note) = tools::install_command(&[tool.to_string()]);
        notes += &note;
        command
    };
    for item in missing {
        hints.push(match item {
            Missing::Cargo => command("rust"),
            Missing::Clippy => "rustup component add clippy".to_string(),
            Missing::Bun => command("bun"),
            Missing::Typescript => msg!(
                "size.tools.typescript_hint",
                "package.json の devDependencies に typescript（5 系か 6 系）を追加してインストールする"
            ),
        });
    }
    hints.join(" && ") + &notes
}

#[cfg(test)]
mod tests;
