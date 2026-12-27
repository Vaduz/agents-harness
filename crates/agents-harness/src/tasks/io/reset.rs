//! The reset of a Worker's clone after its pull request was merged and the acceptance was recorded (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ). It is the one thing the PR flow writes to a clone, and it is git
//! inside that clone only: nothing is written to GitHub, and the Organizer does not type in another clone's working tree, the harness does, as it already does for the `task_accept` commands.
//!
//! It runs only where nothing can be lost: every session in the clone is idle, the working tree is clean, and the tip of the branch is the head that was merged. Otherwise it does nothing and names the lines the Worker types.

use std::path::Path;

use super::github::{current_branch, default_branch, ref_oid};
use crate::git_status;
use crate::msg;
use crate::phases::core::guard::{Guard, judge};
use crate::phases::io::sessions::seen_in;
use crate::process::git::git_in;

/// What the reset did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The clone is on the default branch at its tip and the merged branch is gone (`None` when it was not on a branch to delete).
    Done { default: String, deleted: Option<String> },
    /// Nothing was changed from this step on: why, and the lines the Worker types.
    Left { why: String, lines: Vec<String> },
}

/// The lines the Worker types to do the reset by hand.
fn by_hand(default: &str, branch: Option<&str>) -> Vec<String> {
    let mut lines = vec![
        "git fetch --prune origin".to_string(),
        format!("git switch {default}"),
        format!("git merge --ff-only origin/{default}"),
    ];
    if let Some(branch) = branch {
        lines.push(format!("git branch -D {branch}"));
    }
    lines
}

fn git_ok(clone: &Path, args: &[&str], seconds: u64) -> bool {
    git_in(clone, args, seconds).is_some_and(|done| done.success())
}

/// Resets the clone at `clone`. `merged` is the head of the pull request that was merged, `branch` the branch it came from when the report named one.
pub fn reset(clone: &Path, merged: &str, branch: Option<&str>) -> Outcome {
    let default = match default_branch(clone) {
        Ok(default) => default,
        Err(why) => return Outcome::Left { why, lines: Vec::new() },
    };
    let on = current_branch(clone);
    let target = branch
        .map(str::to_string)
        .or_else(|| on.clone())
        .filter(|name| *name != default);
    let left = |why: String| Outcome::Left {
        why,
        lines: by_hand(&default, target.as_deref()),
    };
    if let Err(why) = judge(Guard::Idle, &seen_in(clone)) {
        return left(why);
    }
    let dirty =
        git_in(clone, &git_status::STATUS, 20).is_none_or(|done| !done.success() || !done.stdout.trim().is_empty());
    if dirty {
        return left(msg!(
            "tasks.reset_dirty",
            "clone に commit していない変更があるか、状態を読めない"
        ));
    }
    if let Some(name) = &target {
        let tip = ref_oid(clone, &format!("refs/heads/{name}"));
        if tip.as_deref().is_some_and(|tip| tip != merged) {
            return left(msg!(
                "tasks.reset_tip",
                "branch {name} の先頭が、merge した head（{merged}）と違う。branch は消さない",
                name = name.clone(),
                merged = merged.chars().take(12).collect::<String>()
            ));
        }
    }
    let upstream = format!("origin/{default}");
    let steps: [(&[&str], u64); 3] = [
        (&["fetch", "--prune", "origin"], 60),
        (&["switch", &default], 30),
        (&["merge", "--ff-only", &upstream], 30),
    ];
    for (args, seconds) in steps {
        if !git_ok(clone, args, seconds) {
            return left(msg!(
                "tasks.reset_step",
                "git {args} が通らなかった",
                args = args.join(" ")
            ));
        }
    }
    let deleted = target.filter(|name| git_ok(clone, &["branch", "-D", name], 20));
    Outcome::Done { default, deleted }
}
