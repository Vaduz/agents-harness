//! Decision table of the line about a settings file that is there and cannot be read, for every subcommand of the table (`cli::COMMANDS`).
//!
//! The line is written before the subcommand runs, so each one is launched with a flag it does not read: it stops there, after the line.
//! The subcommands are read from the built binary (the hidden `__commands`), and every one of them must have a row here.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{LANG_ENV, Scratch, git_tree, json_of, run_isolated, text};

const BOGUS: &str = "--bogus-flag";
const SETTINGS: &str = ".config/agent-harness.toml";
const NOTICED_ENV: &str = "AGENTS_HARNESS_SETTINGS_NOTICED";
/// A table written twice, so that the file is not TOML.
const BROKEN: &str = "[docs.path_placeholders]\n[docs.path_placeholders]\n";
const READABLE: &str = "[docs.path_placeholders]\n";

enum Row {
    /// Writes the line before it runs.
    Says,
    /// Says it in its own words, or not to standard error, with the reason.
    Own(&'static str),
    /// Not launched, with the reason.
    Exempt(&'static str),
}

use Row::{Exempt, Own, Says};

const TABLE: &[(&str, Row)] = &[
    ("check", Says),
    ("doctor", Own("item T02 reports it")),
    ("guard-cases", Says),
    ("sync", Says),
    ("init", Says),
    ("template", Says),
    ("version", Says),
    ("install", Says),
    ("git-hooks", Says),
    ("publish-check", Own("stops and prints the reason")),
    ("lint", Says),
    ("coverage", Says),
    ("size", Says),
    ("ts-syntax", Says),
    ("docs", Says),
    ("markup", Says),
    ("terms", Says),
    ("claims", Says),
    ("drift", Says),
    ("doc-search", Says),
    ("adr-next", Says),
    ("link-inventory", Says),
    ("link-sweep", Says),
    (
        "start",
        Exempt("stops and names the file itself (checked with the own words); other arguments start tmux"),
    ),
    ("restart", Says),
    ("workers", Says),
    ("stop", Says),
    ("tmp-owners", Says),
    ("tmp-clean", Says),
    ("watch", Says),
    ("sessions", Says),
    ("phases", Says),
    ("message", Says),
    ("tasks", Says),
    ("cloud-check", Says),
    ("schedule", Says),
    ("stats", Says),
    ("recall", Says),
    ("records", Says),
    ("config", Says),
    ("hook", Own("the hooks put it in systemMessage")),
    ("doctor-cases", Says),
    ("check-derived", Says),
    ("release-check", Says),
    ("harness-only", Says),
    ("release-assets", Says),
    ("template-ledger", Says),
    ("issue-refs", Says),
    ("private-names", Says),
    ("help-comments", Says),
    ("comment-language", Says),
    ("commands-doc", Says),
    ("command-forms", Says),
    ("doctor-doc", Says),
    ("translations", Says),
    ("exports", Says),
    ("cycles", Says),
    ("mocks", Says),
    ("deps", Says),
];

/// A temporary clone that is the harness repository (the development subcommands run only there) with `settings` as its settings file.
fn clone_with(scratch: &Scratch, settings: Option<&str>) -> PathBuf {
    let mut files = vec![
        ("AGENTS.md", "# a\n"),
        (
            "crates/agents-harness/Cargo.toml",
            "[package]\nname = \"agents-harness\"\n",
        ),
    ];
    if let Some(settings) = settings {
        files.push((SETTINGS, settings));
    }
    git_tree(scratch, &files)
}

/// (exit code, standard output, standard error) in the language that the environment `env` leads to.
fn run(root: &Path, args: &[&str], env: &[(&str, String)]) -> (Option<i32>, String, String) {
    let tmp = root.join(".tmp");
    fs::create_dir_all(&tmp).expect("a temporary directory");
    let mut full = vec![("TMPDIR", tmp.display().to_string())];
    full.extend_from_slice(env);
    let done = run_isolated(root, args, &full);
    (done.status.code(), text(&done.stdout), text(&done.stderr))
}

/// The environment in which no variable names a language, so that the settings file is read while the language is decided.
fn no_language() -> Vec<(&'static str, String)> {
    vec![(LANG_ENV, String::new()), ("LANG", "C".to_string())]
}

/// The lines of `said` that are the line about the settings file of `root` (a finding that quotes it is indented).
fn notices<'a>(root: &Path, said: &'a str) -> Vec<&'a str> {
    let head = format!("cannot read {} ", root.join(SETTINGS).display());
    said.lines()
        .filter(|line| line.starts_with(&head) && line.ends_with("default values."))
        .collect()
}

