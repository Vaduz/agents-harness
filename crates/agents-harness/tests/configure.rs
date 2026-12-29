//! Decision table for `harness config`, run on the built binary in a temporary clone: the output, the exit code, and what is written. A
//! failing example is paired with a passing one of the same command (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//! The dialogue itself is driven through a reader in the unit tests of `configure::ask`; here the command is run without a terminal, which
//! is the case the dialogue must refuse.

mod common;

use std::fs;
use std::path::Path;

use common::{Scratch, git_tree, run_isolated, text};

const SETTINGS: &str = ".config/agent-harness.toml";

/// The template the harness places: all lines commented, and `[language]` written.
const TEMPLATE: &str = "# [launch]\n# min_workers = 2\n# max_workers = 4\n\n# [harness]\n# auto_update = true\n\n[language]\nrepository = \"ja\"\n";

fn clone_with(scratch: &Scratch, settings: Option<&str>) -> std::path::PathBuf {
    match settings {
        Some(body) => git_tree(scratch, &[(SETTINGS, body)]),
        None => git_tree(scratch, &[]),
    }
}

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    run_isolated(root, args, &[])
}

fn settings(root: &Path) -> String {
    fs::read_to_string(root.join(SETTINGS)).unwrap()
}

#[test]
fn get_tells_a_written_value_from_the_default() {
    let scratch = Scratch::new("config-get");
    let root = clone_with(&scratch, Some("[launch]\nmax_workers = 6\n"));
    let done = run(&root, &["config", "get", "launch.max_workers"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(text(&done.stdout), "launch.max_workers = 6（設定に書かれた値）\n");
    let done = run(&root, &["config", "get", "launch.min_workers"]);
    assert_eq!(text(&done.stdout), "launch.min_workers = 2（既定値）\n");
    // The failing example: a key that is not one is refused, and the near one is named.
    let done = run(&root, &["config", "get", "launch.max_worker"]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(text(&done.stdout), "");
    assert!(
        text(&done.stderr).contains("launch.max_workers"),
        "{}",
        text(&done.stderr)
    );
}

#[test]
fn set_check_writes_nothing_and_set_changes_only_that_line() {
    let scratch = Scratch::new("config-set");
    let root = clone_with(&scratch, Some(TEMPLATE));
    let done = run(&root, &["config", "set", "launch.max_workers", "6", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(text(&done.stdout).contains('+') && text(&done.stdout).contains("max_workers = 6"));
    assert_eq!(settings(&root), TEMPLATE);
    let done = run(&root, &["config", "set", "launch.max_workers", "6"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let after = settings(&root);
    assert_eq!(
        after,
        "# [launch]\n# min_workers = 2\n# max_workers = 4\n[launch]\nmax_workers = 6\n\n# [harness]\n# auto_update = true\n\n[language]\nrepository = \"ja\"\n"
    );
    // The same value again needs no write.
    let done = run(&root, &["config", "set", "launch.max_workers", "6"]);
    assert_eq!(done.status.code(), Some(0));
    assert!(text(&done.stdout).starts_with("変更なし"), "{}", text(&done.stdout));
    assert_eq!(settings(&root), after);
}

#[test]
fn set_refuses_what_it_cannot_write_and_leaves_the_file() {
    let scratch = Scratch::new("config-refuse");
    let root = clone_with(&scratch, Some(TEMPLATE));
    for args in [
        &["config", "set", "launch.max_worker", "6"][..],
        &["config", "set", "launch.max_workers", "abc"],
        &["config", "set", "launch.max_workers", "0"],
        &["config", "set", "guard.docs", "{ a = 1 }"],
        &["config", "set", "language.repository", "fr"],
    ] {
        let done = run(&root, args);
        assert_eq!(done.status.code(), Some(1), "{args:?}");
        assert_eq!(text(&done.stdout), "", "{args:?}");
        assert!(!text(&done.stderr).is_empty(), "{args:?}");
        assert_eq!(settings(&root), TEMPLATE, "{args:?}");
    }
    let done = run(&root, &["config", "set", "launch.max_workers", "6", "--check"]);
    assert_eq!(done.status.code(), Some(0));
    // A missing settings file stops `set` (the template is placed by init), while `get` answers with the defaults.
    let bare = Scratch::new("config-missing");
    let root = clone_with(&bare, None);
    assert_eq!(
        run(&root, &["config", "set", "launch.max_workers", "6"]).status.code(),
        Some(1)
    );
    assert!(!root.join(SETTINGS).exists());
    let done = run(&root, &["config", "get", "launch.max_workers"]);
    assert_eq!(text(&done.stdout), "launch.max_workers = 4（既定値）\n");
}

#[test]
fn the_dialogue_asks_nothing_without_a_terminal() {
    let scratch = Scratch::new("config-ask");
    let root = clone_with(&scratch, Some(TEMPLATE));
    let done = run(&root, &["config"]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(text(&done.stdout), "");
    assert!(
        text(&done.stderr).contains("標準入力がターミナルでない"),
        "{}",
        text(&done.stderr)
    );
    assert_eq!(settings(&root), TEMPLATE);
    // The same command with a key to read is not a dialogue, and runs without a terminal.
    assert_eq!(
        run(&root, &["config", "get", "launch.max_workers"]).status.code(),
        Some(0)
    );
}

#[test]
fn arguments_that_are_not_understood_stop_with_two() {
    let scratch = Scratch::new("config-args");
    let root = clone_with(&scratch, Some(TEMPLATE));
    for args in [
        &["config", "--bogus-flag"][..],
        &["config", "get"],
        &["config", "set", "launch.max_workers"],
        &["config", "frobnicate"],
    ] {
        let done = run(&root, args);
        assert_eq!(done.status.code(), Some(2), "{args:?}");
        assert_eq!(text(&done.stdout), "", "{args:?}");
    }
    assert_eq!(settings(&root), TEMPLATE);
    let help = run(&root, &["config", "--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(text(&help.stdout).contains("harness config get"));
}

#[test]
fn a_written_key_set_to_its_default_is_written_but_removed_in_a_clone_that_declined_the_settings() {
    // The failing example is the clone whose seed record lists `config` in `declined`; the passing one is the same file without the record.
    let body = "[launch]\nmax_workers = 6\n";
    let plain = Scratch::new("config-default");
    let root = clone_with(&plain, Some(body));
    assert_eq!(
        run(&root, &["config", "set", "launch.max_workers", "4"]).status.code(),
        Some(0)
    );
    assert_eq!(settings(&root), "[launch]\nmax_workers = 4\n");
    let declined = Scratch::new("config-declined");
    let root = clone_with(&declined, Some(body));
    common::write(
        &root,
        ".config/agent-harness-template.toml",
        "version = \"v1.0.0\"\napplied = []\ndeclined = [\"config\"]\n\n[files]\n",
    );
    let done = run(&root, &["config", "set", "launch.max_workers", "4"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(settings(&root), "[launch]\n");
    assert!(text(&done.stdout).contains("行を削除する"), "{}", text(&done.stdout));
}

/// The near keys of an unknown key are joined with the separator of the display language: ja keeps `・`, en prints `, `. The pair keeps the separator from being fixed in one language.
#[test]
fn the_near_keys_are_joined_with_the_separator_of_the_display_language() {
    let scratch = Scratch::new("config-near-lang");
    let root = clone_with(&scratch, None);
    let said = |lang: &str| {
        let done = run_isolated(
            &root,
            &["config", "get", "launch.max_worker"],
            &[(common::LANG_ENV, lang.to_string())],
        );
        assert_eq!(done.status.code(), Some(1));
        text(&done.stderr)
    };
    let (ja, en) = (said("ja"), said("en"));
    assert!(ja.contains("もしかして") && ja.contains('・'), "{ja}");
    assert!(
        en.contains("launch.max_workers") && !en.contains('・') && !en.contains('、'),
        "{en}"
    );
}

/// A missing argument is named with the placeholder of the display language: ja keeps `<節>.<キー>` and `<値>`, and en prints no
/// Japanese. Each case runs in both languages, so that the placeholder of one cannot appear in the other.
#[test]
fn a_missing_argument_is_named_in_the_display_language() {
    let scratch = Scratch::new("config-missing-arg-lang");
    let root = clone_with(&scratch, None);
    let said = |args: &[&str], lang: &str| {
        let done = run_isolated(&root, args, &[(common::LANG_ENV, lang.to_string())]);
        assert_eq!(done.status.code(), Some(2), "{args:?} {lang}");
        text(&done.stderr)
    };
    for (args, ja, en) in [
        (
            &["config", "get"][..],
            "<節>.<キー> が要る",
            "<section>.<key> is required",
        ),
        (&["config", "set"], "<節>.<キー> が要る", "<section>.<key> is required"),
        (
            &["config", "set", "launch.max_workers"],
            "<値> が要る",
            "<value> is required",
        ),
    ] {
        let (in_ja, in_en) = (said(args, "ja"), said(args, "en"));
        assert!(in_ja.contains(ja), "{args:?}: {in_ja}");
        assert!(in_en.contains(en) && in_en.is_ascii(), "{args:?}: {in_en}");
    }
}
