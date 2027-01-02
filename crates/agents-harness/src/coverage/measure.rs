//! Runs the measuring tool of a language, and finds out and installs what it needs (→
//! src/agents_harness/docs/code-checks.md#カバレッジのツールと実行).
//!
//! The measuring tool runs the tests of the language and writes an lcov report. A language is added by a row in
//! `COVERAGES` in `crates/agents-harness/src/languages/coverage.rs` and a branch in `command` here.

use std::path::Path;
use std::process::{Command, Stdio};

use super::stale;
use crate::languages::toolchain::{output_of, toolchain};
use crate::languages::{self, coverage::Coverage};
use crate::{msg, pin, process};

/// What a language needs and the machine does not have.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Missing {
    Tool,
    Component,
}

/// Whether the LLVM tools that the Rust measuring tool calls are installed in the toolchain `cargo` uses (or named by
/// `LLVM_COV` and `LLVM_PROFDATA`).
fn llvm_tools_present(root: &Path) -> bool {
    if std::env::var_os("LLVM_COV").is_some() && std::env::var_os("LLVM_PROFDATA").is_some() {
        return true;
    }
    let mut sysroot = toolchain("rustc");
    sysroot.args(["--print", "sysroot"]);
    let mut version = toolchain("rustc");
    version.arg("-vV");
    let (Some(sysroot), Some(version)) = (output_of(root, sysroot), output_of(root, version)) else {
        return false;
    };
    let Some(host) = version.lines().find_map(|line| line.strip_prefix("host: ")) else {
        return false;
    };
    Path::new(sysroot.trim())
        .join("lib/rustlib")
        .join(host.trim())
        .join("bin/llvm-profdata")
        .is_file()
}

/// What is missing for measuring `spec` here. Empty when it can be measured.
pub fn missing(root: &Path, spec: &Coverage) -> Vec<Missing> {
    let mut missing = Vec::new();
    if languages::tools::resolve(root, spec.tool).0.is_empty() {
        missing.push(Missing::Tool);
    }
    if !spec.component.is_empty() && !llvm_tools_present(root) {
        missing.push(Missing::Component);
    }
    missing
}

/// The command that installs what is missing, as one line for people.
pub fn install_hint(spec: &Coverage, missing: &[Missing]) -> String {
    let mut hints = Vec::new();
    if missing.contains(&Missing::Tool) {
        hints.push(languages::tools::install_hint(&[spec.mise_tool.to_string()]));
    }
    if missing.contains(&Missing::Component) {
        hints.push(format!("rustup component add {}", spec.component));
    }
    hints.join(" && ")
}

/// What is missing, in words (the tool's name, and the component's name).
pub fn missing_names(spec: &Coverage, missing: &[Missing]) -> String {
    let mut names = Vec::new();
    if missing.contains(&Missing::Tool) {
        names.push(spec.tool);
    }
    if missing.contains(&Missing::Component) {
        names.push(spec.component);
    }
    names.join(&msg!("coverage.list_separator", "・"))
}

/// The command that runs the tests of `spec` and writes the lcov report to `output`, started from `root`. None for a
/// language that has no measuring command here. The environment variables of git are dropped: the tests start git
/// themselves, and a variable that points at the index of the commit being made would confuse them. The build for
/// measuring has no debug information unless the caller set it (a smaller build directory; measured 5.9 GB → 4.6 GB).
pub fn command(root: &Path, spec: &Coverage, output: &Path) -> Option<Command> {
    let mut command = match spec.name {
        "rust" => {
            let mut command = toolchain("cargo");
            command
                .args(["llvm-cov", "--workspace", "--no-fail-fast", "--lcov", "--output-path"])
                .arg(output);
            if std::env::var_os("CARGO_PROFILE_DEV_DEBUG").is_none() {
                command.env("CARGO_PROFILE_DEV_DEBUG", "0");
            }
            command
        }
        _ => return None,
    };
    crate::process::git::remove_git_variables(&mut command);
    command.current_dir(root).stdin(Stdio::null());
    Some(command)
}

/// Removes the executables of older builds that the measuring tool of `spec` would read into the report, and returns how many
/// it removed (→ `super::stale`). Started from `root`, before the measurement. What it cannot find out (no `cargo metadata`)
/// it leaves alone, and a file it cannot remove stays: the verdict is then what it was, so nothing is told.
pub fn remove_stale_builds(root: &Path, spec: &Coverage) -> usize {
    if spec.name != "rust" {
        return 0;
    }
    let mut metadata = toolchain("cargo");
    metadata.args(["metadata", "--no-deps", "--format-version", "1"]);
    let Some(metadata) = output_of(root, metadata) else {
        return 0;
    };
    let Some((dirs, names)) = stale::places(&metadata, &stale::Settings::from_env(), root) else {
        return 0;
    };
    dirs.iter().map(|dir| stale::remove(&stale::find(dir, &names))).sum()
}

/// The command that removes the raw measurement files that a run of `spec` leaves behind, started from `root`. None for a
/// language that leaves none here. The Rust tool writes one `.profraw` file per process that ran a test (about 10,000 files,
/// 9 GB, for one run of this repository) and keeps them after the report is written, until the next run starts; the tool
/// itself finds the directory (`CARGO_LLVM_COV_TARGET_DIR` and the other settings that the measuring run obeyed), and
/// removes only the `.profraw` files there: the merged data and the build stay, so the next run is not slower.
fn clean_command(root: &Path, spec: &Coverage) -> Option<Command> {
    let mut command = match spec.name {
        "rust" => {
            let mut command = toolchain("cargo");
            command.args(["llvm-cov", "clean", "--profraw-only"]);
            command
        }
        _ => return None,
    };
    command.current_dir(root).stdin(Stdio::null());
    Some(command)
}

