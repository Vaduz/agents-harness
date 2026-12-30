//! The decision table of the merge and its undoing, against a real (throwaway) git repository: what is undone and what is left alone, in pairs.

use std::fs;
use std::path::Path;

use super::*;
use crate::watch::io::git::fetch_incoming;
use crate::watch::io::git::test_repo::{Trio, commit_file, git, git_stops, merge_resolved_by_hand, push_file, trio};

fn read(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap_or_default()
}

/// A trio whose watched clone has a commit of its own and a remote commit to take, so that the merge is a real one (not a fast-forward).
fn diverged() -> Trio {
    let repo = trio();
    push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
    commit_file(&repo.watched, "local.txt", "x\n", "local change");
    fetch_incoming(&repo.watched, "origin/main").expect("fetch");
    repo
}

/// The merge commit of a pull runs `commit-msg`, where the harness runs itself, and what it says reaches the event log.
#[cfg(unix)]
#[test]
fn the_hooks_of_the_merge_are_told_to_speak_english_and_no_other_git_call_is() {
    let repo = diverged();
    let hook = repo.watched.join(".git/hooks/commit-msg");
    crate::process::test_exec::write_exec(&hook, "#!/bin/sh\necho \"language=$AGENTS_HARNESS_LANG\" >&2\nexit 1\n");
    let failed = merge(&repo.watched, "origin/main").expect_err("the hook refuses");
    assert!(failed.output.contains("language=en"), "{}", failed.output);
    // The pair: a commit made any other way keeps what the process has (the test run sets no `en`).
    fs::write(repo.watched.join("other.txt"), "x\n").unwrap();
    git(&repo.watched, &["add", "other.txt"]);
    let other = try_git(&repo.watched, &["commit", "-m", "other"]);
    let inherited = std::env::var("AGENTS_HARNESS_LANG").unwrap_or_default();
    assert!(
        other.stderr.contains(&format!("language={inherited}\n")),
        "{}",
        other.stderr
    );
}

fn lock_index(dir: &Path) {
    fs::write(dir.join(".git/index.lock"), "").unwrap();
}

fn undone(result: Result<(), MergeFailure>) -> Undone {
    result.expect_err("the merge failed").undone
}

#[test]
fn a_merge_someone_else_is_resolving_is_not_aborted() {
    let repo = trio();
    merge_resolved_by_hand(&repo.watched);
    push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
    fetch_incoming(&repo.watched, "origin/main").expect("fetch");
    let theirs = merge_head(&repo.watched).expect("in a merge");
    // Unmerged files, and then the same merge with the resolution added: git refuses to start in both, and neither may be rolled back.
    for add in [false, true] {
        if add {
            git(&repo.watched, &["add", "mine.txt"]);
        }
        assert_eq!(undone(merge(&repo.watched, "origin/main")), Undone::NothingToUndo);
        assert_eq!(merge_head(&repo.watched), Some(theirs.clone()));
        assert_eq!(read(&repo.watched, "mine.txt"), "resolved by hand\n");
    }
}

#[test]
fn a_merge_of_the_very_commit_being_pulled_that_someone_else_is_resolving_is_not_ours() {
    // The person runs `git merge origin/main` by hand, so their `MERGE_HEAD` is the commit the watch would pull: that alone does not make it the watch's.
    let repo = trio();
    push_file(&repo, "README.md", "remote\n", "remote change");
    commit_file(&repo.watched, "README.md", "local\n", "local change");
    fetch_incoming(&repo.watched, "origin/main").expect("fetch");
    git_stops(&repo.watched, &["merge", "origin/main"]);
    fs::write(repo.watched.join("README.md"), "resolved by hand\n").unwrap();
    let theirs = merge_head(&repo.watched).expect("in a merge");

    let mut failed = attempt(&repo.watched, "origin/main").expect_err("git does not start");
    assert_eq!(failed.ours, None, "a merge was there before ours");
    // And were it started between our look and git's: the exit code is 128 and the index is as we read it, so it is left alone.
    failed.ours = Some(theirs.clone());
    assert_eq!(failed.merged.code, Some(128));
    assert_eq!(roll_back(&repo.watched, &failed).undone, Undone::Left);
    assert_eq!(merge_head(&repo.watched), Some(theirs));
    assert_eq!(read(&repo.watched, "README.md"), "resolved by hand\n");
}

