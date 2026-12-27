//! Decision table for `__bundled` alone: the list of bundled files is the tracked files.

use std::process::Command;

use crate::common::{repo_root, run_in, text};

#[test]
fn bundled_matches_tracked_files() {
    let root = repo_root();
    let done = run_in(&root, &["__bundled"]);
    assert_eq!(done.status.code(), Some(0));
    let listed: Vec<String> = text(&done.stdout)
        .lines()
        .map(|line| line.split_once("  ").unwrap().1.to_string())
        .collect();
    let roots = [
        "docs",
        "prompts",
        "skills",
        "wiring",
        "githooks",
        "code",
        "deps",
        "_lib/git.ts",
        "_lib/lang.ts",
        "_lib/options.ts",
        "locales",
        "template",
        "ci",
        "bin/bootstrap",
        "harness-delivery.toml",
        "harness-features.toml",
        "harness-template.toml",
        "harness-tools.toml",
        "package.fragment.json",
        "tmuxp.yaml",
    ];
    let tracked = Command::new("git")
        .arg("-C")
        .arg(root.join("src/agents_harness"))
        .args(["ls-files", "--"])
        .args(roots)
        .output()
        .expect("git");
    let mut want: Vec<String> = text(&tracked.stdout).lines().map(str::to_string).collect();
    want.sort();
    assert_eq!(listed, want, "the bundled list differs from the tracked files");
    assert!(
        !listed.iter().any(|path| path.contains("__pycache__")),
        "bundled an untracked file"
    );
    // sha256 is the same value as sha256sum (only on machines that have it).
    if let Ok(sum) = Command::new("sha256sum")
        .arg("bin/bootstrap")
        .current_dir(root.join("src/agents_harness"))
        .output()
    {
        let line = text(&done.stdout)
            .lines()
            .find(|line| line.ends_with("  bin/bootstrap"))
            .unwrap()
            .to_string();
        assert_eq!(text(&sum.stdout).trim(), line, "sha256 differs from sha256sum");
    }
}
