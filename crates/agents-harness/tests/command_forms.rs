//! Decision table for command-forms (→ docs/decisions/docs-checks.md#役割文と-skill-に書いたコマンドの形は--h-の出力と照らし食い違いは-command-forms-が止める).
//!
//! In a temporary directory it builds a stand-in for the harness repository (a git clone that holds the crate's Cargo.toml and
//! role prompts and skills) and launches command-forms of the built binary. It holds failing examples and passing examples in
//! pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ). The reading of the forms is checked by the
//! crate's unit tests (crates/agents-harness/src/devtools/command_forms.rs).

mod common;

use std::path::Path;
use std::process::Output;

use common::subcommand::{expect_exit_with_stderr, harness_repo, non_harness_clone, run_in_real_repo, run_subcommand};
use common::{Scratch, write};

const WORKER: &str = "src/agents_harness/prompts/worker.md";
const SKILL: &str = "src/agents_harness/skills/demo/SKILL.md";
const EN_WORKER: &str = "src/agents_harness/locales/en/prompts/worker.md";

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "command-forms", args)
}

#[test]
fn forms_that_exist_pass() {
    // Passing example: an existing subcommand, verb and flags, the placeholders, a value after a flag, and a name in prose that
    // is not inside backticks.
    let scratch = Scratch::new("command-forms-pass");
    let root = harness_repo(
        &scratch,
        &[(
            WORKER,
            "`harness tasks report <Issue 番号> --summary \"…\"` と `harness message send --to organizer --body-file <パス>`。\n\
         `harness workers add --agent codex`。harness nosuch は文の中の語。\n",
        )],
    );
    let (out, _) = expect_exit_with_stderr(&run(&root, &[]), 0);
    assert!(out.contains("コマンドの形 3 個"), "{out}");
}

#[test]
fn a_missing_subcommand_verb_or_flag_fails_and_a_renamed_flag_too() {
    // Failing examples: a subcommand that does not exist, a verb that does not exist, a flag that does not exist, and a flag whose
    // name was changed. The report names the file, the line and the form. The same forms in the English translation and in a skill fail too.
    let scratch = Scratch::new("command-forms-fail");
    let root = harness_repo(
        &scratch,
        &[(
            WORKER,
            "a\n`harness nosuch list`\n`harness tasks reprt`\n`harness tasks report --nosuch`\n`harness tasks report --sumary \"…\"`\n",
        )],
    );
    write(&root, SKILL, "`harness tasks report --nosuch`\n");
    write(&root, EN_WORKER, "`harness tasks reprt`\n");
    let (_, err) = expect_exit_with_stderr(&run(&root, &[]), 1);
    for want in [
        "worker.md:2  `harness nosuch list`",
        "worker.md:3  `harness tasks reprt`",
        "worker.md:4  `harness tasks report --nosuch`",
        "worker.md:5  `harness tasks report --sumary \"…\"`",
        "skills/demo/SKILL.md:1",
        "locales/en/prompts/worker.md:1",
    ] {
        assert!(err.contains(want), "{want}: {err}");
    }
}

#[test]
fn usage_errors_and_other_trees_exit_with_2() {
    let scratch = Scratch::new("command-forms-usage");
    let root = harness_repo(&scratch, &[(WORKER, "")]);
    let done = run(&root, &["--bogus"]);
    let (_, err) = expect_exit_with_stderr(&done, 2);
    assert!(err.contains("使い方: command-forms"), "{err}");
    // Not a harness repository (no crate manifest).
    let other = non_harness_clone(&scratch);
    expect_exit_with_stderr(&run(&other, &[]), 2);
}

#[test]
fn the_real_repository_matches() {
    // The real clone passes: every form written in the role prompts and the skills exists in the CLI.
    let scratch = Scratch::new("command-forms-real");
    let done = run_in_real_repo(&scratch, &["command-forms"]);
    let (out, _) = expect_exit_with_stderr(&done, 0);
    assert!(out.contains("コマンドの形"), "{out}");
}
