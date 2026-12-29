//! Decision tables for the scripts of two steps of `.github/workflows/smoke-macos.yml`.
//!
//! - `version` passes for a real tag (`v…`) when the answer of `harness version` has the version of the tag, and for a
//!   test tag (`probe-<number>-<n>`) when the answer names any version. A tag of another form fails, and so does an
//!   executable that does not end with exit code 0.
//! - `doctor` passes when `harness doctor --json` ends with exit code 0 or 1 and returns a non-empty list.
//!
//! The scripts are read from the workflow file and run the way GitHub Actions runs a `run:` step without `shell:`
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

/// Writes the stand-in for the unpacked executable: it accepts only the arguments `args`.
fn stand_in(root: &Path, args: &str) {
    let harness = root.join("smoke/harness");
    fs::create_dir_all(root.join("smoke")).unwrap();
    fs::write(
        &harness,
        format!("#!/bin/sh\n[ \"$*\" = '{args}' ] || exit 99\nprintf '%s\\n' \"$STAND_IN_ANSWER\"\nexit \"$STAND_IN_CODE\"\n"),
    )
    .unwrap();
    fs::set_permissions(&harness, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Runs the script with `bash -e`, with a `harness` that prints `answer` and ends with `code`.
fn run(root: &Path, answer: &str, code: i32, tag: Option<&str>) -> Output {
    let mut command = Command::new("bash");
    command
        .arg("-e")
        .arg(root.join("step.sh"))
        .env("RUNNER_TEMP", root)
        .env("STAND_IN_ANSWER", answer)
        .env("STAND_IN_CODE", code.to_string())
        .stdin(Stdio::null());
    if let Some(tag) = tag {
        command.env("TAG", tag);
    }
    command.output().expect("bash")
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
    for (name, command) in [("version", "harness\" version"), ("doctor", "doctor --json")] {
        let script = script_of(&text, name);
        assert!(script.contains(command), "not the {name} step: {script}");
        assert!(
            !script.contains("${{"),
            "an expression that Actions expands cannot be run here: {script}"
        );
    }
}

/// The messages of the step `version`, one for each way it refuses.
const OTHER_VERSION: &str = "version の答えに 2.56.0 が無い";
const NO_VERSION: &str = "version の答えにバージョンが無い";
const OTHER_NAME: &str = "tag の名前が";

/// The cases run one after another in one test: the stand-in is written once, before the first launch.
#[test]
fn the_version_step_compares_by_the_form_of_the_tag() {
    let scratch = Scratch::new("smoke-macos-version");
    let root = scratch.path.as_path();
    fs::write(root.join("step.sh"), script_of(&workflow(), "version")).unwrap();
    stand_in(root, "version");

    let answer =
        |version: &str| format!("pinned version: none\nrunning package: agents-harness {version} (executable /x)");
    let right = answer("2.56.0");
    let other = answer("2.55.1");
    let rc = answer("2.56.0-rc.1");
    let none = "running package: agents-harness unknown".to_string();

    // `refused` is the message the step ends with. `None` means that no message of the step appears; the step then passes
    // only when `code` is 0.
    let check = |tag: &str, answer: &str, code: i32, refused: Option<&str>| {
        let done = run(root, answer, code, Some(tag));
        let out = String::from_utf8_lossy(&done.stdout);
        let err = String::from_utf8_lossy(&done.stderr);
        let seen = format!(
            "tag={tag} answer={answer} code={code} status={}\n{out}{err}",
            done.status
        );
        // An executable that fails ends the step at once, before the answer is printed or judged.
        assert_eq!(out.contains(answer), code == 0, "{seen}");
        for message in [OTHER_VERSION, NO_VERSION, OTHER_NAME] {
            assert_eq!(err.contains(message), refused == Some(message), "{seen}");
        }
        assert_eq!(done.status.success(), code == 0 && refused.is_none(), "{seen}");
    };

    check("v2.56.0", &right, 0, None);
    check("v2.56.0", &other, 0, Some(OTHER_VERSION));
    check("v2.56.0-rc.1", &rc, 0, None);
    check("probe-66-1", &right, 0, None);
    check("probe-66-12", &other, 0, None);
    check("probe-66-1", &none, 0, Some(NO_VERSION));
    for tag in ["v2.56.0", "probe-66-1"] {
        check(tag, &right, 101, None);
        check(tag, &right, 134, None);
    }
    for tag in [
        "",
        "v",
        "vnext",
        "2.56.0",
        "probe-66",
        "probe-1x-2",
        "probe-1-2-x",
        "x-probe-1-2",
    ] {
        check(tag, &right, 0, Some(OTHER_NAME));
    }
}

/// The cases run one after another in one test: the stand-in is written once, before the first launch.
#[test]
fn the_doctor_step_passes_only_for_exit_codes_0_and_1_with_items() {
    let scratch = Scratch::new("smoke-macos");
    let root = scratch.path.as_path();
    fs::write(root.join("step.sh"), script_of(&workflow(), "doctor")).unwrap();
    stand_in(root, "doctor --json");

    // Each case also checks where the step ended: a step that `-e` kills early fails too, without reaching its checks.
    let check = |json: &str, code: i32, passes: bool| {
        let done = run(root, json, code, None);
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
