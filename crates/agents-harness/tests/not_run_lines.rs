//! A test that does not run, or not all of its cases, says so through `common::not_run` (`src/not_run.rs`), so that
//! `check --harness` can list it. This table stops a test that prints such a line itself, and checks that the helper
//! writes the record. It cannot find a test that returns early and prints nothing.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::not_run::{self, Kind, RECORD_ENV, Record};
use common::{Scratch, repo_root};

/// The words a line about a skipped test has used.
const WORDS: [&str; 4] = ["not run", "not checked", "was not", "not started"];

/// `rest`, which starts just after an opening parenthesis, up to the parenthesis that closes it.
fn arguments(rest: &str) -> &str {
    let mut open = 1;
    let end = rest.char_indices().find(|(_, c)| {
        open += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        open == 0
    });
    end.map_or(rest, |(at, _)| &rest[..at])
}

/// The line numbers of the `eprintln!` and `println!` calls of `source` whose text holds one of `WORDS`.
fn own_lines(source: &str) -> Vec<usize> {
    source
        .match_indices("println!(")
        .filter(|(at, name)| {
            let call = arguments(&source[at + name.len()..]);
            WORDS.iter().any(|word| call.contains(word))
        })
        .map(|(at, _)| source[..at].matches('\n').count() + 1)
        .collect()
}

fn rust_files(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn no_file_prints_its_own_line_about_a_test_that_is_not_run() {
    // Failing examples: the forms the decision tables used. Passing examples: the helper, and another line.
    let skip = "eprintln!(\"no tmux, so this pair is not run\");";
    assert_eq!(own_lines(&format!("a\n{skip}")), [2]);
    assert_eq!(own_lines("eprintln!(\n    \"the path is not checked: {x}\"\n);"), [1]);
    assert!(own_lines("println!(\"{}\", f(a)),\n// was not\n").is_empty());
    assert!(own_lines("not_run::tool(\"tmux\", \"this pair is not run\");\nprintln!(\"ran\");").is_empty());

    let crate_dir = repo_root().join("crates/agents-harness");
    let mut files = Vec::new();
    rust_files(&crate_dir.join("src"), &mut files);
    rust_files(&crate_dir.join("tests"), &mut files);
    // The helper prints the line, and this file holds the examples.
    let own = [
        crate_dir.join("src/not_run.rs"),
        crate_dir.join("tests/not_run_lines.rs"),
    ];
    let found: Vec<String> = files
        .iter()
        .filter(|file| !own.contains(file))
        .flat_map(|file| {
            own_lines(&fs::read_to_string(file).unwrap())
                .into_iter()
                .map(move |line| format!("{}:{line}", file.display()))
        })
        .collect();
    assert!(
        found.is_empty(),
        "call not_run::tool, not_run::case or not_run::have (crates/agents-harness/src/not_run.rs) instead of printing \
         the line, so that check --harness lists the test: {found:#?}"
    );
}

#[test]
#[ignore = "run by the_helper_writes_one_record_for_each_missing_tool as another process"]
fn says_what_is_not_run() {
    assert!(not_run::have(&[("present", true)], "this case"));
    assert!(!not_run::have(&[("present", true), ("gone", false)], "this case"));
    not_run::case("no way", "that case");
}

#[test]
fn the_helper_writes_one_record_for_each_missing_tool() {
    let scratch = Scratch::new("not-run-records");
    let file = scratch.path.join("records");
    let done = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "says_what_is_not_run", "--ignored"])
        .env(RECORD_ENV, &file)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", common::text(&done.stdout));
    let records: Vec<Record> = fs::read_to_string(&file)
        .unwrap()
        .lines()
        .filter_map(Record::parse)
        .collect();
    let record = |kind, thing: &str| Record {
        kind,
        thing: thing.to_string(),
        test: "says_what_is_not_run".to_string(),
    };
    assert_eq!(records, [record(Kind::Tool, "gone"), record(Kind::Case, "no way")]);
}
