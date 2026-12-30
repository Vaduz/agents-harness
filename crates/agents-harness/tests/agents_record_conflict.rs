//! `sync`, `init` and `doctor` in a clone whose record of delivered files has git's conflict markers (→
//! docs/decisions/sync.md#衝突の印が在る記録は-sync---to-が両側にある項目で書き直し片側だけの項目は消さずに名指しする).
//!
//! The clone is made by `init` and the markers by real git merges, with the real mise confined to a temporary directory.
//! On a machine without mise, these print one line and are skipped.

mod common;

use std::fs;
use std::process::Output;

use common::tree::snapshot;
use common::{ClosedMise, DerivedTree, git, git_unchecked, pin_line, running, text};

const CONF_D: &str = ".config/mise/conf.d/agents-harness.toml";
const RECORD: &str = ".agents/harness/harness-pin.toml";
/// A file that every version distributes.
const DISTRIBUTED: &str = ".agents/harness/bin/bootstrap";
const IDENTITY: [&str; 6] = [
    "-c",
    "user.name=probe",
    "-c",
    "user.email=probe@example.invalid",
    "-c",
    "core.hooksPath=/dev/null",
];

fn commit_all(tree: &DerivedTree, message: &str) {
    git(&tree.root, &["add", "-A"]);
    git(
        &tree.root,
        &[&IDENTITY[..], &["commit", "-q", "--allow-empty", "-m", message]].concat(),
    );
}

fn read(tree: &DerivedTree, rel: &str) -> String {
    fs::read_to_string(tree.root.join(rel)).expect("read")
}

fn write(tree: &DerivedTree, rel: &str, content: &str) {
    fs::write(tree.root.join(rel), content).expect("write");
}

/// Commits a record with markers, made by a real merge: the branch merged into lists `ours.txt`, the branch merged lists
/// `theirs.txt` and not `DISTRIBUTED`. `style` is `merge.conflictStyle`.
fn commit_marked_record(tree: &DerivedTree, style: &str) {
    let base = read(tree, RECORD);
    let head = "delivered = [\n";
    let listed = |extra: &str| base.replace(head, &format!("{head}  \"{extra}\",\n"));
    commit_all(tree, "base");
    git(&tree.root, &["checkout", "-q", "-b", "theirs"]);
    write(
        tree,
        RECORD,
        &listed("theirs.txt").replace(&format!("  \"{DISTRIBUTED}\",\n"), ""),
    );
    commit_all(tree, "theirs");
    git(&tree.root, &["checkout", "-q", "-b", "ours", "HEAD~1"]);
    write(tree, RECORD, &listed("ours.txt"));
    commit_all(tree, "ours");
    let style = format!("merge.conflictStyle={style}");
    let done = git_unchecked(
        &tree.root,
        &[&IDENTITY[..], &["-c", &style, "merge", "theirs"]].concat(),
    );
    assert!(!done.status.success(), "the merge did not stop");
    assert!(read(tree, RECORD).contains("<<<<<<<"));
    // While the merge is stopped, the way out is to leave it.
    refuses(tree, &["sync"], 2, &[RECORD, "git merge --abort"]);
    commit_all(tree, "markers");
}

/// The run stops with `code`, prints every one of `said` on standard error, and writes nothing.
fn refuses(tree: &DerivedTree, args: &[&str], code: i32, said: &[&str]) {
    let before = snapshot(&tree.root);
    let done: Output = tree.run(None, args);
    let printed = text(&done.stderr);
    assert_eq!(done.status.code(), Some(code), "{args:?}: {printed}");
    for part in said {
        assert!(printed.contains(part), "{args:?}: {part}: {printed}");
    }
    assert!(snapshot(&tree.root) == before, "{args:?} wrote something");
}

/// The files of the repository at the one-sided paths stay, whether committed or not, on either side, and are named. The
/// entry that only one side lists and that is distributed is not named.
#[test]
fn one_sided_files_stay_and_are_named_by_the_printed_command() {
    for (committed, untracked, style) in [("ours.txt", "theirs.txt", "merge"), ("theirs.txt", "ours.txt", "diff3")] {
        let label = format!("record-conflict-{style}");
        let Some(mise) = ClosedMise::new(&label) else {
            eprintln!("no mise, so the conflicted record set is not run");
            return;
        };
        let tree = DerivedTree::init(&mise, &running(), &[], true);
        write(&tree, committed, "the repository's own\n");
        commit_marked_record(&tree, style);
        write(&tree, untracked, "the repository's own\n");

        let way = format!(".agents/harness/bin/bootstrap sync --to {}", running());
        refuses(&tree, &["sync"], 2, &[RECORD, &way]);
        refuses(&tree, &["sync", "--check"], 2, &[RECORD, &way]);
        refuses(&tree, &["init", "--no-template"], 1, &[RECORD, &way]);
        refuses(&tree, &["init", "--no-template", "--dry"], 1, &[RECORD, &way]);
        let before = snapshot(&tree.root);
        let done = tree.run(None, &["sync", "--to", &running(), "--check"]);
        assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
        let said = text(&done.stdout);
        assert!(said.contains("ours.txt") && said.contains("theirs.txt"), "{said}");
        assert!(snapshot(&tree.root) == before, "--check wrote something");

        let done = tree.bootstrap(&["sync", "--to", &running()]);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        let said = text(&done.stdout);
        let left = said
            .split("記録の片側だけにあったファイル")
            .nth(1)
            .unwrap_or_else(|| panic!("{said}"));
        assert!(
            left.contains("  ours.txt\n") && left.contains("  theirs.txt\n"),
            "{said}"
        );
        assert!(!left.contains(DISTRIBUTED), "{said}");
        for rel in [committed, untracked] {
            assert_eq!(read(&tree, rel), "the repository's own\n", "{rel}");
        }
        let record = read(&tree, RECORD);
        assert!(!record.contains("<<<<<<<") && !record.contains(".txt"), "{record}");
        assert!(record.contains(DISTRIBUTED), "{record}");
        // Staged, and nothing is left unstaged in the record.
        let status = text(&git(&tree.root, &["status", "--porcelain", "--", RECORD]).stdout);
        assert!(status.starts_with("M "), "{status}");
        let done = tree.run(None, &["sync", "--check"]);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    }
}

