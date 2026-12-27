//! Decision table: the script of the `doctor` step of `.github/workflows/smoke-macos.yml` passes when
//! `harness doctor --json` ends with exit code 0 or 1 and returns a non-empty list, and fails otherwise.
//!
//! The script is read from the workflow file and run the way GitHub Actions runs a `run:` step without `shell:`
//! (`bash -e <file>`), with a stand-in for the unpacked executable. No network and no macOS are needed. `-e` ends a
//! script at the first failing command, so a step that reads an exit code has to catch it on the same line; with
//! `code=$?` on the next line, the normal exit code 1 of `doctor` ended the step before the check.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use common::Scratch;

const LIST: &str = r#"[{"id":"T01"}]"#;
const EMPTY: &str = "[]";
/// The message of the step's own exit-code check.
const REFUSED: &str = "0 か 1 で終わらなかった";

fn workflow() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/smoke-macos.yml");
    fs::read_to_string(path).expect("cannot read the workflow")
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The `run: |` block of the step named `name`, without its indentation.
fn script_of(text: &str, name: &str) -> String {
    let mut lines = text.lines();
    let header = format!("- name: {name}");
    lines
        .find(|line| line.trim() == header)
        .unwrap_or_else(|| panic!("no step named {name}"));
    let run = lines
        .find(|line| !line.trim().is_empty())
        .filter(|line| line.trim() == "run: |")
        .unwrap_or_else(|| panic!("`run: |` does not follow the name of the step {name}"));
    let block: Vec<&str> = lines
        .take_while(|line| line.trim().is_empty() || indent(line) > indent(run))
        .collect();
    let depth = block.first().map_or(0, |line| indent(line));
    let lines: Vec<&str> = block.iter().map(|line| line.get(depth..).unwrap_or("")).collect();
    let script = lines.join("\n") + "\n";
    assert!(!script.trim().is_empty(), "the script of the step {name} is empty");
    script
}

/// Runs the script with `bash -e`, with a `harness` that prints `json` and ends with `code`.
fn run(root: &Path, json: &str, code: i32) -> Output {
    Command::new("bash")
        .arg("-e")
        .arg(root.join("step.sh"))
        .env("RUNNER_TEMP", root)
        .env("STAND_IN_JSON", json)
        .env("STAND_IN_CODE", code.to_string())
        .stdin(Stdio::null())
        .output()
        .expect("bash")
}

#[test]
fn the_step_is_run_by_the_default_shell_of_actions() {
    let text = workflow();
    assert!(
        !text
            .lines()
            .any(|line| line.trim_start().starts_with("shell:") || line.trim_start().starts_with("defaults:")),
        "the workflow chooses its own shell, so `bash -e` in this table is no longer how the step runs"
    );
    let script = script_of(&text, "doctor");
    assert!(script.contains("doctor --json"), "not the doctor step: {script}");
    assert!(
        !script.contains("${{"),
        "an expression that Actions expands cannot be run here: {script}"
    );
}

/// The cases run one after another in one test: the stand-in is written once, before the first launch.
#[test]
fn the_doctor_step_passes_only_for_exit_codes_0_and_1_with_items() {
    let scratch = Scratch::new("smoke-macos");
    let root = scratch.path.as_path();
    fs::write(root.join("step.sh"), script_of(&workflow(), "doctor")).unwrap();
    let harness = root.join("smoke/harness");
    fs::create_dir_all(root.join("smoke")).unwrap();
    fs::write(
        &harness,
        "#!/bin/sh\n[ \"$*\" = 'doctor --json' ] || exit 99\nprintf '%s\\n' \"$STAND_IN_JSON\"\nexit \"$STAND_IN_CODE\"\n",
    )
    .unwrap();
    fs::set_permissions(&harness, fs::Permissions::from_mode(0o755)).unwrap();

    // Each case also checks where the step ended: a step that `-e` kills early fails too, without reaching its checks.
    let check = |json: &str, code: i32, passes: bool| {
        let done = run(root, json, code);
        let out = String::from_utf8_lossy(&done.stdout);
        let err = String::from_utf8_lossy(&done.stderr);
        let seen = format!("json={json} code={code} status={}\n{out}{err}", done.status);
        assert!(out.contains(&format!("doctor の終了コード: {code}\n")), "{seen}");
        assert_eq!(err.contains(REFUSED), code > 1, "{seen}");
        assert_eq!(done.status.success(), passes, "{seen}");
    };

    for code in [2, 101, 134] {
        check(LIST, code, false);
    }
    // The list is checked with jq, which the harness does not declare.
    if Command::new("jq").arg("--version").output().is_err() {
        eprintln!("no jq, so the cases of exit codes 0 and 1 are not run");
        return;
    }
    for code in [0, 1] {
        check(LIST, code, true);
        check(EMPTY, code, false);
    }
}
