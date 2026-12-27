//! Decision table for the 13 read-only subcommands that stop on a flag they do not read (doctor, lint, ts-syntax, exports, cycles, mocks, deps,
//! docs, markup, terms, claims, drift, tmp-owners; → docs/decisions/architecture.md#読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード-2-で止める),
//! and for check and git-hooks, which run or write and stop in the same way (→ docs/decisions/architecture.md#check-と-git-hooks-は知らないフラグを何も実行せず終了コード-2-で止める).
//!
//! In a temporary clone it launches each subcommand of the built binary with a flag it does not read, and checks that it stops with the
//! exit code 2 (1 is "there is a finding"), names the flag and how to see the usage, and prints nothing on standard output (nothing ran).
//! The pair is a flag the subcommand reads and a positional argument, which are not stopped.

mod common;

use common::{LANG_ENV, Scratch, git_tree, run_isolated, text};

/// Each subcommand with a flag it reads (a passing example). `--help` is read only in the first place, so it is not used here.
const READS: [(&str, &[&str]); 15] = [
    ("doctor", &["--local", "--json"]),
    ("lint", &["--json", "--max-files", "-5"]),
    ("ts-syntax", &["--json"]),
    ("exports", &["--roots", "src", "--list"]),
    ("cycles", &["--roots=src"]),
    ("mocks", &["--roots", "src"]),
    ("deps", &["--provided", "virtual:x"]),
    ("docs", &["--json", "a.md"]),
    ("markup", &["--json", "a.md"]),
    ("terms", &["--json", "a.md"]),
    ("claims", &["--no-gate", "a.md"]),
    ("drift", &["--top", "-5", "--min", "0"]),
    ("tmp-owners", &[]),
    ("check", &["--plan", "--json"]),
    ("git-hooks", &["--check"]),
];

fn run(root: &std::path::Path, language: &str, name: &str, args: &[&str]) -> std::process::Output {
    let mut full = vec![name];
    full.extend_from_slice(args);
    run_isolated(root, &full, &[(LANG_ENV, language.to_string())])
}

#[test]
fn an_unknown_flag_stops_with_2_before_anything_runs() {
    let scratch = Scratch::new("unknown-flag");
    let root = git_tree(&scratch, &[("a.md", "# a\n")]);
    for (name, _) in READS {
        for given in [&["--bogus-flag"][..], &["a.md", "--jsno"], &["-"]] {
            let done = run(&root, "ja", name, given);
            let (out, err) = (text(&done.stdout), text(&done.stderr));
            assert_eq!(done.status.code(), Some(2), "{name} {given:?}\n{out}{err}");
            assert!(out.is_empty(), "{name} {given:?} ran something:\n{out}");
            assert!(
                err.starts_with(&format!(
                    "知らない引数: {}（使い方は harness {name} --help）",
                    given.last().unwrap()
                )),
                "{name} {given:?}\n{err}"
            );
        }
    }
}

#[test]
fn the_stop_is_said_in_the_display_language() {
    let scratch = Scratch::new("unknown-flag-en");
    let root = git_tree(&scratch, &[("a.md", "# a\n")]);
    for (name, _) in READS {
        let done = run(&root, "en", name, &["--bogus-flag"]);
        assert_eq!(done.status.code(), Some(2), "{name}");
        assert_eq!(
            text(&done.stderr),
            format!("unknown argument: --bogus-flag (for the usage, see harness {name} --help)\n"),
            "{name}"
        );
    }
}

#[test]
fn a_flag_it_reads_and_a_positional_argument_are_not_stopped() {
    let scratch = Scratch::new("unknown-flag-reads");
    let root = git_tree(&scratch, &[("a.md", "# a\n")]);
    for (name, given) in READS {
        let done = run(&root, "ja", name, given);
        let err = text(&done.stderr);
        assert!(!err.contains("知らない引数"), "{name} {given:?}\n{err}");
        assert_ne!(
            done.status.code(),
            Some(2),
            "{name} {given:?}\n{}{err}",
            text(&done.stdout)
        );
    }
}

#[test]
fn a_typo_of_a_flag_it_reads_is_stopped() {
    let scratch = Scratch::new("unknown-flag-typo");
    let root = git_tree(&scratch, &[("a.md", "# a\n")]);
    for (name, flag) in [
        ("doctor", "--jsno"),
        ("terms", "--stagd"),
        ("lint", "--max-files=3"),
        ("cycles", "--list"),
        ("check", "--harnes"),
        ("check", "--plna"),
        ("check", "--jsno"),
        ("git-hooks", "--chek"),
    ] {
        let done = run(&root, "ja", name, &[flag]);
        assert_eq!(done.status.code(), Some(2), "{name} {flag}");
        assert!(text(&done.stderr).contains(flag), "{name} {flag}");
    }
}

#[test]
fn an_unknown_flag_writes_nothing() {
    let scratch = Scratch::new("unknown-flag-writes");
    let root = git_tree(
        &scratch,
        &[
            ("a.md", "# a\n"),
            (
                ".agents/harness/githooks/pre-commit",
                "#!/bin/sh\nexec \"$(dirname \"$0\")/../bin/bootstrap\" check hook\n",
            ),
        ],
    );
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        text(&done.stdout)
    };
    for (name, flag) in [("git-hooks", "--bogus-flag"), ("git-hooks", "--chek")] {
        assert_eq!(run(&root, "ja", name, &[flag]).status.code(), Some(2), "{name}");
    }
    // git-hooks did not point core.hooksPath.
    assert_eq!(git(&["config", "--get", "core.hooksPath"]), "");
    // Passing example: without the unknown flag, git-hooks points it.
    assert_eq!(run(&root, "ja", "git-hooks", &[]).status.code(), Some(0));
    assert_ne!(git(&["config", "--get", "core.hooksPath"]), "");
}
