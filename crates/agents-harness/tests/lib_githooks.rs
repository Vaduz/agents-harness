//! Decision table for whether it is safe to point the git hook location (core.hooksPath).
//!
//! A temporary git clone is built and queried through the hidden subcommand `__githooks`. The user's git settings
//! (global and system) are not read.
//! Failing examples (do not write) and passing examples (write; already pointing) are kept in pairs.

mod common;

use std::path::{Path, PathBuf};

use common::{Scratch, git, git_tree, json_of, run_isolated, write};
use serde_json::{Value, json};

const HOOKS_DIR: &str = ".agents/harness/githooks";
const HARNESS_CARGO: &str = "[package]\nname = \"agents-harness\"\n";

fn judge(root: &Path, args: &[&str]) -> Value {
    let mut full = vec!["__githooks"];
    full.extend_from_slice(args);
    let done = run_isolated(root, &full, &[]);
    assert!(done.status.success(), "__githooks {args:?} failed");
    json_of(&done)
}

/// A clone in a derived form with a tracked hook placed.
fn derived(scratch: &Scratch) -> PathBuf {
    git_tree(
        scratch,
        &[(
            ".agents/harness/githooks/pre-commit",
            "#!/bin/sh\nexec \"$(dirname \"$0\")/../bin/bootstrap\" check hook\n",
        )],
    )
}

/// What to do to the clone.
type Setup = fn(&Path);

fn decided(got: &Value) -> (String, String) {
    (
        got["decide"][0].as_str().unwrap().to_string(),
        got["decide"][1].as_str().unwrap().to_string(),
    )
}

#[test]
fn outside_git_and_without_tracked_hook_skip() {
    let scratch = Scratch::new("githooks-nogit");
    let got = judge(&scratch.path, &[]);
    assert_eq!(got["decide"], json!(["skip", "git のリポジトリでない"]));

    let scratch = Scratch::new("githooks-nohook");
    let root = git_tree(&scratch, &[]);
    let got = judge(&root, &[]);
    assert_eq!(
        got["decide"],
        json!(["skip", format!("追跡する hook（{HOOKS_DIR}/pre-commit）が無い")])
    );
    // If it is about to be placed (when sync and init make the plan), go ahead even if it is absent. The sample from
    // git init is not counted.
    assert_eq!(got["decide_expect"], json!(["write", ""]));
}

#[test]
fn write_then_set() {
    let scratch = Scratch::new("githooks-write");
    let root = derived(&scratch);
    assert_eq!(decided(&judge(&root, &[])).0, "write");
    assert_eq!(judge(&root, &["write"]), json!({"wrote": true}));
    let got = judge(&root, &[]);
    assert_eq!(got["current"], json!(HOOKS_DIR));
    assert_eq!(got["decide"], json!(["set", ""]));
    assert_eq!(got["hooks_dir"], json!(HOOKS_DIR));
    assert_eq!(got["entry"], json!(".agents/harness/bin/bootstrap"));
    assert_eq!(
        got["default_hooks_dir"],
        json!(root.join(".git/hooks").display().to_string())
    );
    let steps = got["steps_for"].as_str().unwrap();
    assert!(
        steps.starts_with("書かなかった理由: <理由>。") && steps.contains(".agents/harness/bin/bootstrap check hook"),
        "{steps}"
    );
}