#[test]
fn a_conflict_someone_else_started_after_we_looked_is_not_aborted_on_128() {
    // Their merge of the same commit starts between our reading of the index and git's start: the index changed, but not by us.
    let repo = trio();
    push_file(&repo, "README.md", "remote\n", "remote change");
    commit_file(&repo.watched, "README.md", "local\n", "local change");
    fetch_incoming(&repo.watched, "origin/main").expect("fetch");
    let before = index(&repo.watched);
    git_stops(&repo.watched, &["merge", "origin/main"]);
    let mut failed = Failed {
        ours: resolve(&repo.watched, "origin/main"),
        before,
        merged: try_merge(&repo.watched, "origin/main"),
    };
    assert_eq!(failed.merged.code, Some(128));
    assert_eq!(roll_back(&repo.watched, &failed).undone, Undone::Left);
    assert!(merge_head(&repo.watched).is_some());
    assert!(!git(&repo.watched, &["ls-files", "-u"]).is_empty());
    // Any other code says git did not get as far as a merge of ours, whatever is there by the time we read.
    failed.merged.code = Some(2);
    assert_eq!(roll_back(&repo.watched, &failed).undone, Undone::IndexChanged);
    assert!(merge_head(&repo.watched).is_some());
}

/// git ends with 128 here although it has written the merge: only the commit failed.
#[cfg(unix)]
#[test]
fn a_merge_whose_signature_fails_is_aborted() {
    let repo = diverged();
    git(&repo.watched, &["config", "commit.gpgsign", "true"]);
    git(&repo.watched, &["config", "gpg.format", "openpgp"]);
    git(&repo.watched, &["config", "gpg.program", "false"]);
    let failed = attempt(&repo.watched, "origin/main").expect_err("the signature fails");
    assert_eq!(failed.merged.code, Some(128));
    assert_eq!(roll_back(&repo.watched, &failed).undone, Undone::Aborted);
    assert_eq!(merge_head(&repo.watched), None);
    assert_eq!(git(&repo.watched, &["status", "--porcelain"]), "");
    assert!(!repo.watched.join("web/app.ts").exists());
}

fn lock_branch(dir: &Path) {
    fs::write(dir.join(".git/refs/heads/main.lock"), "").unwrap();
}

#[test]
fn a_fast_forward_that_cannot_move_the_branch_does_not_claim_the_index_is_untouched() {
    let repo = trio();
    push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
    fetch_incoming(&repo.watched, "origin/main").expect("fetch");
    lock_branch(&repo.watched);
    assert_eq!(undone(merge(&repo.watched, "origin/main")), Undone::IndexChanged);
    assert_eq!(
        git(&repo.watched, &["diff", "--cached", "--name-only"]).trim(),
        "web/app.ts"
    );
}

#[test]
fn an_abort_that_answers_with_a_failure_but_restores_is_counted_as_done() {
    let repo = diverged();
    lock_branch(&repo.watched);
    assert_eq!(undone(merge(&repo.watched, "origin/main")), Undone::Aborted);
    assert_eq!(merge_head(&repo.watched), None);
    assert!(!repo.watched.join("web/app.ts").exists());
}

#[test]
fn a_conflicting_merge_of_ours_is_aborted() {
    let repo = trio();
    push_file(&repo, "README.md", "remote\n", "remote change");
    push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
    commit_file(&repo.watched, "README.md", "local\n", "local change");
    fetch_incoming(&repo.watched, "origin/main").expect("fetch");
    assert_eq!(undone(merge(&repo.watched, "origin/main")), Undone::Aborted);
    assert_eq!(merge_head(&repo.watched), None);
    assert_eq!(read(&repo.watched, "README.md"), "local\n");
    assert!(!repo.watched.join("web/app.ts").exists());
}

#[cfg(unix)]
#[test]
fn a_merge_of_ours_that_a_hook_refuses_is_aborted() {
    use std::os::unix::fs::PermissionsExt;
    let repo = diverged();
    let hook = repo.watched.join(".git/hooks/pre-merge-commit");
    fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(undone(merge(&repo.watched, "origin/main")), Undone::Aborted);
    assert_eq!(merge_head(&repo.watched), None);
    assert!(!repo.watched.join("web/app.ts").exists());
}

#[test]
fn a_merge_that_could_not_write_the_index_is_forgotten_without_touching_it() {
    let repo = diverged();
    lock_index(&repo.watched);
    // git leaves its `MERGE_HEAD` behind here and `--abort` cannot take the lock either; `--quit` can.
    assert_eq!(undone(merge(&repo.watched, "origin/main")), Undone::NothingToUndo);
    assert_eq!(merge_head(&repo.watched), None);
}

