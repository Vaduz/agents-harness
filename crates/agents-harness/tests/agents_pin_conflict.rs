//! `sync` and `init` in a clone whose version pin file has git's conflict markers (→
//! docs/decisions/sync.md#固定のファイルに衝突の印が在る-clone-では素の-sync-と-init-は何も書かず止まる).
//!
//! The clone is made by `init` and the markers by real git operations, with the real mise confined to a temporary
//! directory: mise cannot read a conf.d with a marker, which a script in its place does not show. On a machine without
//! mise, these print one line and are skipped.

mod common;

use std::fs;
use std::process::Output;

use common::tree::snapshot;
use common::{ClosedMise, DerivedTree, git, git_unchecked, pin_line, running, text};

const CONF_D: &str = ".config/mise/conf.d/agents-harness.toml";
const ENTRY: &str = ".agents/harness/bin/bootstrap";
/// The version on the other side of the conflict (never installed).
const OTHER: &str = "v0.0.1";

fn commit(tree: &DerivedTree, message: &str) {
    git(&tree.root, &["add", "--", CONF_D]);
    git(
        &tree.root,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            message,
        ],
    );
}

/// Leaves `tree` stopped on the pin line by `operation` (`rebase`, `merge` or `cherry-pick`). The branch the operation
/// starts from pins the running version, so that after the operation is given up, `sync --check` has nothing to say.
fn stop_on_the_pin(tree: &DerivedTree, operation: &str) {
    let write = |version: &str| fs::write(tree.root.join(CONF_D), pin_line(version)).expect("conf.d");
    git(&tree.root, &["checkout", "-q", "-b", "start"]);
    write("v0.0.9");
    commit(tree, "base");
    git(&tree.root, &["checkout", "-q", "-b", "side"]);
    write(OTHER);
    commit(tree, "side");
    git(&tree.root, &["checkout", "-q", "start"]);
    write(&running());
    commit(tree, "start");
    let done = git_unchecked(
        &tree.root,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            operation,
            "side",
        ],
    );
    assert!(!done.status.success(), "{operation} did not stop");
}

fn unmerged(tree: &DerivedTree) -> String {
    text(&git(&tree.root, &["status", "--porcelain", "--", CONF_D]).stdout)
}

fn marked(tree: &DerivedTree) -> bool {
    fs::read_to_string(tree.root.join(CONF_D))
        .expect("conf.d")
        .contains("<<<<<<<")
}

/// The run stops with `code`, prints `way` on standard error, and writes and stages nothing.
fn refuses(tree: &DerivedTree, args: &[&str], code: i32, way: &str) {
    let before = (snapshot(&tree.root), unmerged(tree));
    let done: Output = tree.run(None, args);
    let said = text(&done.stderr);
    assert_eq!(done.status.code(), Some(code), "{args:?}: {said}");
    assert!(said.contains(CONF_D) && said.contains(way), "{args:?}: {said}");
    assert!(
        (snapshot(&tree.root), unmerged(tree)) == before,
        "{args:?} wrote or staged something"
    );
}

#[test]
fn sync_and_init_stop_while_an_operation_is_stopped_on_the_pin() {
    for operation in ["rebase", "merge", "cherry-pick"] {
        let label = format!("pin-conflict-{operation}");
        let Some(mise) = ClosedMise::new(&label) else {
            eprintln!("no mise, so the conflicted pin set is not run");
            return;
        };
        let tree = DerivedTree::init(&mise, &running(), &[], true);
        stop_on_the_pin(&tree, operation);
        assert!(marked(&tree), "{operation}");
        let way = format!("git {operation} --abort");
        refuses(&tree, &["sync"], 2, &way);
        refuses(&tree, &["sync", "--check"], 2, &way);
        refuses(&tree, &["init", "--no-template"], 1, &way);
        refuses(&tree, &["init", "--no-template", "--dry"], 1, &way);
        refuses(&tree, &["init", "--no-template", "--version", &running()], 1, &way);
        // Passing example: once the operation is given up, the same command has nothing to say.
        git(&tree.root, &[operation, "--abort"]);
        let done = tree.run(None, &["sync", "--check"]);
        assert_eq!(done.status.code(), Some(0), "{operation}: {}", text(&done.stderr));
    }
}

