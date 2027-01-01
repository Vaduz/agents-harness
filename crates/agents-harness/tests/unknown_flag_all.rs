//! Decision table that covers every subcommand of the table (`cli::COMMANDS`): an unknown flag stops it with the exit code 2, says why
//! on standard error, and prints nothing on standard output (nothing ran). The tables of the subcommands in groups
//! (tests/unknown_flag.rs, tests/usage_error_exit.rs and the table of each subcommand) stay; this one is the only place that looks at all of
//! them at once, so that a subcommand added to the table, or an argument reading changed so that a flag passes silently, fails here.
//!
//! The subcommands are read from the built binary (the hidden `__commands`), and every one of them must have a row here: a row with the
//! arguments that stop it, or an exemption with its reason (the only one is `start`, which hands its arguments to `tmuxp load`).
//!
//! A second table (`WORDS`) covers the two other mistakes on the command line, also with a row for every subcommand: a surplus word
//! stops with 2, and a subcommand that takes paths ends with 1 on a path that does not exist, so that neither passes without a word.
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
    ("cloud-check", Stops(&["wait", BOGUS])),
    ("schedule", Stops(&["list", BOGUS])),
    ("stats", Stops(&[BOGUS])),
    ("recall", Stops(&["list", BOGUS])),
    ("records", Stops(&["list", BOGUS])),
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

/// A word that no subcommand has a use for.
const WORD: &str = "zz-word";

/// A path that does not exist.
const NO_SUCH: &str = "no-such-file.ts";