#[test]
fn what_is_staged_after_a_failed_merge_survives() {
    let repo = diverged();
    commit_file(&repo.watched, "c.txt", "old\n", "c");
    lock_index(&repo.watched);
    let failed = attempt(&repo.watched, "origin/main").expect_err("the index is locked");
    // The holder of the lock finishes its work before we have undone anything.
    fs::remove_file(repo.watched.join(".git/index.lock")).unwrap();
    fs::write(repo.watched.join("c.txt"), "staged\n").unwrap();
    git(&repo.watched, &["add", "c.txt"]);
    assert_eq!(roll_back(&repo.watched, &failed).undone, Undone::Left);
    assert_eq!(read(&repo.watched, "c.txt"), "staged\n");
    assert_eq!(git(&repo.watched, &["diff", "--cached", "--name-only"]).trim(), "c.txt");
    assert!(merge_head(&repo.watched).is_some(), "left for a person to look at");
}

#[test]
fn an_incoming_path_staged_with_other_content_is_not_taken_for_ours() {
    let repo = diverged();
    lock_index(&repo.watched);
    let failed = attempt(&repo.watched, "origin/main").expect_err("the index is locked");
    fs::remove_file(repo.watched.join(".git/index.lock")).unwrap();
    fs::create_dir_all(repo.watched.join("web")).unwrap();
    fs::write(repo.watched.join("web/app.ts"), "someone else's\n").unwrap();
    git(&repo.watched, &["add", "web/app.ts"]);
    assert_eq!(roll_back(&repo.watched, &failed).undone, Undone::Left);
    assert_eq!(read(&repo.watched, "web/app.ts"), "someone else's\n");
}

#[test]
fn each_operation_in_progress_is_named_and_a_free_clone_has_none() {
    let prepared = || {
        let repo = trio();
        commit_file(&repo.watched, "a.txt", "one\n", "one");
        git(&repo.watched, &["switch", "-q", "-c", "side"]);
        commit_file(&repo.watched, "a.txt", "theirs\n", "theirs");
        commit_file(&repo.watched, "b.txt", "b\n", "b");
        git(&repo.watched, &["switch", "-q", "main"]);
        commit_file(&repo.watched, "a.txt", "ours\n", "ours");
        repo
    };
    let repo = prepared();
    assert_eq!(operation_in_progress(&repo.watched), None);
    git_stops(&repo.watched, &["merge", "side"]);
    assert_eq!(operation_in_progress(&repo.watched), Some(Operation::Merge));

    let repo = prepared();
    git_stops(&repo.watched, &["cherry-pick", "side~1"]);
    assert_eq!(operation_in_progress(&repo.watched), Some(Operation::CherryPick));

    let repo = prepared();
    git_stops(&repo.watched, &["revert", "--no-edit", "HEAD~1"]);
    assert_eq!(operation_in_progress(&repo.watched), Some(Operation::Revert));

    // Between two commits of a series: the first conflict is resolved and committed.
    let repo = prepared();
    git_stops(&repo.watched, &["cherry-pick", "side~1", "side"]);
    fs::write(repo.watched.join("a.txt"), "resolved\n").unwrap();
    git(&repo.watched, &["add", "a.txt"]);
    git(&repo.watched, &["commit", "-q", "-m", "resolved"]);
    assert_eq!(operation_in_progress(&repo.watched), Some(Operation::Sequencer));

    let repo = prepared();
    let patch = git(&repo.watched, &["format-patch", "-1", "side~1", "--stdout"]);
    fs::write(repo.watched.join(".git/p.mbox"), patch).unwrap();
    git_stops(&repo.watched, &["am", ".git/p.mbox"]);
    assert_eq!(operation_in_progress(&repo.watched), Some(Operation::Am));

    let repo = trio();
    fs::write(repo.watched.join("README.md"), "stashed\n").unwrap();
    git(&repo.watched, &["stash"]);
    commit_file(&repo.watched, "README.md", "later\n", "later");
    git_stops(&repo.watched, &["stash", "pop"]);
    assert_eq!(operation_in_progress(&repo.watched), Some(Operation::Unmerged));
}

#[test]
fn an_operation_in_a_linked_worktree_is_seen() {
    let repo = trio();
    let tree = repo.watched.with_file_name("linked");
    git(
        &repo.watched,
        &["worktree", "add", "-q", "-b", "linked", &tree.to_string_lossy()],
    );
    assert_eq!(operation_in_progress(&tree), None);
    commit_file(&tree, "a.txt", "one\n", "one");
    commit_file(&tree, "a.txt", "two\n", "two");
    commit_file(&tree, "a.txt", "three\n", "three");
    git_stops(&tree, &["revert", "--no-edit", "HEAD~1"]);
    assert_eq!(operation_in_progress(&tree), Some(Operation::Revert));
}
