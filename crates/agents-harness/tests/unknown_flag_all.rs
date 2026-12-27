//! Decision table that covers every subcommand of the table (`cli::COMMANDS`): an unknown flag stops it with the exit code 2, says why
//! on standard error, and prints nothing on standard output (nothing ran). The tables of the subcommands in groups
//! (tests/unknown_flag.rs, tests/usage_error_exit.rs and the table of each subcommand) stay; this one is the only place that looks at all of
//! them at once, so that a subcommand added to the table, or an argument reading changed so that a flag passes silently, fails here.
//!
//! The subcommands are read from the built binary (the hidden `__commands`), and every one of them must have a row here: a row with the
//! arguments that stop it, or an exemption with its reason (the only one is `start`, which hands its arguments to `tmuxp load`).
//!
//! A flag that passes silently would run the subcommand, and some of them are heavy or reach outside (check-derived builds a derived clone,
//! release-assets builds the release targets, start starts a tmux session). So the table launches them only in a temporary clone with an
//! emptied environment (no TMUX, no token) and a PATH that holds only git (no mise, cargo, tmux or bun), where a run that went on would
//! fail by itself and print something. `start` is not launched at all.

mod common;

use std::path::Path;

use common::{LANG_ENV, Scratch, git_tree, json_of, run_isolated, text};

/// A flag that no subcommand reads.
const BOGUS: &str = "--bogus-flag";

const HARNESS_MARKER_BODY: &str = "[package]\nname = \"agents-harness\"\n";

/// What the table says about a subcommand.
enum Row {
    /// Launched with these arguments, it stops with 2.
    Stops(&'static [&'static str]),
    /// Not launched, with the reason.
    Exempt(&'static str),
}

use Row::{Exempt, Stops};

/// One row per subcommand of `cli::COMMANDS`, by name.
const TABLE: &[(&str, Row)] = &[
    ("check", Stops(&[BOGUS])),
    ("doctor", Stops(&[BOGUS])),
    ("guard-cases", Stops(&[BOGUS])),
    ("sync", Stops(&[BOGUS])),
    ("init", Stops(&[BOGUS])),
    ("template", Stops(&[BOGUS])),
    ("version", Stops(&[BOGUS])),
    ("install", Stops(&[BOGUS])),
    ("git-hooks", Stops(&[BOGUS])),
    ("publish-check", Stops(&[BOGUS])),
    ("lint", Stops(&[BOGUS])),
    ("coverage", Stops(&[BOGUS])),
    ("size", Stops(&[BOGUS])),
    ("ts-syntax", Stops(&[BOGUS])),
    ("docs", Stops(&[BOGUS])),
    ("markup", Stops(&[BOGUS])),
    ("terms", Stops(&[BOGUS])),
    ("claims", Stops(&[BOGUS])),
    ("drift", Stops(&[BOGUS])),
    ("doc-search", Stops(&[BOGUS])),
    ("adr-next", Stops(&[BOGUS])),
    ("link-inventory", Stops(&[BOGUS])),
    ("link-sweep", Stops(&[BOGUS])),
    (
        "start",
        Exempt(
            "start hands its arguments to `tmuxp load` and does not stop on an unknown flag (the `-h` of start: additional arguments to tmuxp load); \
             launching it starts a tmux session. start の引数は tmuxp load に渡すので、知らないフラグでは止まらない。起動すると tmux のセッションを起動する",
        ),
    ),
    ("restart", Stops(&[BOGUS])),
    ("workers", Stops(&[BOGUS])),
    ("stop", Stops(&[BOGUS])),
    ("tmp-owners", Stops(&[BOGUS])),
    ("tmp-clean", Stops(&[BOGUS])),
    ("watch", Stops(&[BOGUS])),
    ("sessions", Stops(&[BOGUS])),
    ("phases", Stops(&["list", BOGUS])),
    ("message", Stops(&["send", BOGUS])),
    ("tasks", Stops(&["list", BOGUS])),
    ("schedule", Stops(&["list", BOGUS])),
    ("stats", Stops(&[BOGUS])),
    ("recall", Stops(&["list", BOGUS])),
    ("config", Stops(&[BOGUS])),
    // A name that is not a hook is refused with 2, so the flag stands in the place of the hook name.
    ("hook", Stops(&[BOGUS])),
    ("doctor-cases", Stops(&[BOGUS])),
    ("check-derived", Stops(&[BOGUS])),
    ("release-check", Stops(&[BOGUS])),
    ("harness-only", Stops(&[BOGUS])),
    // The flag is read as the name of the tag, which is refused as a name that is not one or of a wrong form, before anything is built.
    ("release-assets", Stops(&[BOGUS])),
    ("template-ledger", Stops(&[BOGUS])),
    ("issue-refs", Stops(&[BOGUS])),
    ("private-names", Stops(&[BOGUS])),
    ("help-comments", Stops(&[BOGUS])),
    ("comment-language", Stops(&[BOGUS])),
    ("commands-doc", Stops(&[BOGUS])),
    ("command-forms", Stops(&[BOGUS])),
    ("doctor-doc", Stops(&[BOGUS])),
    ("translations", Stops(&[BOGUS])),
    ("exports", Stops(&[BOGUS])),
    ("cycles", Stops(&[BOGUS])),
    ("mocks", Stops(&[BOGUS])),
    ("deps", Stops(&[BOGUS])),
];