#[test]
fn other_value_provider_and_unreadable_config_skip() {
    // (description, what to do to the clone, expected reason)
    let rows: &[(&str, Setup, &str)] = &[
        (
            "a different value",
            |root| {
                git(root, &["config", "core.hooksPath", "other"]);
            },
            "core.hooksPath が別の値（other）になっている",
        ),
        (
            "a provider is set",
            |root| {
                write(
                    root,
                    ".config/agent-harness.toml",
                    "[git.pre_commit]\nprovider = \"lefthook\"\n",
                );
            },
            "[git.pre_commit] provider に lefthook が書かれている（hook はそのツールが設定する）",
        ),
        (
            "the settings cannot be read",
            |root| write(root, ".config/agent-harness.toml", "[git.pre_commit\n"),
            ".config/agent-harness.toml を読めず、[git.pre_commit] provider が空かどうかを確認できない",
        ),
        (
            "there are other hooks",
            |root| {
                write(root, ".git/hooks/commit-msg", "#!/bin/sh\n");
                write(root, ".git/hooks/pre-commit", "#!/bin/sh\nnpx lint-staged\n");
            },
            ".git/hooks にほかの hook（commit-msg・pre-commit）がある。書くとそれらが動かなくなる",
        ),
        (
            // The bootstrap is matched by the whole path. Even if the end is bin/harness, a hook that launches
            // another file belongs to the user.
            "another hook that is similar only at the end",
            |root| {
                write(
                    root,
                    ".git/hooks/pre-commit",
                    "#!/bin/sh\nexec tools/bin/harness check\n",
                );
            },
            ".git/hooks にほかの hook（pre-commit）がある。書くとそれらが動かなくなる",
        ),
    ];
    for (label, setup, reason) in rows {
        let scratch = Scratch::new("githooks-skip");
        let root = derived(&scratch);
        setup(&root);
        assert_eq!(
            decided(&judge(&root, &[])),
            ("skip".to_string(), reason.to_string()),
            "{label}"
        );
    }
}

#[test]
fn own_pre_commit_and_empty_provider_still_write() {
    // The pair on the passing side. The harness's own pre-commit (which launches the bootstrap), and a provider of none
    // or empty, are safe to write.
    let rows: &[(&str, Setup)] = &[
        ("the pre-commit of the harness itself", |root| {
            write(
                root,
                ".git/hooks/pre-commit",
                "#!/bin/sh\nexec .agents/harness/bin/bootstrap check hook\n",
            );
        }),
        // A pre-commit that launches the previous version's bootstrap path (before the rename of the bootstrap path) is also the
        // harness's own.
        ("the pre-commit of an earlier harness version", |root| {
            write(
                root,
                ".git/hooks/pre-commit",
                "#!/bin/sh\nexec .agents/harness/bin/harness check hook\n",
            );
        }),
        ("a copy of the tracked hook of an earlier version", |root| {
            write(
                root,
                ".git/hooks/pre-commit",
                "#!/bin/sh\nexec \"$(dirname \"$0\")/../bin/harness\" check hook\n",
            );
        }),
        ("provider = none", |root| {
            write(
                root,
                ".config/agent-harness.toml",
                "[git.pre_commit]\nprovider = \"none\"\n",
            );
        }),
        ("provider is empty", |root| {
            write(
                root,
                ".config/agent-harness.toml",
                "[git.pre_commit]\nprovider = \"\"\n",
            );
        }),
    ];
    for (label, setup) in rows {
        let scratch = Scratch::new("githooks-own");
        let root = derived(&scratch);
        setup(&root);
        assert_eq!(
            decided(&judge(&root, &[])),
            ("write".to_string(), String::new()),
            "{label}"
        );
    }
}

#[test]
fn harness_repository_repoints_previous_places() {
    // A clone of the harness repository may be redirected from the location the harness itself wrote earlier to the
    // current location.
    for previous in [HOOKS_DIR, "githooks"] {
        let scratch = Scratch::new("githooks-harness");
        let root = git_tree(
            &scratch,
            &[
                (common::HARNESS_MARKER, HARNESS_CARGO),
                ("src/agents_harness/githooks/pre-commit", "#!/bin/sh\n"),
            ],
        );
        git(&root, &["config", "core.hooksPath", previous]);
        let got = judge(&root, &[]);
        assert_eq!(got["hooks_dir"], json!("src/agents_harness/githooks"));
        assert_eq!(got["entry"], json!("src/agents_harness/bin/bootstrap"));
        assert_eq!(got["decide"], json!(["write", ""]), "{previous}");
        assert_eq!(judge(&root, &["write"]), json!({"wrote": true}));
        assert_eq!(judge(&root, &[])["decide"], json!(["set", ""]));
    }
}
