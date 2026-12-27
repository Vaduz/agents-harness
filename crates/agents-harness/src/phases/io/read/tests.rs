use super::*;
use crate::phases::core::spec::Phase;
use crate::tempdir::TempDir;
use std::path::PathBuf;

fn git(root: &Path, args: &[&str]) {
    let done = std::process::Command::new("git")
        .args([
            "-C",
            &root.display().to_string(),
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
        ])
        .args(args)
        .output()
        .expect("git");
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

fn clone_with(config: Option<&str>) -> (TempDir, PathBuf) {
    let scratch = TempDir::new("phases-read-").unwrap();
    let root = scratch.path.join("repo");
    std::fs::create_dir_all(root.join(".config")).unwrap();
    git(&root, &["init", "-q"]);
    if let Some(text) = config {
        std::fs::write(root.join(CONFIG_REL), text).unwrap();
        git(&root, &["add", CONFIG_REL]);
        git(&root, &["commit", "-q", "-m", "c"]);
    }
    (scratch, root)
}

const COMMITTED: &str = "[[phase.task_accept]]\ncommand = \"committed\"\n";

#[test]
fn only_what_is_committed_is_read_and_a_clone_without_the_section_reads_empty() {
    let (_scratch, root) = clone_with(Some(COMMITTED));
    assert_eq!(read(&root).unwrap().of(Phase::TaskAccept)[0].command, "committed");
    // Failing example: the working tree says something else (a half-written edit); what runs is HEAD's. Passing example: the same text committed.
    std::fs::write(root.join(CONFIG_REL), "[[phase.task_accept]]\ncommand = \"draft\"\n").unwrap();
    assert_eq!(read(&root).unwrap().of(Phase::TaskAccept)[0].command, "committed");
    git(&root, &["add", CONFIG_REL]);
    git(&root, &["commit", "-q", "-m", "d"]);
    assert_eq!(read(&root).unwrap().of(Phase::TaskAccept)[0].command, "draft");
    // The working tree that never mentions a phase has nothing to run, whatever HEAD has (the quick path).
    std::fs::write(root.join(CONFIG_REL), "[watch]\ntasks = false\n").unwrap();
    assert!(read(&root).unwrap().is_empty());
    let (_other, bare) = clone_with(None);
    assert!(read(&bare).unwrap().is_empty());
}

#[test]
fn a_phase_that_is_written_but_not_committed_does_not_run_and_a_broken_commit_is_a_reason() {
    let (_scratch, root) = clone_with(Some("[watch]\ntasks = false\n"));
    std::fs::write(root.join(CONFIG_REL), COMMITTED).unwrap();
    assert!(read(&root).unwrap().is_empty());
    let (_broken, root) = clone_with(Some("[phase\n"));
    std::fs::write(root.join(CONFIG_REL), "[phase\n").unwrap();
    assert!(read(&root).is_err());
}

#[test]
fn the_cases_of_head_are_told_apart_the_same_way_as_for_the_other_settings() {
    // Passing examples: a repository with no commit, a commit without the file, and a commit with the file but without `[phase]` have nothing committed (no phases, no reason).
    let (_scratch, fresh) = clone_with(None);
    std::fs::write(fresh.join(CONFIG_REL), COMMITTED).unwrap();
    assert!(read(&fresh).unwrap().is_empty());
    assert!(read_committed(&fresh).unwrap().is_empty());
    git(&fresh, &["commit", "-q", "--allow-empty", "-m", "e"]);
    assert!(read_committed(&fresh).unwrap().is_empty());
    let (_other, without) = clone_with(Some("[watch]\ntasks = false\n"));
    assert!(read_committed(&without).unwrap().is_empty());
    // Failing examples: a directory that is no repository, and a `HEAD` that names a missing branch while commits exist, are reasons (before, both read as no phases).
    let scratch = TempDir::new("phases-read-plain-").unwrap();
    std::fs::create_dir_all(scratch.path.join(".config")).unwrap();
    std::fs::write(scratch.path.join(CONFIG_REL), COMMITTED).unwrap();
    assert!(read(&scratch.path).is_err());
    assert!(read_committed(&scratch.path).is_err());
    let (_damaged, damaged) = clone_with(Some(COMMITTED));
    git(&damaged, &["symbolic-ref", "HEAD", "refs/heads/gone"]);
    assert!(read(&damaged).is_err());
    assert!(read_committed(&damaged).is_err());
}
