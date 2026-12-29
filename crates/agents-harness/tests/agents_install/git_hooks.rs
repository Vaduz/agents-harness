//! The decision table for `git-hooks`.

use crate::common::{ClosedMise, DerivedTree, text, write};

/// core.hooksPath of this clone (empty if unset).
fn hooks_path(tree: &DerivedTree) -> String {
    let done = std::process::Command::new("git")
        .args(["config", "--get", "core.hooksPath"])
        .current_dir(&tree.root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git");
    text(&done.stdout).trim().to_string()
}

#[test]
fn git_hooks_points_only_when_allowed() {
    let Some(mise) = ClosedMise::new("git-hooks") else {
        eprintln!("no mise, so the git-hooks set is not run");
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.1");
    // Failing example: a clone with no tracked hook writes nothing; it prints the reason and the steps and exits 0.
    let done = tree.run(None, &["git-hooks"]);
    assert_eq!(done.status.code(), Some(0));
    assert!(
        text(&done.stdout)
            .starts_with("書かなかった理由: 追跡する hook（.agents/harness/githooks/pre-commit）が無い。"),
        "{}",
        text(&done.stdout)
    );
    assert_eq!(hooks_path(&tree), "");
    // If the hook exists, --check only reports that it can write, and does not write.
    write(&tree.root, ".agents/harness/githooks/pre-commit", "#!/bin/sh\nexit 0\n");
    let done = tree.run(None, &["git-hooks", "--check"]);
    assert_eq!(
        text(&done.stdout).trim_end(),
        "core.hooksPath を .agents/harness/githooks にできる（--check なので書いていない）"
    );
    assert_eq!(hooks_path(&tree), "");
    // Passing example: it writes. The second run reports that it already points there.
    let done = tree.run(None, &["git-hooks"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(
        text(&done.stdout).trim_end(),
        "core.hooksPath を .agents/harness/githooks にした（この clone だけ。git の hook はそこから起きる）"
    );
    assert_eq!(hooks_path(&tree), ".agents/harness/githooks");
    let done = tree.run(None, &["git-hooks"]);
    assert_eq!(
        text(&done.stdout).trim_end(),
        "core.hooksPath はもう .agents/harness/githooks を指している"
    );
}

#[test]
fn git_hooks_leaves_other_hooks_alone() {
    let Some(mise) = ClosedMise::new("git-hooks-other") else {
        eprintln!("no mise, so the git-hooks set is not run");
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.1");
    write(&tree.root, ".agents/harness/githooks/pre-commit", "#!/bin/sh\nexit 0\n");
    // If .git/hooks holds other hooks, writing would stop them from running, so it does not write.
    write(&tree.root, ".git/hooks/commit-msg", "#!/bin/sh\nexit 0\n");
    let done = tree.run(None, &["git-hooks"]);
    assert_eq!(done.status.code(), Some(0));
    assert!(
        text(&done.stdout).contains(".git/hooks にほかの hook（commit-msg）がある。書くとそれらが動かなくなる"),
        "{}",
        text(&done.stdout)
    );
    assert_eq!(hooks_path(&tree), "");
}
