//! What is said about git operations: a pull refused because one is in progress in the clone, and what our own failed merge left behind.

use crate::msg;
use crate::watch::cli::tree::report::{Said, failure};
use crate::watch::core::git_output::Incoming;
use crate::watch::core::types::event::Mark;
use crate::watch::io::git_merge::{Operation, Undone};

/// The pull is refused because someone is in the middle of a git operation in the clone.
pub fn refused_operation(incoming: &Incoming, remote: &str, operation: Operation) -> Vec<Said> {
    let what = match operation {
        Operation::Merge => "merge",
        Operation::CherryPick => "cherry-pick",
        Operation::Revert => "revert",
        Operation::Sequencer => "cherry-pick / revert",
        Operation::Am => "git am",
        Operation::Unmerged => "git stash pop",
        Operation::Unreadable => "?",
    };
    let line = match operation {
        Operation::Unmerged => msg!(
            "watch.tree.waiting_unmerged",
            "{count} commit が {remote} で待っているが、衝突の残るファイルがあるので pull しない。衝突を解消すれば再開する",
            count = incoming.behind,
            remote = remote
        ),
        Operation::Unreadable => msg!(
            "watch.tree.waiting_unreadable",
            "{count} commit が {remote} で待っているが、git の状態を読めないので pull しない",
            count = incoming.behind,
            remote = remote
        ),
        _ => msg!(
            "watch.tree.waiting_operation",
            "{count} commit が {remote} で待っているが、この clone は {what} の途中なので pull しない。終えるか中止すれば再開する",
            count = incoming.behind,
            remote = remote,
            what = what
        ),
    };
    vec![(Mark::Warn, line, None)]
}

/// The merge failed: what that left behind.
pub fn merge_failed(undone: Undone) -> Said {
    failure(match undone {
        Undone::Aborted => msg!("watch.tree.merge_failed", "git merge が失敗して、元に戻した"),
        Undone::NothingToUndo => msg!(
            "watch.tree.merge_not_made",
            "git merge が失敗した（index は書き換わっていない）"
        ),
        Undone::IndexChanged => msg!(
            "watch.tree.merge_index_changed",
            "git merge が失敗した。index が merge の前と同じとは確認できないので、何も戻していない。git status で確認すること"
        ),
        Undone::Left => msg!(
            "watch.tree.merge_left",
            "git merge が失敗して、MERGE_HEAD が残った。git status を確認して、git merge --quit（内容を残す）か git merge --abort（戻す）を実行すること"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::git_output::DiffStat;

    #[test]
    fn each_refusal_names_the_operation_and_each_failure_says_what_is_left() {
        let incoming = Incoming {
            sha: "a".repeat(40),
            from_sha: "b".repeat(40),
            behind: 3,
            paths: Vec::new(),
            commits: Vec::new(),
            stat: DiffStat::default(),
        };
        let line = |operation| refused_operation(&incoming, "origin/main", operation).remove(0).1;
        for (operation, name) in [
            (Operation::Merge, "merge"),
            (Operation::CherryPick, "cherry-pick"),
            (Operation::Revert, "revert"),
            (Operation::Sequencer, "cherry-pick / revert"),
            (Operation::Am, "git am"),
        ] {
            let text = line(operation);
            assert!(text.contains(name) && text.contains("origin/main"), "{text}");
        }
        assert_ne!(line(Operation::Unmerged), line(Operation::Unreadable));
        assert!(merge_failed(Undone::Left).1.contains("MERGE_HEAD"));
        assert!(merge_failed(Undone::IndexChanged).1.contains("git status"));
        assert_ne!(merge_failed(Undone::Aborted).1, merge_failed(Undone::NothingToUndo).1);
    }
}