/// A side that cannot be read writes nothing, the version pin file included.
#[test]
fn a_side_that_cannot_be_read_writes_nothing() {
    let Some(mise) = ClosedMise::new("record-conflict-unreadable") else {
        eprintln!("no mise, so the conflicted record set is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, &running(), &[], true);
    // A pin that a `--to` with the running version would rewrite.
    write(&tree, CONF_D, &pin_line("v0.0.9"));
    write(
        &tree,
        RECORD,
        "<<<<<<< HEAD\ndelivered = [\n=======\ndelivered = []\n>>>>>>> side\n",
    );
    refuses(&tree, &["sync", "--to", &running()], 1, &[RECORD]);
    refuses(&tree, &["sync", "--to", &running(), "--check"], 1, &[RECORD]);
    // The printed way out: with the record deleted, the same command writes it anew.
    fs::remove_file(tree.root.join(RECORD)).expect("record");
    write(&tree, CONF_D, &pin_line(&running()));
    let done = tree.bootstrap(&["sync", "--to", &running()]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let done = tree.run(None, &["sync", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
}

/// A sync that fails before it writes its record names no file: an entry on one side only may be one it distributes.
#[test]
fn a_sync_that_fails_names_no_file() {
    let Some(mise) = ClosedMise::new("record-conflict-failed") else {
        eprintln!("no mise, so the conflicted record set is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, &running(), &[], true);
    commit_marked_record(&tree, "merge");
    write(&tree, "ours.txt", "the repository's own\n");
    // A file merged into that cannot be read stops the sync at its plan.
    write(&tree, ".claude/settings.json", "not JSON\n");
    let done = tree.bootstrap(&["sync", "--to", &running()]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    let said = text(&done.stdout);
    assert!(!said.contains("記録の片側だけにあったファイル"), "{said}");
}

/// T10 of `doctor` gives the same way for a marked record, not the advice to run `sync`, and C33 does not read a language
/// from it. The pair is the same clone before the markers.
#[test]
fn doctor_names_the_markers_instead_of_advising_sync() {
    let Some(mise) = ClosedMise::new("record-conflict-doctor") else {
        eprintln!("no mise, so the conflicted record set is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, &running(), &[], true);
    let row = |id: &str| -> serde_json::Value {
        let done = tree.run(None, &["doctor", "--json"]);
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&done.stdout).expect("doctor JSON");
        rows.into_iter().find(|row| row["id"] == id).expect("row")
    };
    let way = format!("sync --to {}", running());
    let said = |row: &serde_json::Value| row["remediation"].as_str().unwrap_or_default().to_string();
    let clean = said(&row("T10"));
    assert!(!clean.contains("<<<<<<<") && !clean.contains(&way), "{clean}");

    commit_marked_record(&tree, "merge");
    let marked = said(&row("T10"));
    assert!(marked.contains("<<<<<<<") && marked.contains(&way), "{marked}");
    for advice in ["配布した一覧（delivered）が無い", "harness sync で一致させる"] {
        assert!(!marked.contains(advice), "{advice}: {marked}");
    }
    let language = row("C33");
    assert!(!said(&language).contains("配布し直す"), "{language}");
}

/// With both files marked, one run of the pin file's way repairs both.
#[test]
fn one_run_repairs_both_files() {
    let Some(mise) = ClosedMise::new("record-conflict-both") else {
        eprintln!("no mise, so the conflicted record set is not run");
        return;
    };
    let tree = DerivedTree::init(&mise, &running(), &[], true);
    let pinned = |version: &str| pin_line(version).replace("[tools]\n", "");
    write(
        &tree,
        CONF_D,
        &format!(
            "[tools]\n<<<<<<< HEAD\n{}=======\n{}>>>>>>> side\n",
            pinned(&running()),
            pinned("v0.0.1")
        ),
    );
    let record = read(&tree, RECORD).replace(
        "delivered = [\n",
        "delivered = [\n<<<<<<< HEAD\n=======\n  \"theirs.txt\",\n>>>>>>> side\n",
    );
    write(&tree, RECORD, &record);
    write(&tree, "theirs.txt", "the repository's own\n");
    commit_all(&tree, "markers");
    refuses(&tree, &["sync"], 2, &[CONF_D, "sync --to <tag>"]);
    let done = tree.bootstrap(&["sync", "--to", &running()]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(!read(&tree, CONF_D).contains("<<<<<<<") && !read(&tree, RECORD).contains("<<<<<<<"));
    assert!(tree.root.join("theirs.txt").is_file());
    let done = tree.run(None, &["sync", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
}