fn has_japanese(line: &str) -> bool {
    line.chars()
        .any(|c| matches!(c, '\u{3000}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
}

#[test]
fn every_subcommand_of_the_table_has_a_row() {
    let scratch = Scratch::new("settings-notice-rows");
    let root = clone_with(&scratch, None);
    let done = run_isolated(&root, &["__commands"], &[]);
    let mut known: Vec<String> = json_of(&done)
        .as_array()
        .expect("an array")
        .iter()
        .map(|row| row["name"].as_str().expect("name").to_string())
        .collect();
    let mut rows: Vec<String> = TABLE.iter().map(|(name, _)| (*name).to_string()).collect();
    known.sort();
    rows.sort();
    assert_eq!(rows, known);
    for (name, row) in TABLE {
        if let Own(reason) | Exempt(reason) = row {
            assert!(!reason.is_empty(), "{name} has no reason");
        }
    }
}

#[test]
fn a_broken_file_is_named_once_and_in_one_language_and_a_readable_one_changes_nothing() {
    let broken = Scratch::new("settings-notice-broken");
    let broken_root = clone_with(&broken, Some(BROKEN));
    let readable = Scratch::new("settings-notice-readable");
    let readable_root = clone_with(&readable, Some(READABLE));
    let missing = Scratch::new("settings-notice-missing");
    let missing_root = clone_with(&missing, None);
    let mut found = Vec::new();
    for (name, row) in TABLE {
        if matches!(row, Exempt(_)) {
            continue;
        }
        let expected = usize::from(matches!(row, Says));
        let (_, _, err) = run(&broken_root, &[name, BOGUS], &no_language());
        let lines = notices(&broken_root, &err);
        if lines.len() != expected {
            found.push(format!("{name}: {} lines, not {expected}\n{err}", lines.len()));
        }
        if let Some(line) = lines.first()
            && (has_japanese(line) || !line.contains("line 2, column"))
        {
            found.push(format!("{name}: {line}"));
        }
        for (state, root) in [("readable", &readable_root), ("missing", &missing_root)] {
            let (_, out, err) = run(root, &[name, BOGUS], &no_language());
            if !notices(root, &format!("{out}{err}")).is_empty() {
                found.push(format!("{name}: a line for a {state} file\n{out}{err}"));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_line_is_japanese_throughout_when_the_environment_says_japanese() {
    let scratch = Scratch::new("settings-notice-ja");
    let root = clone_with(&scratch, Some(BROKEN));
    let env = [(LANG_ENV, String::new()), ("LANG", "ja_JP.UTF-8".to_string())];
    let (_, _, err) = run(&root, &["docs", BOGUS], &env);
    assert!(err.contains("2 行"), "{err}");
    assert!(err.contains("既定値で動いている。"), "{err}");
    assert!(!err.contains("the TOML") && !err.contains("default values"), "{err}");
}

/// `help` and `-h` print the description only.
#[test]
fn a_request_for_the_description_has_no_line() {
    let scratch = Scratch::new("settings-notice-help");
    let root = clone_with(&scratch, Some(BROKEN));
    for args in [["docs", "-h"], ["exports", "--help"]] {
        let (_, out, err) = run(&root, &args, &no_language());
        assert!(notices(&root, &format!("{out}{err}")).is_empty(), "{args:?}\n{err}");
    }
}

#[test]
fn the_line_is_on_standard_error_and_the_json_and_the_exit_code_are_as_they_were() {
    let scratch = Scratch::new("settings-notice-json");
    let root = clone_with(&scratch, Some(BROKEN));
    let (code, out, err) = run(&root, &["docs", "--json"], &no_language());
    assert_eq!(notices(&root, &err).len(), 1, "{err}");
    serde_json::from_str::<serde_json::Value>(&out).unwrap_or_else(|why| panic!("{why}\n{out}"));
    // The same run, told that the line was written already: the only difference is the line.
    let mut env = no_language();
    env.push((NOTICED_ENV, root.join(SETTINGS).display().to_string()));
    let (quiet_code, quiet_out, quiet_err) = run(&root, &["docs", "--json"], &env);
    assert!(notices(&root, &quiet_err).is_empty(), "{quiet_err}");
    assert_eq!((quiet_code, quiet_out), (code, out));
}

/// The mark holds the path of one file: a process that works on another repository still writes its line.
#[test]
fn a_mark_for_another_file_does_not_silence_the_line() {
    let scratch = Scratch::new("settings-notice-other");
    let root = clone_with(&scratch, Some(BROKEN));
    let mut env = no_language();
    env.push((NOTICED_ENV, "/elsewhere/.config/agent-harness.toml".to_string()));
    let (_, _, err) = run(&root, &["docs"], &env);
    assert_eq!(notices(&root, &err).len(), 1, "{err}");
}

#[test]
fn the_commands_that_say_it_in_their_own_words_do_say_it() {
    let scratch = Scratch::new("settings-notice-own");
    let root = clone_with(&scratch, Some(BROKEN));
    let path = root.join(SETTINGS).display().to_string();
    let (_, out, _) = run(&root, &["doctor", "--local", "--json"], &no_language());
    assert!(out.contains(&path), "{out}");
    // `start` needs a repository that has the harness: a layout and a pin.
    let installed = Scratch::new("settings-notice-start");
    let installed_root = git_tree(
        &installed,
        &[
            (".agents/harness/tmuxp.yaml", "session_name: t\nwindows: []\n"),
            (".config/mise/conf.d/agents-harness.toml", "[tools]\n"),
            (SETTINGS, BROKEN),
        ],
    );
    let (code, out, err) = run(&installed_root, &["start", "--check"], &no_language());
    let said = format!("{out}{err}");
    let named = installed_root.join(SETTINGS).display().to_string();
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains(&named) && said.contains("line 2, column"), "{said}");
    let (code, _, err) = run(&root, &["publish-check", "identity"], &no_language());
    assert_eq!(code, Some(1), "{err}");
    assert!(
        err.contains("agent-harness.toml") && err.contains("line 2, column"),
        "{err}"
    );
}

/// `check --harness` starts subcommands of this executable as its steps and shows the output of those that fail.
#[test]
fn check_shows_the_line_once_with_the_steps_it_starts() {
    let scratch = Scratch::new("settings-notice-check");
    // Broken in the working tree only: with the broken file in the index, key-check stops before the lanes.
    let root = clone_with(&scratch, Some(READABLE));
    fs::write(root.join(SETTINGS), BROKEN).expect("break the settings");
    let (_, out, err) = run(&root, &["check", "--harness"], &no_language());
    let said = format!("{out}{err}");
    assert!(
        said.contains("✗ docs"),
        "a step that writes the line has to fail here\n{said}"
    );
    assert_eq!(notices(&root, &said).len(), 1, "{said}");
}