/// Removes the raw measurement files of the run that has just ended, however it ended. Removing is for the disk only: a
/// failure (or a time out) leaves the files, which the next run removes when it starts, so it is not told and does not change
/// the verdict.
pub fn remove_raw_data(root: &Path, spec: &Coverage) {
    if let Some(mut command) = clean_command(root, spec) {
        let _ = process::timed::run_prepared_group(&mut command, std::time::Duration::from_secs(CLEAN_TIMEOUT));
    }
}

/// The upper limit of removing the raw files (seconds). 10,000 files take 1.7 s (measured 2026-11-13, this machine).
const CLEAN_TIMEOUT: u64 = 120;

/// The line for a component that could not be added, with the reason and the command to run by hand.
fn component_failed(spec: &Coverage, why: &str) -> String {
    msg!(
        "coverage.component_failed",
        "component {component} を追加できない（{why}）。手動でインストールする: {install}",
        component = spec.component,
        why = why,
        install = install_hint(spec, &[Missing::Component])
    )
}

/// Installs what is missing for `spec`, and returns one line for each thing tried (`Err` for one that failed). The tool goes through mise by its
/// declared name (no version, like the linters); the component goes through rustup of the toolchain the clone uses,
/// which adds a component to that toolchain.
pub fn install(root: &Path, spec: &Coverage, timeout: u64) -> Vec<Result<String, String>> {
    let mut lines = Vec::new();
    let missing = missing(root, spec);
    let tool_declared_absent =
        missing.contains(&Missing::Tool) && languages::tools::mise_binary(root, spec.tool).is_empty();
    if tool_declared_absent && pin::exe::which("mise").is_some() {
        let (ok, message) = languages::tools::install(root, &[spec.mise_tool.to_string()], timeout);
        if ok {
            lines.push(Ok(msg!(
                "coverage.installed",
                "カバレッジのツールをインストールした: {tools}",
                tools = spec.mise_tool
            )));
        } else if !message.is_empty() {
            lines.push(Err(message));
        }
    }
    if missing.contains(&Missing::Component) {
        let mut add = toolchain("rustup");
        add.args(["component", "add", spec.component])
            .current_dir(root)
            .stdin(Stdio::null());
        match process::timed::run_prepared(&mut add, std::time::Duration::from_secs(timeout)) {
            Ok(raw) if raw.code == Some(0) => lines.push(Ok(msg!(
                "coverage.component_installed",
                "toolchain に component を追加した: {component}（rustup component add）",
                component = spec.component
            ))),
            Ok(raw) => lines.push(Err(component_failed(
                spec,
                String::from_utf8_lossy(&raw.stderr).lines().last().unwrap_or("").trim(),
            ))),
            Err(_) => lines.push(Err(component_failed(
                spec,
                &msg!(
                    "coverage.rustup_failed",
                    "rustup を起動できないか、制限時間内に終わらない"
                ),
            ))),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_of_the_table_has_a_command_that_writes_to_the_given_path() {
        for spec in languages::coverage::COVERAGES {
            let command = command(Path::new("."), spec, Path::new("/out/lcov.info"))
                .unwrap_or_else(|| panic!("{} has no command to measure", spec.name));
            let args: Vec<String> = command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            assert!(args.iter().any(|arg| arg == "/out/lcov.info"), "{args:?}");
            assert!(args.iter().any(|arg| arg.contains("lcov")), "{args:?}");
        }
    }

    #[test]
    fn the_hint_names_each_missing_thing_with_its_own_command() {
        let spec = languages::coverage::COVERAGES
            .iter()
            .find(|spec| spec.name == "rust")
            .unwrap();
        // The command for the tool depends on the kind of session (`languages::install` holds both forms).
        let tool = languages::tools::install_hint(&["github:taiki-e/cargo-llvm-cov".to_string()]);
        assert!(tool.contains("github:taiki-e/cargo-llvm-cov"), "{tool}");
        assert_eq!(install_hint(spec, &[Missing::Tool]), tool);
        assert_eq!(
            install_hint(spec, &[Missing::Component]),
            "rustup component add llvm-tools"
        );
        assert_eq!(
            install_hint(spec, &[Missing::Tool, Missing::Component]),
            format!("{tool} && rustup component add llvm-tools")
        );
        assert_eq!(install_hint(spec, &[]), "");
        assert_eq!(
            missing_names(spec, &[Missing::Tool, Missing::Component]),
            "cargo-llvm-cov・llvm-tools"
        );
    }

    #[test]
    fn an_unknown_language_has_no_command() {
        let unknown = Coverage {
            name: "nothing",
            markers: &[],
            extensions: &[],
            tool: "x",
            version_args: &[],
            mise_tool: "x",
            component: "",
        };
        assert!(command(Path::new("."), &unknown, Path::new("/o")).is_none());
    }

    #[test]
    fn the_failed_component_line_names_the_component_the_reason_and_the_command_to_run() {
        // Passing example: the three appear in the line. Failing example: a different reason does not.
        let spec = languages::coverage::COVERAGES
            .iter()
            .find(|spec| spec.name == "rust")
            .unwrap();
        let text = component_failed(spec, "no network");
        assert!(text.contains(spec.component), "{text}");
        assert!(text.contains("no network"), "{text}");
        assert!(text.contains(&install_hint(spec, &[Missing::Component])), "{text}");
        assert!(!text.contains("timed out"), "{text}");
    }
}