/// A temporary clone that is the harness repository (the development subcommands run only there; outside it they stop with 2 for another
/// reason, which would pass the table without the flag being read).
fn harness_clone(scratch: &Scratch) -> std::path::PathBuf {
    git_tree(
        scratch,
        &[
            ("AGENTS.md", "# a\n"),
            ("crates/agents-harness/Cargo.toml", HARNESS_MARKER_BODY),
        ],
    )
}

fn run(root: &Path, name: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let mut full = vec![name];
    full.extend_from_slice(args);
    let done = run_isolated(root, &full, &[(LANG_ENV, "ja".to_string())]);
    (done.status.code(), text(&done.stdout), text(&done.stderr))
}

/// Whether the subcommand stopped as the table says: the exit code 2, nothing on standard output, and a reason on standard error.
/// `Err` says what was different.
fn stops_on(root: &Path, name: &str, args: &[&str]) -> Result<(), String> {
    let (code, out, err) = run(root, name, args);
    if code != Some(2) {
        return Err(format!(
            "{name} {args:?}: the exit code is not 2 ({code:?})\n{out}{err}"
        ));
    }
    if !out.is_empty() {
        return Err(format!(
            "{name} {args:?}: wrote to standard output (something ran)\n{out}"
        ));
    }
    if err.is_empty() {
        return Err(format!("{name} {args:?}: says nothing on standard error"));
    }
    Ok(())
}

/// The subcommands of the table of the built binary: name → kind.
fn commands(root: &Path) -> Vec<(String, String)> {
    let done = run_isolated(root, &["__commands"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    json_of(&done)
        .as_array()
        .expect("an array")
        .iter()
        .map(|row| {
            (
                row["name"].as_str().expect("name").to_string(),
                row["kind"].as_str().expect("kind").to_string(),
            )
        })
        .collect()
}

#[test]
fn every_subcommand_of_the_table_has_exactly_one_row() {
    let scratch = Scratch::new("unknown-flag-all-rows");
    let root = harness_clone(&scratch);
    let in_table: Vec<String> = commands(&root).into_iter().map(|(name, _)| name).collect();
    let in_rows: Vec<&str> = TABLE.iter().map(|(name, _)| *name).collect();
    let missing: Vec<&String> = in_table
        .iter()
        .filter(|name| !in_rows.contains(&name.as_str()))
        .collect();
    let stale: Vec<&&str> = in_rows
        .iter()
        .filter(|name| !in_table.iter().any(|known| known == *name))
        .collect();
    let mut twice: Vec<&&str> = in_rows
        .iter()
        .filter(|name| in_rows.iter().filter(|other| other == name).count() > 1)
        .collect();
    twice.dedup();
    assert!(
        missing.is_empty() && stale.is_empty() && twice.is_empty(),
        "cli::COMMANDS and the rows of the decision table differ. in the command table but without a row: {missing:?} / with a row but not in the command table: {stale:?} / with 2 rows: {twice:?}"
    );
}

#[test]
fn every_subcommand_stops_with_2_on_an_unknown_flag_before_anything_runs() {
    let scratch = Scratch::new("unknown-flag-all");
    let root = harness_clone(&scratch);
    let mut found = Vec::new();
    for (name, row) in TABLE {
        if let Stops(args) = row
            && let Err(why) = stops_on(&root, name, args)
        {
            found.push(why);
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn an_exemption_has_a_reason_and_is_the_start_only() {
    let exempt: Vec<&str> = TABLE
        .iter()
        .filter_map(|(name, row)| matches!(row, Exempt(_)).then_some(*name))
        .collect();
    assert_eq!(exempt, ["start"]);
    for (name, row) in TABLE {
        if let Exempt(reason) = row {
            assert!(reason.chars().count() > 20, "the exemption of {name} has no reason");
        }
    }
}

#[test]
fn the_check_fails_on_a_subcommand_that_does_not_stop() {
    let scratch = Scratch::new("unknown-flag-all-pair");
    let root = harness_clone(&scratch);
    // Passing example: a subcommand that stops on the flag.
    assert_eq!(stops_on(&root, "version", &[BOGUS]), Ok(()));
    // Failing examples: it ends with 0 (version without the flag), it stops with 2 but prints on standard output (hook without a name prints
    // its usage there), and it ends with 1.
    assert!(stops_on(&root, "version", &[]).is_err());
    assert!(stops_on(&root, "hook", &[]).is_err());
    assert!(stops_on(&root, "link-sweep", &["no-such-file.tsv"]).is_err());
}