/// What the second table says about a subcommand.
enum Words {
    /// Each command line, with `WORD` added at its end, stops with 2 and names the word.
    Named(&'static [&'static [&'static str]]),
    /// The same, for a refusal that prints only the usage.
    Usage(&'static [&'static [&'static str]]),
    /// Takes paths: each command line, with `NO_SUCH` added at its end, ends with 1 and says that the file cannot be read.
    Paths(&'static [&'static [&'static str]]),
    /// Not looked at, with the reason.
    Skipped(&'static str),
}

use Words::{Named, Paths, Skipped, Usage};

/// One row per subcommand of `cli::COMMANDS`, by name.
const WORDS: &[(&str, Words)] = &[
    (
        "check",
        Named(&[&["--plan"], &["--plan", "all"], &["--harness", "--plan"]]),
    ),
    ("doctor", Named(&[&["--local"]])),
    ("guard-cases", Named(&[&[]])),
    ("sync", Named(&[&["--check"]])),
    ("init", Named(&[&["--dry"]])),
    (
        "template",
        Skipped(
            "the words after apply are unit names, and tests/agents_template.rs covers a unit that the ledger lacks",
        ),
    ),
    ("version", Usage(&[&[]])),
    ("install", Usage(&[&[]])),
    ("git-hooks", Named(&[&[], &["--check"]])),
    ("config", Named(&[&["get", "guard.enabled"]])),
    ("publish-check", Usage(&[&["identity"]])),
    ("lint", Paths(&[&[], &["--json"], &["AGENTS.md"]])),
    ("coverage", Named(&[&[]])),
    ("size", Usage(&[&[]])),
    ("ts-syntax", Paths(&[&[], &["--json"]])),
    ("docs", Paths(&[&[], &["--json"]])),
    ("markup", Paths(&[&[], &["--json"], &["AGENTS.md"]])),
    ("terms", Paths(&[&[], &["--json"], &["AGENTS.md"]])),
    ("claims", Paths(&[&[], &["--json"], &["--no-gate"]])),
    ("drift", Named(&[&[], &["--top", "5"]])),
    (
        "doc-search",
        Skipped("the words are search terms; tests/doc_search.rs covers a --path that does not exist"),
    ),
    (
        "adr-next",
        Named(&[&["some-slug"], &["--list"], &["--release", "9999"]]),
    ),
    ("link-inventory", Named(&[&["out.tsv", "."]])),
    ("link-sweep", Named(&[&["AGENTS.md", "."]])),
    ("start", Skipped("start hands its arguments to `tmuxp load`")),
    ("restart", Usage(&[&["--status"]])),
    ("workers", Named(&[&["list"]])),
    ("stop", Named(&[&["--check"]])),
    ("tmp-owners", Named(&[&[]])),
    ("tmp-clean", Usage(&[&["--check"]])),
    ("watch", Named(&[&["--once"]])),
    ("sessions", Named(&[&[]])),
    ("phases", Named(&[&["list"], &["help"]])),
    ("message", Named(&[&["list"]])),
    ("tasks", Named(&[&["list"], &["help"]])),
    ("cloud-check", Named(&[&["wait", "1"], &["session", "x"], &["help"]])),
    ("schedule", Named(&[&["list"], &["help"]])),
    ("stats", Named(&[&[]])),
    ("recall", Named(&[&["list"]])),
    ("records", Named(&[&["list"], &["set-aside"]])),
    (
        "hook",
        Skipped("the hosts' wiring calls hooks, and the exit code 2 of a hook stops a tool call"),
    ),
    ("doctor-cases", Skipped("the words are test-name filters")),
    ("check-derived", Named(&[&[]])),
    ("release-check", Usage(&[&["v0.0.0"]])),
    ("harness-only", Named(&[&[]])),
    ("release-assets", Usage(&[&["v0.0.0"]])),
    ("template-ledger", Usage(&[&["--check"]])),
    ("issue-refs", Usage(&[&[]])),
    ("private-names", Usage(&[&[]])),
    ("help-comments", Usage(&[&[]])),
    ("comment-language", Usage(&[&[]])),
    ("commands-doc", Usage(&[&[]])),
    ("command-forms", Usage(&[&[]])),
    ("doctor-doc", Usage(&[&[]])),
    ("translations", Usage(&[&["--check"]])),
    ("exports", Named(&[&[], &["--roots", "src"]])),
    ("cycles", Named(&[&[], &["--roots", "src"]])),
    ("mocks", Named(&[&[], &["--roots", "src"]])),
    ("deps", Named(&[&[], &["--provided", "x"]])),
];

/// Whether the subcommand does what the row says on each of its command lines. `Err` says what was different.
fn answers(root: &Path, name: &str, words: &Words) -> Result<(), String> {
    match words {
        Skipped(_) => Ok(()),
        Named(lines) | Usage(lines) => {
            for line in *lines {
                let mut args = line.to_vec();
                args.push(WORD);
                stops_on(root, name, &args)?;
                let (_, _, err) = run(root, name, &args);
                if matches!(words, Named(_)) && !err.contains(WORD) {
                    return Err(format!("{name} {args:?}: does not name the word\n{err}"));
                }
            }
            Ok(())
        }
        Paths(lines) => {
            for line in *lines {
                let mut args = line.to_vec();
                args.push(NO_SUCH);
                let (code, out, err) = run(root, name, &args);
                let said = format!("{out}{err}");
                if code != Some(1) || !said.contains(NO_SUCH) || !said.contains("unreadable") {
                    return Err(format!(
                        "{name} {args:?}: a missing file is not reported with 1 ({code:?})\n{said}"
                    ));
                }
            }
            Ok(())
        }
    }
}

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
    // TMPDIR points into the clone, so that the reservation of `adr-next` is not left in the OS temporary directory.
    let tmp = root.join(".tmp");
    std::fs::create_dir_all(&tmp).expect("a temporary directory");
    let env = [(LANG_ENV, "ja".to_string()), ("TMPDIR", tmp.display().to_string())];
    let done = run_isolated(root, &full, &env);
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

#[test]
fn every_subcommand_has_exactly_one_row_for_surplus_words() {
    let scratch = Scratch::new("surplus-word-rows");
    let root = harness_clone(&scratch);
    let mut in_table: Vec<String> = commands(&root).into_iter().map(|(name, _)| name).collect();
    let mut in_rows: Vec<String> = WORDS.iter().map(|(name, _)| (*name).to_string()).collect();
    in_table.sort();
    in_rows.sort();
    assert_eq!(in_rows, in_table);
    for (name, words) in WORDS {
        if let Skipped(reason) = words {
            assert!(reason.chars().count() > 20, "the exemption of {name} has no reason");
        }
    }
}

#[test]
fn a_surplus_word_and_a_missing_file_do_not_pass() {
    let scratch = Scratch::new("surplus-word-all");
    let root = harness_clone(&scratch);
    let found: Vec<String> = WORDS
        .iter()
        .filter_map(|(name, words)| answers(&root, name, words).err())
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_surplus_word_check_fails_on_a_subcommand_that_takes_the_word() {
    let scratch = Scratch::new("surplus-word-pair");
    let root = harness_clone(&scratch);
    // Passing example: a subcommand that refuses the word, and one that reports the missing file.
    assert_eq!(answers(&root, "drift", &Named(&[&[]])), Ok(()));
    assert_eq!(answers(&root, "terms", &Paths(&[&[]])), Ok(()));
    // Failing examples: a subcommand that takes the word as a search term, and one that takes it as a path and so ends with 1.
    assert!(answers(&root, "doc-search", &Named(&[&[]])).is_err());
    assert!(answers(&root, "terms", &Named(&[&[]])).is_err());
    assert!(answers(&root, "drift", &Paths(&[&[]])).is_err());
}
