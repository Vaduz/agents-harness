//! Decision table for the runner of the pre-commit check (`check`)
//! (→ docs/decisions/checks.md#checks-と-lint-の出力の形を判定表で固定する).
//!
//! It checks how the plan is built and how lanes behave, and the only commands actually run are ones that finish at
//! once, such as `true` / `false`. The settings are placed in a temporary git clone, and the path launched from a git
//! hook is checked by actually committing. The list of the harness's own steps (`--harness`) is held by a Rust table
//! (src/checks/harness.rs), so no development environment (.venv) is placed in the temporary clone. The harness's
//! own steps are actually run only in the form where a change to documents alone narrows them to the docs lane (docs,
//! markup, terms and claims of this executable). The rust lane (mise exec) and doctor are not run in the temporary
//! clone (so as not to leave a record of the temporary directory in the location of mise's state).
//!
//! The existence of the entry point's destination is checked by tests/cli.rs.

mod common;

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::{Scratch, bin, git_unchecked, text, write, write_exec};
use serde_json::Value;

const STEPS_OK: &str = "[git.pre_commit]\nenabled = true\nsteps = [\n  { id = \"a\", cmd = \"true\", lane = \"one\" },\n  { id = \"b\", cmd = \"true\", lane = \"two\" },\n]\n";
const STEPS_FAIL_FAST: &str = "[git.pre_commit]\nenabled = true\nsteps = [\n  { id = \"first\",  cmd = \"false\", lane = \"one\" },\n  { id = \"second\", cmd = \"true\",  lane = \"one\" },\n  { id = \"other\",  cmd = \"true\",  lane = \"two\" },\n]\n";
const STEPS_DISABLED: &str = "[git.pre_commit]\nenabled = false\nsteps = [{ id = \"a\", cmd = \"false\" }]\n";
const STEPS_EMPTY: &str = "[git.pre_commit]\nenabled = true\nsteps = []\n";
const STEPS_BROKEN: &str =
    "[git.pre_commit]\nenabled = true\nsteps = [{ id = \"a\" }, { id = \"b\", cmd = \"true\" }]\n";
const STEPS_DOCS_HEAVY: &str = "[git.pre_commit]\nenabled = true\nsteps = [\n  { id = \"docs\", cmd = \"true\", lane = \"a\", docs_only = true },\n  { id = \"heavy\", cmd = \"true\", lane = \"b\" },\n]\n";
const PIN: &str = ".agents/harness/harness-pin.toml";
const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\nversion = \"0.0.0\"\n";

/// A temporary clone that holds only the settings (`<scratch>/<name>`).
fn fixture(scratch: &Scratch, name: &str, toml: &str) -> PathBuf {
    let repo = scratch.path.join(name);
    fs::create_dir_all(repo.join(".agents/harness")).unwrap();
    write(&repo, ".config/agent-harness.toml", toml);
    git_unchecked(&repo, &["init", "-q", "."]);
    git_unchecked(&repo, &["config", "user.email", "cases@example.invalid"]);
    git_unchecked(&repo, &["config", "user.name", "cases"]);
    repo
}

/// The plan of the harness's own steps (lane → step id. The source is the table in src/checks/harness.rs).
fn harness_lanes() -> Value {
    // The harness's own steps have no cases lane.
    serde_json::json!({
        "rust": [
            "rust-test", "rust-fmt", "rust-clippy", "size"
        ],
        "docs": ["docs", "markup", "terms", "claims", "private-names", "translations", "template-ledger", "issue-refs", "help-comments", "comment-language", "commands-doc", "command-forms", "doctor-doc"],
        "doctor": ["doctor"],
        "lint": ["lint", "ts-syntax", "ts-unit"]
    })
}

fn run(repo: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(bin());
    command
        .arg("check")
        .args(args)
        .current_dir(repo)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", repo);
    command.stdin(Stdio::null()).output().unwrap()
}

fn json(done: &Output) -> Value {
    serde_json::from_slice(&done.stdout)
        .unwrap_or_else(|err| panic!("cannot read JSON ({err}): {}{}", text(&done.stdout), text(&done.stderr)))
}

fn plan_ids(done: &Output) -> Vec<String> {
    let plan = json(done);
    let mut ids: Vec<String> = plan["lanes"].as_object().map_or_default(|lanes| {
        lanes
            .values()
            .flat_map(|ids| {
                ids.as_array()
                    .unwrap()
                    .iter()
                    .map(|id| id.as_str().unwrap().to_string())
            })
            .collect()
    });
    ids.sort();
    ids
}

