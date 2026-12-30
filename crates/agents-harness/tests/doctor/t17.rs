//! T17 Whether the `harness` that a session types by name is the executable of the clone's pinned version.

use super::support::*;
use crate::common::*;
use std::path::{Path, PathBuf};

const PIN: &str = "v2.37.0";

/// A directory that holds a fake `harness` answering `--version` with `version`, put at the head of PATH by the caller.
fn fake_on_path(scratch: &Scratch, version: &str) -> PathBuf {
    let dir = scratch.path.join(format!("fake-{version}"));
    write_exec(
        &dir.join("harness"),
        &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'agents-harness {version}'\nexit 0\n"),
    );
    dir
}

/// `doctor --json` in a clone, with PATH as given (`ahead` is put first, and nothing else that has a `harness` is on it).
fn rows_with(root: &Path, ahead: Option<&Path>) -> Rows {
    let mut path = format!("{}:/usr/bin:/bin", bare_path(root));
    if let Some(ahead) = ahead {
        path = format!("{}:{path}", ahead.display());
    }
    let env = vec![("HOME", root.display().to_string()), ("PATH", path)];
    let rows = rows_of(&run_isolated(root, &["doctor", "--json", "--local"], &env));
    assert_t03_passes(&rows);
    rows
}

fn remediation(rows: &Rows) -> String {
    rows["T17"]["remediation"].as_str().unwrap_or("").to_string()
}

fn pinned_clone(scratch: &Scratch) -> PathBuf {
    git_tree(
        scratch,
        &[(
            ".config/mise/conf.d/agents-harness.toml",
            &format!("[tools]\n\"github:Vaduz/agents-harness\" = \"{PIN}\"\n"),
        )],
    )
}

#[test]
fn a_different_version_on_path_is_a_note_and_the_same_one_is_silent() {
    let scratch = Scratch::new("doctor-t17");
    let root = pinned_clone(&scratch);
    // Failing example: the harness on PATH answers 2.36.0 while the pin is v2.37.0. Both versions and the way to restart are named, and the item stays a pass (a fact
    // about the session's PATH, not a defect of the clone).
    let old = fake_on_path(&scratch, "2.36.0");
    let rows = rows_with(&root, Some(&old));
    assert_eq!(cells(&rows, "T17"), ["pass", "pass", "pass"]);
    assert_eq!(state(&rows, "T17"), "implemented");
    let note = remediation(&rows);
    for want in ["2.36.0", PIN, ".agents/harness/bin/bootstrap restart --resume"] {
        assert!(note.contains(want), "{want}: {note}");
    }
    assert_eq!(evidence(&rows, "T17")["differs"], true);
    // Passing example: the harness on PATH answers the pinned version (with or without the v).
    let same = fake_on_path(&scratch, "2.37.0");
    let rows = rows_with(&root, Some(&same));
    assert_eq!(cells(&rows, "T17"), ["pass", "pass", "pass"]);
    assert_eq!(remediation(&rows), "");
    assert_eq!(evidence(&rows, "T17")["differs"], false);
}

#[test]
fn no_harness_on_path_is_not_checked_and_a_clone_without_a_pin_is_skipped() {
    // Passing examples: PATH has no harness (the invocation cell is not checked, with no note); a clone that pins nothing is skipped.
    let scratch = Scratch::new("doctor-t17-none");
    let root = pinned_clone(&scratch);
    let rows = rows_with(&root, None);
    assert_eq!(state(&rows, "T17"), "implemented");
    assert_eq!(remediation(&rows), "");
    assert_ne!(cells(&rows, "T17")[2], "pass");
    let bare = Scratch::new("doctor-t17-bare");
    let plain = git_tree(&bare, &[("README.md", "# probe\n")]);
    let rows = rows_with(&plain, Some(&fake_on_path(&bare, "2.36.0")));
    assert_eq!(state(&rows, "T17"), "skipped");
}

#[test]
fn a_pin_file_with_conflict_markers_is_skipped_with_the_markers_and_the_way_out() {
    let scratch = Scratch::new("doctor-t17-marked");
    let marked = format!(
        "[tools]\n<<<<<<< HEAD\n\"github:Vaduz/agents-harness\" = \"{PIN}\"\n=======\n\"github:Vaduz/agents-harness\" = \"v2.36.0\"\n>>>>>>> other\n"
    );
    let root = git_tree(&scratch, &[(".config/mise/conf.d/agents-harness.toml", &marked)]);
    // Failing example: the pin cannot be read because of the markers, which is not the same as no pin.
    let rows = rows_with(&root, None);
    assert_eq!(state(&rows, "T17"), "skipped");
    let reason = evidence(&rows, "T17")["reason"].as_str().unwrap_or("").to_string();
    for want in ["<<<<<<<", ".config/mise/conf.d/agents-harness.toml", "sync --to"] {
        assert!(reason.contains(want), "{want}: {reason}");
    }
    // Passing example: a clone that pins nothing keeps the text it had.
    let bare = Scratch::new("doctor-t17-marked-none");
    let plain = git_tree(&bare, &[("README.md", "# probe\n")]);
    let rows = rows_with(&plain, None);
    assert_eq!(
        evidence(&rows, "T17")["reason"],
        "バージョンを固定した派生リポジトリではない（ハーネスのリポジトリか、固定が無い）"
    );
}
