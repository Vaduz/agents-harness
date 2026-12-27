//! Decision table: a test that starts the harness with an emptied environment must pass the coverage data variable on
//! (→ `common::profile_env`).
//!
//! The table scans every `.rs` under tests/. A bare `env_clear()` loses the data of the executable it starts, and the lines
//! it should have covered silently count as not covered. Nothing fails at the time (the tests pass), so this is stopped
//! here. Each rule has a pair of examples: one the scan stops, and one it lets through.

use std::fs;
use std::path::{Path, PathBuf};

/// The call this table looks for (built from two pieces so that this file does not contain the call itself).
fn needle() -> String {
    format!(".env_{}()", "clear")
}

/// What has to follow the call, ignoring white space and line breaks.
const PASSING: &str = ".envs(crate::common::profile_env())";

/// The 1-based lines of the calls in `source` that are not followed by `PASSING`. Comment lines are not looked at.
fn bare_calls(source: &str) -> Vec<usize> {
    let needle = needle();
    let mut found = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let Some(at) = line.find(&needle) else { continue };
        let mut after: String = line[at + needle.len()..].split_whitespace().collect();
        let mut next = index + 1;
        while after.len() < PASSING.len() && next < lines.len() {
            after.extend(lines[next].split_whitespace());
            next += 1;
        }
        if !after.starts_with(PASSING) {
            found.push(index + 1);
        }
    }
    found
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .expect("cannot read tests/")
        .map(|entry| entry.expect("entry of tests/").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn a_bare_call_is_stopped_and_one_followed_by_the_pass_through_is_not() {
    let call = needle();
    let bare = format!("let c = Command::new(x)\n    {call}\n    .env(\"A\", \"b\");\n");
    assert_eq!(
        bare_calls(&bare),
        [2],
        "a call with no pass-through after it is stopped"
    );
    let same_line = format!("Command::new(x){call}.args(y);\n");
    assert_eq!(
        bare_calls(&same_line),
        [1],
        "stopped when the rest of the same line is not the pass-through"
    );
    let end_of_file = format!("Command::new(x){call}");
    assert_eq!(
        bare_calls(&end_of_file),
        [1],
        "stopped even when the file ends right after the call"
    );

    let on_one_line = format!("Command::new(x){call}{PASSING}.args(y);\n");
    assert!(
        bare_calls(&on_one_line).is_empty(),
        "a pass-through on the same line is allowed"
    );
    let on_next_line = format!("Command::new(x)\n    {call}\n    {PASSING}\n    .env(\"A\", \"b\");\n");
    assert!(
        bare_calls(&on_next_line).is_empty(),
        "a pass-through wrapped to the next line is allowed"
    );
    let commented = format!("// {call} is described here\nlet x = 1;\n");
    assert!(bare_calls(&commented).is_empty(), "comment lines are not checked");
    assert!(
        bare_calls("let x = 1;\n").is_empty(),
        "nothing is found when there is no call"
    );
}

#[test]
fn the_calls_in_tests_pass_the_coverage_variable_on() {
    let mut files = Vec::new();
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"), &mut files);
    assert!(files.len() > 10, "cannot find the .rs files in tests/: {files:?}");
    let mut stopped = Vec::new();
    for path in &files {
        let source = fs::read_to_string(path).expect("cannot read a file in tests/");
        for line in bare_calls(&source) {
            stopped.push(format!("{}:{line}", path.display()));
        }
    }
    assert!(
        stopped.is_empty(),
        "`{PASSING}` does not immediately follow a call that clears the environment (the coverage data is lost and the executed lines are not counted): {stopped:?}"
    );
}