#[test]
fn sync_to_writes_the_conflicted_pin_anew_during_a_rebase() {
    let Some(mise) = ClosedMise::new("pin-conflict-to") else {
        eprintln!("no mise, so the conflicted pin set is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, &running(), &[], true);
    stop_on_the_pin(&tree, "rebase");
    let done = tree.run(None, &["sync", "--to", &running(), "--check"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
    assert!(text(&done.stdout).contains("衝突のマーカー"), "{}", text(&done.stdout));
    assert!(marked(&tree), "--check wrote the pin file");
    let done = tree.run(None, &["sync", "--to", &running()]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(text(&done.stdout).contains("衝突のマーカー"), "{}", text(&done.stdout));
    assert!(!marked(&tree), "the markers are still there");
    assert!(!unmerged(&tree).starts_with("UU"), "{}", unmerged(&tree));
}

/// Markers in a commit with nothing in progress: the printed command, run as printed, gives a readable pin.
#[test]
fn markers_in_a_commit_are_repaired_by_the_printed_command() {
    let Some(mise) = ClosedMise::new("pin-conflict-committed") else {
        eprintln!("no mise, so the conflicted pin set is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, &running(), &[], true);
    let pinned = |version: &str| pin_line(version).replace("[tools]\n", "");
    let conflicted = format!(
        "[tools]\n<<<<<<< HEAD\n{}=======\n{}>>>>>>> side\n",
        pinned(&running()),
        pinned(OTHER)
    );
    fs::write(tree.root.join(CONF_D), conflicted).expect("conf.d");
    commit(&tree, "markers");
    let way = format!("{ENTRY} sync --to <tag>");
    refuses(&tree, &["sync"], 2, &way);
    refuses(&tree, &["sync", "--check"], 2, &way);
    refuses(&tree, &["init", "--no-template"], 1, &way);
    // Failing example: a tag that is not installed (a closed mise does not fetch) writes nothing.
    let before = snapshot(&tree.root);
    let done = tree.bootstrap(&["sync", "--to", "v99.0.0"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    // The reason is mise's own line, not the excerpt of the file that it cannot parse.
    assert!(text(&done.stderr).contains("mise ERROR"), "{}", text(&done.stderr));
    assert!(snapshot(&tree.root) == before, "wrote something");
    // Passing example: the newer of the two tags.
    let done = tree.bootstrap(&["sync", "--to", &running()]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(!marked(&tree));
    let done = tree.run(None, &["sync", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
}

/// `git rebase --skip` drops the commit that conflicted, so the pin of the branch rebased onto remains.
#[test]
fn sync_check_has_nothing_to_say_after_the_conflicted_commit_is_skipped() {
    let Some(mise) = ClosedMise::new("pin-conflict-skip") else {
        eprintln!("no mise, so the conflicted pin set is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, &running(), &[], true);
    let write = |version: &str| fs::write(tree.root.join(CONF_D), pin_line(version)).expect("conf.d");
    git(&tree.root, &["checkout", "-q", "-b", "onto"]);
    write("v0.0.9");
    commit(&tree, "base");
    git(&tree.root, &["checkout", "-q", "-b", "side"]);
    write(OTHER);
    commit(&tree, "side");
    git(&tree.root, &["checkout", "-q", "onto"]);
    write(&running());
    commit(&tree, "onto");
    git(&tree.root, &["checkout", "-q", "side"]);
    let identity = [
        "-c",
        "user.name=probe",
        "-c",
        "user.email=probe@example.invalid",
        "-c",
        "core.hooksPath=/dev/null",
    ];
    let done = git_unchecked(&tree.root, &[&identity[..], &["rebase", "onto"]].concat());
    assert!(!done.status.success(), "the rebase did not stop");
    refuses(&tree, &["sync", "--check"], 2, "git rebase --skip");
    git(&tree.root, &[&identity[..], &["rebase", "--skip"]].concat());
    let done = tree.run(None, &["sync", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
}