#[test]
fn lanes_fail_fast_and_settings() {
    let scratch = Scratch::new("checks-lanes");
    // All pass.
    let repo = fixture(&scratch, "ok", STEPS_OK);
    assert_eq!(run(&repo, &[]).status.code(), Some(0));
    // If one fails in a lane, the following steps are not started. Other lanes run.
    let repo = fixture(&scratch, "ff", STEPS_FAIL_FAST);
    let done = run(&repo, &["pre-commit", "--json"]);
    assert_eq!(done.status.code(), Some(1));
    let rows = json(&done);
    let row = |id: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(
        row("second")["skipped"],
        true,
        "the later step in the same lane is not skipped"
    );
    assert_eq!(row("other")["ok"], true, "the other lane stopped too");
    assert_eq!(row("first")["exit"], 1);
    // The line for people, and the heading of the output of the failed step.
    let done = run(&repo, &[]);
    let out = text(&done.stdout);
    assert!(
        out.contains("✗ one/first  ")
            && out.contains("— one/second  0.0s")
            && out.contains("\n--- first (false) ---\n"),
        "{out}"
    );
    // With enabled = false, nothing runs.
    let repo = fixture(&scratch, "off", STEPS_DISABLED);
    let done = run(&repo, &[]);
    assert_eq!(
        (done.status.code(), text(&done.stdout)),
        (
            Some(0),
            "[git.pre_commit] enabled = false なので、チェックを実行しない\n".to_string()
        )
    );
    // If steps is empty, the steps of the settings do not run. Only the wiring JSON step that the runner holds itself
    // runs.
    let repo = fixture(&scratch, "empty", STEPS_EMPTY);
    let done = run(&repo, &[]);
    let out = text(&done.stdout);
    assert!(
        done.status.success() && out.contains("steps が空") && out.contains("wiring-json"),
        "{out}"
    );
    assert!(
        !repo.join("log/test").exists(),
        "recorded a duration although the step did not run"
    );
    // A malformed step is dropped and the rest run.
    let repo = fixture(&scratch, "broken", STEPS_BROKEN);
    let done = run(&repo, &[]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(
        text(&done.stderr),
        "id か cmd が無いステップは実行しない: {'id': 'a'}\n"
    );
    // When a step runs, its elapsed time is recorded.
    let log = fs::read_to_string(repo.join("log/test/times-pre-commit.jsonl")).unwrap();
    assert!(
        log.contains("\"mode\": \"pre-commit\", \"step\": \"b\", \"lane\": \"default\""),
        "{log}"
    );
}

#[test]
fn plan_forms() {
    let scratch = Scratch::new("checks-plan");
    let repo = fixture(&scratch, "plan", STEPS_FAIL_FAST);
    let done = run(&repo, &["pre-commit", "--plan", "--json"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(
        text(&done.stdout),
        "{\n  \"mode\": \"pre-commit\",\n  \"fixed\": [\n    \"wiring-json\",\n    \"key-check\"\n  ],\n  \"lanes\": {\n    \"one\": [\n      \"first\",\n      \"second\"\n    ],\n    \"two\": [\n      \"other\"\n    ]\n  }\n}\n"
    );
    // The form without --json is the repr of a Python dict.
    assert_eq!(
        text(&run(&repo, &["--plan"]).stdout),
        "{'mode': 'pre-commit', 'fixed': ['wiring-json', 'key-check'], 'lanes': {'one': ['first', 'second'], 'two': ['other']}}\n"
    );
    let repo = fixture(&scratch, "plan-empty", STEPS_EMPTY);
    assert_eq!(
        text(&run(&repo, &["--plan"]).stdout),
        "[git.pre_commit] steps が空なので、固定のステップ以外に実行するステップは無い\n"
    );
}

// A change to documents alone that narrows the steps to none says so, and does not say that steps is empty (the form
// with steps empty keeps its sentence, even when only documents are staged). The exit code and the narrowing do not change.
#[test]
fn no_steps_after_narrowing_is_told_apart_from_empty_steps() {
    let scratch = Scratch::new("checks-narrowed");
    let narrowed =
        "commit するのが文書だけで、docs_only = true のステップが無いので、固定のステップ以外に実行するステップは無い";
    let empty = "[git.pre_commit] steps が空なので、固定のステップ以外に実行するステップは無い";
    let steps_all_heavy = "[git.pre_commit]\nenabled = true\nsteps = [\n  { id = \"a\", cmd = \"true\", lane = \"one\" },\n  { id = \"b\", cmd = \"true\", lane = \"two\" },\n  { id = \"c\", cmd = \"true\", lane = \"two\" },\n]\n";
    // Falls: steps is not empty, but none carries docs_only and only a document is staged.
    let repo = fixture(&scratch, "heavy", steps_all_heavy);
    write(&repo, "README.md", "# 見出し\n");
    git_unchecked(&repo, &["add", "--", "README.md"]);
    let done = run(&repo, &["pre-commit"]);
    let out = text(&done.stdout);
    assert!(done.status.success(), "{out}");
    assert!(out.contains(narrowed) && !out.contains("steps が空"), "{out}");
    assert!(out.contains("wiring-json"), "{out}");
    let done = run(&repo, &["pre-commit", "--plan"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(text(&done.stdout), format!("{narrowed}\n"));
    let done = run(&repo, &["pre-commit", "--plan", "--json"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(text(&done.stdout), format!("{narrowed}\n"));
    let done = run(&repo, &["pre-commit", "--json"]);
    assert_eq!(done.status.code(), Some(0));
    assert!(text(&done.stderr).contains(narrowed) && !text(&done.stderr).contains("steps が空"));
    // Does not fall: with steps empty, the same staged document keeps the sentence for the empty steps.
    let repo = fixture(&scratch, "empty-docs", STEPS_EMPTY);
    write(&repo, "README.md", "# 見出し\n");
    git_unchecked(&repo, &["add", "--", "README.md"]);
    let out = text(&run(&repo, &["pre-commit"]).stdout);
    assert!(out.contains(empty) && !out.contains(narrowed), "{out}");
    assert_eq!(
        text(&run(&repo, &["pre-commit", "--plan"]).stdout),
        format!("{empty}\n")
    );
    // Does not fall: a change that is not documents alone does not narrow, so all the steps run.
    let repo = fixture(&scratch, "heavy-code", steps_all_heavy);
    write(&repo, "main.rs", "fn main() {}\n");
    git_unchecked(&repo, &["add", "--", "main.rs"]);
    let out = text(&run(&repo, &["pre-commit"]).stdout);
    assert!(
        !out.contains(narrowed) && !out.contains("steps が空") && out.contains("one/a"),
        "{out}"
    );
    // Does not fall: a docs_only step is left, so the narrowing leaves a check to run.
    let repo = fixture(&scratch, "docs-heavy", STEPS_DOCS_HEAVY);
    write(&repo, "README.md", "# 見出し\n");
    git_unchecked(&repo, &["add", "--", "README.md"]);
    let out = text(&run(&repo, &["pre-commit"]).stdout);
    assert!(
        !out.contains(narrowed) && !out.contains("steps が空") && out.contains("a/docs"),
        "{out}"
    );
}

#[test]
fn harness_mode_plans_from_the_rust_table() {
    let scratch = Scratch::new("checks-harness");
    // --harness runs code steps, not the settings (the settings cannot turn it off, and the settings' steps are not
    // mixed in). The list is held by a Rust table, so a plan can be built even on a clone in the harness form that has
    // no development environment (.venv).
    let repo = fixture(&scratch, "harness", STEPS_DISABLED);
    write(&repo, common::HARNESS_MARKER, HARNESS_CARGO);
    assert!(!repo.join(".venv").exists());
    let done = run(&repo, &["--harness", "--plan", "--json"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let plan = json(&done);
    assert_eq!(
        (&plan["mode"], &plan["lanes"]),
        (&Value::from("harness"), &harness_lanes())
    );
    // The order of lanes is the order in which the steps first appear in the table (the order of the dict in the form
    // without --json is the same).
    let out = text(&run(&repo, &["--harness", "--plan"]).stdout);
    let at = |lane: &str| {
        out.find(&format!("'{lane}': ["))
            .unwrap_or_else(|| panic!("{lane} is missing: {out}"))
    };
    assert!(
        at("rust") < at("docs") && at("docs") < at("doctor") && at("doctor") < at("lint"),
        "{out}"
    );
    // For a change to documents alone, it narrows to only the docs_only steps (the 6 steps of the docs lane).
    write(&repo, "doc.md", "# 見出し\n");
    git_unchecked(&repo, &["add", "--", "doc.md"]);
    let done = run(&repo, &["--harness", "--plan", "--json"]);
    assert_eq!(
        json(&done)["lanes"],
        serde_json::json!({"docs": ["docs", "markup", "terms", "claims", "private-names", "translations", "template-ledger", "issue-refs", "help-comments", "comment-language", "commands-doc", "command-forms", "doctor-doc"]})
    );
    // The paired side: if a change that is not a document is mixed in, it returns to all steps.
    write(&repo, "main.rs", "fn main() {}\n");
    git_unchecked(&repo, &["add", "--", "main.rs"]);
    assert_eq!(
        json(&run(&repo, &["--harness", "--plan", "--json"]))["lanes"],
        harness_lanes()
    );
    // The hook runs the harness's self-check on a clone without a version pin file, and pre-commit on a clone with one.
    let repo = fixture(&scratch, "hook-harness", STEPS_FAIL_FAST);
    assert_eq!(json(&run(&repo, &["hook", "--plan", "--json"]))["mode"], "harness");
    let repo = fixture(&scratch, "hook-pinned", STEPS_FAIL_FAST);
    write(&repo, PIN, "delivered = []\n");
    let done = run(&repo, &["hook", "--plan", "--json"]);
    assert_eq!(json(&done)["mode"], "pre-commit");
    assert_eq!(plan_ids(&done), vec!["first", "other", "second"]);
    // An explicit --harness (and the positional argument harness too) outputs one line and exits 2 on a derived
    // repository's clone.
    for how in [
        &["--harness", "--plan", "--json"][..],
        &["harness", "--plan", "--json"][..],
    ] {
        let done = run(&repo, how);
        assert_eq!(done.status.code(), Some(2), "{how:?}");
        assert!(text(&done.stderr).contains("ハーネスのリポジトリ") && text(&done.stdout).is_empty());
    }
    // Even if a version pin file exists, if the crate's name is harness, it runs as the harness repository.
    let repo = fixture(&scratch, "harness-pinned-declared", STEPS_FAIL_FAST);
    write(&repo, PIN, "delivered = []\n");
    write(&repo, common::HARNESS_MARKER, HARNESS_CARGO);
    let done = run(&repo, &["--harness", "--plan", "--json"]);
    assert_eq!((done.status.code(), &json(&done)["lanes"]), (Some(0), &harness_lanes()));
}

/// A temporary clone that calls the runner from a hook (it has finished the first commit). `hook` is what follows the
/// exec in the body of .git/hooks/pre-commit.
fn commit_fixture(scratch: &Scratch, name: &str, toml: &str, hook: &str) -> PathBuf {
    let repo = fixture(scratch, name, toml);
    write(&repo, "doc.md", "# 見出し\n\n初回。\n");
    git_unchecked(&repo, &["add", "doc.md"]);
    git_unchecked(&repo, &["commit", "-q", "-m", "init", "--", "doc.md"]);
    write_exec(
        &repo.join(".git/hooks/pre-commit"),
        &format!("#!/bin/sh\nexec {hook}\n"),
    );
    repo
}

fn check_hook(args: &str) -> String {
    format!("'{}' check {args}", bin().display())
}

fn commit(repo: &Path, paths: &[&str], new: bool) -> (bool, String) {
    if new {
        let mut args = vec!["add", "--"];
        args.extend_from_slice(paths);
        git_unchecked(repo, &args);
    }
    let mut args = vec!["commit", "-q", "-m", "x", "--"];
    args.extend_from_slice(paths);
    let done = git_unchecked(repo, &args);
    (
        done.status.success(),
        format!("{}{}", text(&done.stdout), text(&done.stderr)),
    )
}

/// The location of a fake git that records the arguments and the `GIT_*` environment variables on every call and then
/// passes them to the real git (`<scratch>/fakebin`). The record is appended to `<scratch>/git.log` for each call in
/// the form of `ARGS <args>`, the `GIT_*` lines, and `END`.
fn recording_git(scratch: &Scratch) -> (PathBuf, PathBuf) {
    let real = std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("git"))
                .find(|path| path.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("/usr/bin/git"));
    let dir = scratch.path.join("fakebin");
    let log = scratch.path.join("git.log");
    common::fake_bin(
        &dir,
        "git",
        &format!(
            "{{ printf 'ARGS %s\\n' \"$*\"; env | grep '^GIT_'; printf 'END\\n'; }} >> '{}'\nexec '{}' \"$@\"",
            log.display(),
            real.display()
        ),
    );
    (dir, log)
}

/// Of the recorded git calls, the `GIT_*` lines (per call) of those whose arguments start with `args`.
fn git_calls(log: &Path, args: &str) -> Vec<Vec<String>> {
    let text = fs::read_to_string(log).unwrap_or_default();
    text.split("END\n")
        .filter_map(|block| {
            let mut lines = block.lines();
            let head = lines.next()?.strip_prefix("ARGS ")?;
            head.starts_with(args).then(|| {
                lines
                    .filter(|line| line.starts_with("GIT_"))
                    .map(str::to_string)
                    .collect()
            })
        })
        .collect()
}

#[test]
fn harness_steps_run_this_executable_and_see_the_work_tree_without_git_env() {
    // The harness's own steps look at the contents of the working tree in an environment with GIT_* dropped (the
    // form of the docs step). The GIT_INDEX_FILE that git passed to the hook does not reach it. It is a commit
    // of documents only, so only the docs lane (docs, markup, terms, claims, private-names, translations, template-ledger, issue-refs, help-comments, comment-language, commands-doc, command-forms, doctor-doc) runs.
    // The docs, markup, terms and claims steps launch subcommands of this executable.
    let exe = bin().canonicalize().unwrap().display().to_string();
    for (body, should_pass) in [
        ("# 見出し\n\n[x](./missing.md)\n", false),
        ("# 見出し\n\n普通の話。\n", true),
    ] {
        let scratch = Scratch::new("checks-work-tree");
        let (fakebin, log) = recording_git(&scratch);
        let out = scratch.path.join("out.json");
        let hook = format!(
            "env \"PATH={}:$PATH\" {} > '{}'",
            fakebin.display(),
            check_hook("hook --json"),
            out.display()
        );
        let repo = commit_fixture(&scratch, "harness", STEPS_EMPTY, &hook);
        // The table of contents that the document check reads (not tracked. Only doc.md goes into the commit).
        write(&repo, "AGENTS.md", "# 目次\n");
        fs::write(repo.join("doc.md"), body).unwrap();
        // Do not git add (the content goes only into the temporary index. If added first, even a broken form passes).
        let (passed, output) = commit(&repo, &["doc.md"], false);
        assert_eq!(passed, should_pass, "{output}");
        let rows: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
        let row = |id: &str| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == id)
                .cloned()
                .unwrap_or_else(|| panic!("no step {id}: {rows}"))
        };
        let ids: Vec<&str> = rows
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row["id"].as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "wiring-json",
                "key-check",
                "docs",
                "markup",
                "terms",
                "claims",
                "private-names",
                "translations",
                "template-ledger",
                "issue-refs",
                "help-comments",
                "comment-language",
                "commands-doc",
                "command-forms",
                "doctor-doc"
            ]
        );
        // The translation check and the check of the template ledger and the seed links launch this
        // executable's development subcommands only on a clone that has the crate (on this clone, which has no crate,
        // they pass without launching). They do not launch on a run where the previous step of the same lane (docs)
        // failed.
        let field = if should_pass { "ok" } else { "skipped" };
        for (id, args) in [
            ("translations", "translations --check"),
            ("template-ledger", "template-ledger --check"),
            ("issue-refs", "issue-refs"),
            ("help-comments", "help-comments"),
            ("comment-language", "comment-language"),
            ("commands-doc", "commands-doc"),
            ("command-forms", "command-forms"),
            ("doctor-doc", "doctor-doc"),
        ] {
            let found = row(id);
            let cmd = found["cmd"].as_str().unwrap_or("");
            assert!(cmd.contains(&exe) && cmd.ends_with(&format!(" {args}")), "{found}");
            assert_eq!(found[field], true, "{found}");
        }
        for id in ["docs", "markup", "claims"] {
            let found = row(id);
            let cmd = found["cmd"].as_str().unwrap_or("");
            assert!(
                cmd.contains(&exe) && cmd.ends_with(&format!(" {id}")) && !cmd.contains("python"),
                "{found}"
            );
        }
        // The docs step reads the broken link that is only in the work tree and the temporary index.
        assert_eq!(row("docs")["ok"], should_pass, "{}", row("docs"));
        // GIT_* does not reach the git with which the docs step lists the documents.
        let listing = git_calls(&log, "-c core.quotePath=false ls-files -z -- *.md");
        assert!(!listing.is_empty(), "{}", fs::read_to_string(&log).unwrap_or_default());
        assert!(
            listing.iter().all(Vec::is_empty),
            "GIT_* reached a harness step: {listing:?}"
        );
        // The paired side: with the same record, GIT_INDEX_FILE that the hook passed reaches the git with which the
        // runner itself reads the changes that go into the commit (the record can pick up GIT_*).
        let staged = git_calls(&log, "diff --cached");
        assert!(
            staged
                .iter()
                .any(|lines| lines.iter().any(|line| line.starts_with("GIT_INDEX_FILE="))),
            "{staged:?}"
        );
    }
}

#[test]
fn derived_steps_get_the_git_env_and_the_plan_reads_the_staged_names() {
    let scratch = Scratch::new("checks-git-env");
    // Derived steps run in the environment that git passed to the hook, and read only the paths of that commit.
    let listed = scratch.path.join("staged.out");
    let steps = format!(
        "[git.pre_commit]\nenabled = true\nsteps = [\n  {{ id = \"staged\", cmd = \"git diff --cached --name-only > '{}'\", lane = \"one\", docs_only = true }},\n]\n",
        listed.display()
    );
    let repo = commit_fixture(&scratch, "derived", &steps, &check_hook("pre-commit"));
    fs::write(repo.join("doc.md"), "# 見出し\n\n直した。\n").unwrap();
    fs::write(repo.join("other.md"), "# 別の変更\n").unwrap();
    git_unchecked(&repo, &["add", "--", "other.md"]);
    let (passed, output) = commit(&repo, &["doc.md"], false);
    assert!(passed, "{output}");
    assert_eq!(
        fs::read_to_string(&listed)
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>(),
        vec!["doc.md"]
    );
    // The plan side also reads the staged files of the temporary index (it tells this from a change to documents alone,
    // and drops the steps that do not carry docs_only).
    let repo = commit_fixture(
        &scratch,
        "staged-plan",
        STEPS_DOCS_HEAVY,
        &check_hook("pre-commit --plan --json > plan.json"),
    );
    fs::write(repo.join("doc.md"), "# 見出し\n\n直した。\n").unwrap();
    let (passed, output) = commit(&repo, &["doc.md"], false);
    assert!(passed, "{output}");
    let plan: Value = serde_json::from_str(&fs::read_to_string(repo.join("plan.json")).unwrap()).unwrap();
    assert_eq!(plan["lanes"], serde_json::json!({"a": ["docs"]}));
}

#[test]
fn steps_do_not_wait_for_an_open_stdin() {
    // A step does not receive standard input. As the pair, first check that the same command launched with a
    // standard input that does not close waits.
    let scratch = Scratch::new("checks-stdin");
    let repo = fixture(
        &scratch,
        "stdin",
        "[git.pre_commit]\nenabled = true\nsteps = [{ id = \"reads-stdin\", cmd = \"cat > /dev/null\", lane = \"one\" }]\n",
    );
    let mut sleeper = Command::new("sleep").arg("600").stdout(Stdio::piped()).spawn().unwrap();
    let pipe = sleeper.stdout.take().unwrap();
    let pipe_fd = std::os::fd::OwnedFd::from(pipe);
    let mut probe = Command::new("sh")
        .args(["-c", "cat > /dev/null"])
        .stdin(Stdio::from(pipe_fd.try_clone().unwrap()))
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        probe.try_wait().unwrap().is_none(),
        "cat that inherited a never-closed standard input ended without waiting (the premise is broken)"
    );
    let _ = probe.kill();
    let _ = probe.wait();
    let mut runner = Command::new(bin())
        .arg("check")
        .current_dir(&repo)
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::from(pipe_fd))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = runner.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > common::EVENT_LIMIT {
            let _ = runner.kill();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    assert!(
        status.is_some_and(|status| status.success()),
        "when the runner is started from a never-closed standard input, the step that reads standard input waits for EOF and never ends"
    );
}

#[test]
fn undecodable_output_is_replaced_not_fatal() {
    // Even if bytes that cannot be read as UTF-8 are mixed into a step's output, it does not stop and returns the
    // step's result. Correct UTF-8 is not changed by even one character.
    let scratch = Scratch::new("checks-bytes");
    let good = "é → ✓ 日本語";
    let repo = fixture(
        &scratch,
        "bytes",
        &format!(
            "[git.pre_commit]\nenabled = true\nsteps = [\n  {{ id = \"bad-bytes\", cmd = \"printf 'head \\\\342A tail\\\\n'; exit 1\", lane = \"one\" }},\n  {{ id = \"good\", cmd = \"printf '%s\\\\n' '{good}'\", lane = \"two\" }},\n]\n"
        ),
    );
    let done = run(&repo, &["--json"]);
    assert_eq!(done.status.code(), Some(1));
    let rows = json(&done);
    let row = |id: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == id)
            .cloned()
            .unwrap()
    };
    assert_eq!(row("bad-bytes")["output"], "head \u{fffd}A tail\n");
    assert_eq!(row("good")["output"], format!("{good}\n"));
    let done = run(&repo, &[]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(1) && out.contains("--- bad-bytes (") && out.contains("tail"),
        "{out}"
    );
}

#[test]
fn staged_names_that_are_not_utf8_do_not_stop_the_plan() {
    // (description, whether to turn off quotepath, names to stage, steps that the plan should have).
    let rows: &[(&str, bool, &[u8], &[&str])] = &[
        (
            "document with a non-UTF-8 name (quotepath=false)",
            true,
            b"bad\xe9.md",
            &["docs"],
        ),
        ("document with an ASCII name", false, b"good.md", &["docs"]),
        (
            "document with a Japanese name (default quoting)",
            false,
            "日本語.md".as_bytes(),
            &["docs"],
        ),
        (
            "code with a non-UTF-8 name (quotepath=false)",
            true,
            b"bad\xe9.py",
            &["docs", "heavy"],
        ),
    ];
    for (label, raw_names, name, want) in rows {
        use std::os::unix::ffi::OsStrExt;

        let scratch = Scratch::new("checks-names");
        let repo = fixture(&scratch, "names", STEPS_DOCS_HEAVY);
        write(&repo, "README.md", "# 見出し\n");
        git_unchecked(&repo, &["add", "--", "README.md"]);
        git_unchecked(&repo, &["commit", "-q", "-m", "init", "--", "README.md"]);
        if *raw_names {
            git_unchecked(&repo, &["config", "core.quotepath", "false"]);
        }
        let os_name = std::ffi::OsStr::from_bytes(name);
        fs::write(repo.join(os_name), "x\n").unwrap();
        Command::new("git")
            .arg("add")
            .arg("--")
            .arg(os_name)
            .current_dir(&repo)
            .output()
            .unwrap();
        let done = run(&repo, &["pre-commit", "--plan", "--json"]);
        assert_eq!(done.status.code(), Some(0), "{label}");
        assert_eq!(
            plan_ids(&done),
            want.iter().map(std::string::ToString::to_string).collect::<Vec<_>>(),
            "{label}"
        );
    }
}

// --- Wiring JSON (steps the runner holds itself) ---------------------------------------------------------

const SETTINGS: &str = ".claude/settings.json";
const CODEX_WIRING: &str = ".agents/hooks.json";
const GOOD_SETTINGS: &str =
    "{\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(ls:*)\",\n      \"Bash(pwd)\"\n    ]\n  }\n}\n";
const HARNESS_WIRING: &str = "src/agents_harness/wiring/claude-settings.json";

fn broken_settings() -> String {
    GOOD_SETTINGS.replace("\"Bash(ls:*)\",", "\"Bash(ls:*)\"")
}

#[test]
fn wiring_json_stops_unreadable_wiring_in_the_commit() {
    let scratch = Scratch::new("checks-wiring");
    // A derived clone (steps is empty). Commit a wiring that can be read the first time.
    let repo = commit_fixture(&scratch, "derived", STEPS_EMPTY, &check_hook("pre-commit"));
    write(&repo, SETTINGS, GOOD_SETTINGS);
    write(&repo, CODEX_WIRING, "{\"hooks\": {}}\n");
    let (passed, output) = commit(&repo, &[SETTINGS, CODEX_WIRING], true);
    assert!(passed, "a commit with readable wiring was stopped: {output}");
    // A settings.json missing a comma stops, and the file, line, column and impact are shown (the line and column are the same
    // as Python's json gives; the reason is in the display language).
    write(&repo, SETTINGS, &broken_settings());
    let (passed, output) = commit(&repo, &[SETTINGS], false);
    assert!(!passed);
    assert!(
        output.contains(".claude/settings.json が JSON として正しくない（5 行 7 列: 区切りの , が要る）")
            && output.contains("guard")
            && output.contains("permissions"),
        "{output}"
    );
    // If the broken version exists only in the working tree and a different path is committed, it passes.
    write(&repo, "doc.md", "# 見出し\n\n別の変更。\n");
    let (passed, output) = commit(&repo, &["doc.md"], false);
    assert!(
        passed,
        "stopped on broken wiring that is not part of the commit: {output}"
    );
    // It passes after the fix.
    write(&repo, SETTINGS, &GOOD_SETTINGS.replace("Bash(pwd)", "Bash(date)"));
    let (passed, output) = commit(&repo, &[SETTINGS], false);
    assert!(passed, "{output}");
    // The Codex wiring is the same. The impact message is Codex's. A wiring whose top level is not an object also
    // stops.
    write(&repo, CODEX_WIRING, "{\"hooks\": {}\n");
    let (passed, output) = commit(&repo, &[CODEX_WIRING], false);
    assert!(!passed && output.contains("Codex"), "{output}");
    write(&repo, CODEX_WIRING, "[]\n");
    let (passed, output) = commit(&repo, &[CODEX_WIRING], false);
    assert!(
        !passed && output.contains(".agents/hooks.json の最上位が JSON のオブジェクトでない"),
        "{output}"
    );
    // A wiring that is not UTF-8 stops with a message that says where, without the text of Python's UnicodeDecodeError.
    fs::write(repo.join(CODEX_WIRING), b"{\"a\": \"\xff\"}\n").unwrap();
    let (passed, output) = commit(&repo, &[CODEX_WIRING], false);
    assert!(
        !passed && output.contains("UTF-8 として読めない（先頭から 7 バイトの位置の 0xff が不正）"),
        "{output}"
    );

    // It does not run on a clone with enabled = false.
    let repo = commit_fixture(&scratch, "disabled", STEPS_DISABLED, &check_hook("pre-commit"));
    write(&repo, SETTINGS, &broken_settings());
    let (passed, output) = commit(&repo, &[SETTINGS], true);
    assert!(
        passed,
        "the wiring JSON step ran in a clone with enabled = false: {output}"
    );

    // In the harness repository's form, it also reads the wiring inside the package (wiring/). The impact is on the
    // sync side.
    let repo = commit_fixture(&scratch, "harness", STEPS_EMPTY, &check_hook("pre-commit"));
    write(&repo, common::HARNESS_MARKER, HARNESS_CARGO);
    write(&repo, HARNESS_WIRING, GOOD_SETTINGS);
    let (passed, output) = commit(&repo, &[common::HARNESS_MARKER, HARNESS_WIRING], true);
    assert!(passed, "{output}");
    write(&repo, HARNESS_WIRING, &broken_settings());
    let (passed, output) = commit(&repo, &[HARNESS_WIRING], false);
    assert!(!passed && output.contains("sync"), "{output}");
    // The paired side. On a derived clone, the wiring/ location is not wiring (only the delivery destination is read).
    let repo = commit_fixture(&scratch, "derived-wiring", STEPS_EMPTY, &check_hook("pre-commit"));
    write(&repo, HARNESS_WIRING, &broken_settings());
    let (passed, output) = commit(&repo, &[HARNESS_WIRING], true);
    assert!(
        passed,
        "read the wiring/ directory as wiring in a derived clone: {output}"
    );
}

#[test]
fn json_output_has_python_shape() {
    let scratch = Scratch::new("checks-json");
    let repo = fixture(&scratch, "json", STEPS_FAIL_FAST);
    let done = run(&repo, &["--json"]);
    let out = text(&done.stdout);
    // The order of fields and the indentation are the same as Python's json.dump (indent=2, ensure_ascii=False).
    assert!(out.starts_with("[\n  {\n    \"id\": \"wiring-json\",\n    \"lane\": \"fixed\",\n    \"cmd\": \"固定のステップ（設定の JSON の確認）\",\n    \"ok\": true,\n    \"exit\": 0,\n    \"wall\": "), "{out}");
    assert!(out.contains("\"note\": \"commit に入る設定の JSON が無い\""), "{out}");
    assert!(out.contains("    \"id\": \"second\",\n    \"cmd\": \"true\",\n    \"lane\": \"one\",\n    \"docs_only\": false,\n    \"git_env\": true,\n    \"ok\": false,\n    \"exit\": null,\n    \"wall\": 0.0,\n    \"output\": \"\",\n    \"skipped\": true\n"), "{out}");
    let _ = std::io::stdout().flush();
}

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

#[test]
fn progress_lines_are_the_lines_of_the_result_and_are_not_repeated_at_the_end() {
    let scratch = Scratch::new("checks-progress");
    let repo = fixture(&scratch, "progress", STEPS_FAIL_FAST);
    let done = run(&repo, &[]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(1), "{out}");
    assert_eq!(text(&done.stderr), "", "progress goes to standard output");
    // The plan comes first, then the wiring stage, and a started stage is shown with ▶.
    assert!(
        out.starts_with("実行計画: pre-commit（レーン 2 本、並行して実行するのは 2 本まで）\n  fixed: wiring-json → key-check\n  one: first → second\n  two: other\n▶ fixed/wiring-json\n✓ fixed/wiring-json  "),
        "{out}"
    );
    assert!(out.contains("▶ one/first\n") && out.contains("▶ two/other\n"), "{out}");
    // A stage that was not started has no ▶ line, only the — line.
    assert_eq!(count(&out, "▶ one/second"), 0, "{out}");
    // Each result line appears exactly once (the end line is the line of the result).
    for line in [
        "✗ one/first  ",
        "— one/second  0.0s",
        "✓ two/other  ",
        "✓ fixed/wiring-json  ",
    ] {
        assert_eq!(count(&out, line), 1, "{line} does not appear exactly once: {out}");
    }
    // The output of the failed stage comes last, as before.
    let chunk = out.find("\n--- first (false) ---\n").expect(&out);
    assert!(
        chunk > out.rfind("✓ two/other  ").unwrap() && chunk > out.rfind("— one/second").unwrap(),
        "{out}"
    );
}

#[test]
fn q_prints_only_the_lines_of_the_result_and_the_output_of_the_failed_stages() {
    let scratch = Scratch::new("checks-quiet");
    let repo = fixture(&scratch, "quiet", STEPS_FAIL_FAST);
    for args in [&["-q"][..], &["--quiet"][..], &["pre-commit", "-q"][..]] {
        let done = run(&repo, args);
        let out = text(&done.stdout);
        assert_eq!(done.status.code(), Some(1), "{args:?}: {out}");
        assert_eq!(text(&done.stderr), "", "{args:?}");
        assert!(!out.contains('▶') && !out.contains("計画"), "{args:?}: {out}");
        let expected = [
            "✓ fixed/wiring-json  ",
            "✗ one/first  ",
            "— one/second  0.0s",
            "✓ two/other  ",
        ];
        let mut at = 0;
        for line in expected {
            let found = out[at..]
                .find(line)
                .unwrap_or_else(|| panic!("{args:?}: {line} does not appear in the expected order: {out}"));
            assert_eq!(count(&out, line), 1, "{args:?}: {line}");
            at += found;
        }
        assert!(out.contains("\n--- first (false) ---\n"), "{args:?}: {out}");
    }
}

#[test]
fn a_passed_stage_shows_its_notice_lines_and_nothing_else_of_its_output() {
    // Failing example: a stage that passed (exit 0) and printed a `— ` line is shown with the line, in the form
    // `— <lane>/<id>: <text>`, after the lines of the result and also with `-q`; its other output is not shown. A stage that has
    // the line and failed shows the whole output as before (no separate notice line).
    let toml = "[git.pre_commit]\nenabled = true\nsteps = [\n  { id = \"tool\", cmd = \"echo noise; echo '— rust: 道具が無い'\", lane = \"one\" },\n  { id = \"quiet\", cmd = \"echo '· rust: 判定しない'; echo noise\", lane = \"two\" },\n  { id = \"bad\", cmd = \"echo '— 落ちる前の知らせ'; exit 1\", lane = \"three\" },\n]\n";
    let scratch = Scratch::new("checks-notices");
    let repo = fixture(&scratch, "notices", toml);
    for args in [&[][..], &["-q"][..]] {
        let done = run(&repo, args);
        let out = text(&done.stdout);
        assert_eq!(done.status.code(), Some(1), "{args:?}: {out}");
        assert_eq!(count(&out, "— one/tool: rust: 道具が無い\n"), 1, "{args:?}: {out}");
        assert!(
            out.find("✓ two/quiet").unwrap() < out.find("— one/tool: ").unwrap(),
            "{args:?}: {out}"
        );
        // The passing example: the other output and the `· ` line of a passed stage are not shown, and the failed stage's
        // line is in its output block only.
        assert_eq!(count(&out, "noise"), 0, "{args:?}: {out}");
        assert_eq!(count(&out, "判定しない"), 0, "{args:?}: {out}");
        assert_eq!(count(&out, "— three/bad"), 0, "{args:?}: {out}");
        assert_eq!(count(&out, "\n— 落ちる前の知らせ\n"), 1, "{args:?}: {out}");
    }
    // --json keeps the notice out of the result (the rows hold the output as before, and no line is added to standard output).
    let done = run(&repo, &["pre-commit", "--json"]);
    let out = text(&done.stdout);
    assert!(!out.contains("— one/tool: "), "{out}");
}

#[test]
fn json_keeps_standard_output_to_the_results_and_sends_the_progress_to_standard_error() {
    let scratch = Scratch::new("checks-json-progress");
    let repo = fixture(&scratch, "json-progress", STEPS_FAIL_FAST);
    let done = run(&repo, &["--json"]);
    assert_eq!(done.status.code(), Some(1));
    // Standard output is only the JSON of the results (it can be read as it is).
    assert_eq!(json(&done).as_array().map(Vec::len), Some(5));
    let err = text(&done.stderr);
    assert!(
        err.starts_with("実行計画: pre-commit（レーン 2 本、並行して実行するのは 2 本まで）\n"),
        "{err}"
    );
    assert!(err.contains("▶ one/first\n") && err.contains("✗ one/first  "), "{err}");
    // With -q, nothing is printed to standard error either.
    let done = run(&repo, &["--json", "-q"]);
    assert_eq!(json(&done).as_array().map(Vec::len), Some(5));
    assert_eq!(text(&done.stderr), "");
}

#[test]
fn a_stage_is_shown_as_started_while_it_is_still_running() {
    use std::io::{BufRead, BufReader};
    let scratch = Scratch::new("checks-live");
    let repo = fixture(
        &scratch,
        "live",
        "[git.pre_commit]\nenabled = true\nsteps = [{ id = \"slow\", cmd = \"while [ ! -e gate ]; do sleep 0.05; done\", lane = \"x\" }]\n",
    );
    let mut runner = Command::new(bin())
        .arg("check")
        .current_dir(&repo)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(runner.stdout.take().unwrap()).lines();
    let started = Instant::now();
    let mut seen = Vec::new();
    let start_seen_at = loop {
        let line = lines.next().expect("the output closed before the start line").unwrap();
        let found = line == "▶ x/slow";
        seen.push(line);
        if found {
            break started.elapsed();
        }
    };
    // The step waits for the file `gate`, so it cannot have ended before the test writes it.
    assert!(
        runner.try_wait().unwrap().is_none(),
        "the start line is not printed before the step ends ({start_seen_at:?}): {seen:?}"
    );
    fs::write(repo.join("gate"), "").unwrap();
    let rest: Vec<String> = lines.map(Result::unwrap).collect();
    assert!(rest.iter().any(|line| line.starts_with("✓ x/slow  ")), "{rest:?}");
    assert!(runner.wait().unwrap().success());
}

/// `check` on a pseudo terminal of 30 rows and 100 columns, made with `script`.
fn on_terminal(repo: &Path, args: &str) -> Command {
    let mut command = Command::new("script");
    command
        .args([
            "-qec",
            &format!("stty rows 30 cols 100; {} check {args}", bin().display()),
            "/dev/null",
        ])
        .current_dir(repo)
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", repo)
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .stdin(Stdio::null());
    command
}

/// Whether `script`, called as `on_terminal` calls it, gives its command a terminal as standard output.
fn script_gives_a_terminal() -> bool {
    Command::new("script")
        .args(["-qec", "test -t 1 && echo a-terminal", "/dev/null"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|done| text(&done.stdout).contains("a-terminal"))
}

/// The output of `check` on the terminal. None where `script` cannot be started.
fn run_on_terminal(repo: &Path, args: &str) -> Option<String> {
    let done = on_terminal(repo, args).output().ok()?;
    Some(text(&done.stdout))
}

/// Like `run_on_terminal`, but writes the file `gate` in the clone, which a step waits for, once the region has been redrawn
/// while no stage started or ended (`redrawn`). The second value is whether that was seen. Without it the step gives up by
/// itself and the run ends.
fn run_on_terminal_until_redrawn(repo: &Path) -> Option<(String, bool)> {
    let mut child = on_terminal(repo, "").stdout(Stdio::piped()).spawn().ok()?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let (mut seen, mut chunk, mut opened) = (Vec::new(), [0; 4096], false);
    loop {
        let read = stdout.read(&mut chunk).expect("cannot read the terminal");
        if read == 0 {
            break;
        }
        seen.extend_from_slice(&chunk[..read]);
        if !opened && redrawn(&String::from_utf8_lossy(&seen)) {
            fs::write(repo.join("gate"), "").unwrap();
            opened = true;
        }
    }
    child.wait().unwrap();
    Some((String::from_utf8_lossy(&seen).into_owned(), opened))
}

/// Whether some frame of the two-row region was drawn again with nothing but the times changed while `slow` was running: the
/// erase followed directly by the rows (no fixed line between), with the rows of the frame before it. The start of a stage
/// changes a row, and the end of a stage writes a fixed line, so only the periodic redraw gives this.
fn redrawn(screen: &str) -> bool {
    let without_time = |row: &str| {
        row.split("  ")
            .filter(|part| !(part.starts_with(|c: char| c.is_ascii_digit()) && part.ends_with('s')))
            .collect::<Vec<_>>()
            .join("  ")
    };
    let frames: Vec<(bool, Vec<String>)> = screen
        .split("\r\x1b[J")
        .skip(1)
        .filter_map(|after| {
            let rows: Vec<String> = after
                .split_inclusive("\r\n")
                .skip_while(|line| !line.starts_with("\r\x1b[2K"))
                .take_while(|line| line.starts_with("\r\x1b[2K") && line.ends_with("\r\n"))
                .map(without_time)
                .collect();
            (rows.len() == 2).then(|| (after.starts_with("\r\x1b[2K"), rows))
        })
        .collect();
    frames.windows(2).any(|pair| {
        let ((_, before), (bare, rows)) = (&pair[0], &pair[1]);
        *bare && before == rows && rows.iter().any(|row| row.contains("▶ slow"))
    })
}

#[test]
fn on_a_terminal_the_region_is_rewritten_and_off_a_terminal_no_escape_sequence_is_written() {
    let scratch = Scratch::new("checks-terminal");
    let steps = |slow: &str| {
        format!(
            "[git.pre_commit]\nenabled = true\nsteps = [\n  {{ id = \"fail\", cmd = \"sleep 1; echo failed-out; exit 1\", lane = \"one\" }},\n  {{ id = \"after\", cmd = \"true\", lane = \"one\" }},\n  {{ id = \"slow\", cmd = \"{slow}\", lane = \"two\" }},\n]\n"
        )
    };
    let repo = fixture(&scratch, "terminal", &steps("sleep 2"));
    // On the terminal, `slow` waits until the test has seen the periodic redraw, however late a loaded machine makes it, and
    // gives up after 600 waits of 0.1 seconds.
    let gated = fixture(
        &scratch,
        "gated",
        &steps("n=0; until [ -e gate ]; do n=$((n+1)); [ $n -lt 600 ] || exit 1; sleep 0.1; done"),
    );
    // The piped run and the -q run share nothing but the clone, in which `check` only appends to the log of the times (this
    // test does not read it), so all three run at the same time.
    let (piped, screen, quiet) = std::thread::scope(|scope| {
        let piped = crate::common::parallel::spawn_named(scope, || text(&run(&repo, &[]).stdout));
        let screen = crate::common::parallel::spawn_named(scope, || run_on_terminal_until_redrawn(&gated));
        let quiet = crate::common::parallel::spawn_named(scope, || run_on_terminal(&repo, "-q"));
        (
            piped.join().expect("the pipe run panicked"),
            screen.join().expect("the terminal run panicked"),
            quiet.join().expect("the -q run panicked"),
        )
    });
    // Off a terminal (a pipe): the lines of the start and the end only, with no escape sequence. This is the passing side of the pair.
    assert!(
        !piped.contains('\x1b') && piped.contains("▶ one/fail\n") && piped.contains("✓ two/slow  "),
        "{piped:?}"
    );
    // On a terminal: the rows of the lanes are rewritten, and the end lines stay above them as fixed lines.
    // Whether `script` gives a terminal is asked of the shell, not read from what the harness drew: a harness that stops
    // drawing on a terminal has to fail here, not turn the checks off.
    if !script_gives_a_terminal() {
        let (what, installed) = (
            "the checks of the terminal path",
            Command::new("script").arg("--version").output().is_ok(),
        );
        if common::not_run::have(&[("script", installed)], what) {
            common::not_run::case("`script` does not give a terminal", what);
        }
        return;
    }
    let (screen, redrawn) = screen.expect("script cannot be started for the check");
    assert!(screen.contains('\x1b'), "no escape sequence on a terminal: {screen:?}");
    // The region is drawn again while no stage starts or ends, so that the time of a running step moves.
    assert!(redrawn, "no periodic redraw while `slow` ran: {screen:?}");
    // The row of a running step is asked for without its seconds: which seconds are drawn depends on when the machine
    // let the redraws happen (`elapsed_text` has its own test).
    for expected in [
        "\x1b[2A\r\x1b[J",
        "\r\x1b[2Kone  ▶ fail  ",
        "\r\x1b[2Ktwo  ▶ slow  ",
        "✗ one/fail  ",
        "\r\x1b[2Kone  ✗ fail  1/2\r\n",
        "\r\x1b[2Ktwo  ✓ 1/1\r\n",
    ] {
        assert!(screen.contains(expected), "{expected:?} is missing: {screen:?}");
    }
    // The start line is not written as a fixed line on a terminal (the row of the lane shows it), and the end line is
    // written once (it is not listed again at the end).
    assert!(
        !screen.contains("▶ one/fail") && screen.matches("✗ one/fail  ").count() == 1,
        "{screen:?}"
    );
    assert!(
        screen.ends_with("\r\n--- fail (sleep 1; echo failed-out; exit 1) ---\r\nfailed-out\r\n"),
        "{screen:?}"
    );
    // -q writes no region on a terminal either.
    let quiet = quiet.unwrap();
    assert!(!quiet.contains('\x1b') && !quiet.contains('▶'), "{quiet:?}");
}

// --- Long output of a stage ---------------------------------------------------------------------------

/// A failed stage that writes its reason to standard output and then many lines to standard error, a failed stage with the
/// streams the other way round, a failed stage with a short output, and a passed stage whose notice line comes before a long
/// output.
const STEPS_LONG: &str = r#"[git.pre_commit]
steps = [
  { id = "unit", lane = "a", cmd = "echo 'REASON: expected 1, got 2'; seq -f 'warning %05g' 1 2000 >&2; exit 1" },
  { id = "other", lane = "b", cmd = "seq -f 'ok %05g' 1 2000; echo 'REASON: on standard error' >&2; exit 1" },
  { id = "short", lane = "c", cmd = "echo out; echo err >&2; exit 1" },
  { id = "chatty", lane = "d", cmd = "echo '— tool: missing'; seq -f 'line %05g' 1 2000" },
]
"#;

/// The file that the marker of an excerpt names.
fn whole_output_file(shown: &str) -> PathBuf {
    let start = shown.find("全文: ").expect(shown) + "全文: ".len();
    let end = start + shown[start..].find(" ……").expect(shown);
    PathBuf::from(&shown[start..end])
}

#[test]
fn a_long_output_says_what_was_left_out_and_keeps_the_whole_of_a_failed_stage() {
    let scratch = Scratch::new("checks-long");
    let repo = fixture(&scratch, "long", STEPS_LONG);
    let done = run(&repo, &["--json"]);
    let rows = json(&done);
    let row = |id: &str| {
        rows.as_array().unwrap().iter().find(|row| row["id"] == id).unwrap()["output"]
            .as_str()
            .unwrap()
            .to_string()
    };
    // Failing examples (the output is cut): the reason is shown whichever stream the noise is on, the marker says how much
    // was left out, and the file it names holds the whole.
    for (id, reason, noise) in [
        ("unit", "REASON: expected 1, got 2", "warning 01000"),
        ("other", "REASON: on standard error", "ok 01000"),
    ] {
        let shown = row(id);
        assert!(shown.contains(reason) && !shown.contains(noise), "{id}: {shown}");
        assert!(shown.contains("行（") && shown.contains("を省略した"), "{id}: {shown}");
        assert!(shown.chars().count() < 6600, "{id}");
        let file = whole_output_file(&shown);
        assert!(file.starts_with(repo.canonicalize().unwrap()), "{}", file.display());
        let kept = fs::read_to_string(&file).unwrap();
        assert!(kept.contains(reason) && kept.contains(noise), "{id}");
    }
    // Passing example: a short output is as it was (standard output, then standard error) and leaves no file.
    assert_eq!(row("short"), "out\nerr\n");
    // A passed stage is cut too, names no file and leaves none.
    assert!(
        row("chatty").contains("成功したステップの全文は保存しない"),
        "{}",
        row("chatty")
    );
    let kept: Vec<String> = fs::read_dir(repo.join("log/test/output"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".log"))
        .collect();
    assert_eq!(kept.len(), 2, "{kept:?}");
    // git does not see the files, although this repository does not ignore log/.
    let status = git_unchecked(&repo, &["status", "--porcelain", "-uall"]);
    assert!(
        !text(&status.stdout).contains("log/test/output"),
        "{}",
        text(&status.stdout)
    );

    // The text form follows the same rule, and the notice line that the cut would drop is still shown.
    let done = run(&repo, &["-q"]);
    let out = text(&done.stdout);
    assert!(out.contains("REASON: expected 1, got 2\nwarning 00001\n"), "{out}");
    assert!(out.contains("— d/chatty: tool: missing\n"), "{out}");
}

#[test]
fn the_whole_output_is_shown_in_ci_and_when_the_file_cannot_be_written() {
    let scratch = Scratch::new("checks-long-whole");
    let repo = fixture(&scratch, "whole", STEPS_LONG);
    let run_with = |key: &str, value: &str| {
        let out = Command::new(bin())
            .args(["check", "-q"])
            .current_dir(&repo)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::LANG_ENV, common::LANG_JA)
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &repo)
            .env(key, value)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        text(&out.stdout)
    };
    let out = run_with("CI", "true");
    assert!(out.contains("warning 01000") && !out.contains("を省略した"), "{out}");
    assert!(!repo.join("log/test/output").exists());
    // Passing example of the CI rule: `CI=false` is not CI.
    assert!(run_with("CI", "false").contains("を省略した"));
    // A file stands where the directory goes: the failed stages show everything.
    fs::remove_dir_all(repo.join("log/test/output")).unwrap();
    fs::write(repo.join("log/test/output"), "").unwrap();
    let out = run_with("CI", "false");
    assert!(out.contains("warning 01000") && out.contains("ok 01000"), "{out}");
    assert!(!out.contains("全文: "), "{out}");
}
