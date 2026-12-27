//! Whether an agent or a clone holds work that removing or reporting would lose: the state of an agent (`state_hold`: `busy`, `waiting`, or a state that cannot be read) and the state of a clone (`clone_hold`: changes that are not
//! committed, or commits that are on no remote; `clone_state` reads it with git). `harness workers remove`, `harness stop` (the members it ends) and `harness tasks report` take the same judgement, so it is here and not in the verb that happens to be first.
//! The sentences each of them says are theirs (`workers::remove::judge_status`, `judge_clone`).

use std::path::Path;

use crate::git_status;
use crate::launch::CODEX;
use crate::msg;
use crate::process::git::git_in;
use crate::session_status::Status;

/// Why the state of an agent holds it back: it is `busy` or `waiting` (the status), or its state cannot be read and it is not confirmed idle (the status read, if any).
#[derive(Debug, PartialEq, Eq)]
pub enum Held {
    Active(Status),
    Unreadable(Option<Status>),
}

/// What the state of the agent in a pane holds back, or None. `agent` is its name (None for a pane with no agent), and `status` is the status that `harness sessions` reads for it. A Codex agent whose state is
/// not readable is let through, since only the clone check can be applied to it.
pub fn state_hold(agent: Option<&str>, status: Option<&Status>) -> Option<Held> {
    let agent = agent?;
    match status {
        Some(Status::Idle) => None,
        Some(active @ (Status::Busy | Status::Waiting)) => Some(Held::Active(active.clone())),
        _ if agent == CODEX => None,
        other => Some(Held::Unreadable(other.cloned())),
    }
}

/// What the state of a clone holds back: changes that are not committed, or commits that are on no remote (their number).
#[derive(Debug, PartialEq, Eq)]
pub enum Unsaved {
    Changes,
    Unpushed(usize),
}

/// What the state of a clone holds back, or None. `changes` is the output of `git status --porcelain`, and `unpushed` is the number of commits that are on no remote.
pub fn clone_hold(changes: &str, unpushed: usize) -> Option<Unsaved> {
    if !changes.trim().is_empty() {
        return Some(Unsaved::Changes);
    }
    (unpushed > 0).then_some(Unsaved::Unpushed(unpushed))
}

/// The standard output of `git -C <clone> <args>`. Err is the reason when git cannot be run or ends with a code other than 0.
fn git_text(clone: &Path, args: &[&str]) -> Result<String, String> {
    match git_in(clone, args, 20) {
        Some(done) if done.success() => Ok(done.stdout),
        _ => Err(msg!(
            "workers.git_failed",
            "clone {clone} で git {args} を読めない",
            clone = clone.display(),
            args = args.join(" ")
        )),
    }
}

/// The state of a clone: the output of `git status --porcelain` and the number of commits that are on no remote. Err is the reason when git cannot be read.
pub fn clone_state(clone: &Path) -> Result<(String, usize), String> {
    let changes = git_text(clone, &git_status::STATUS)?;
    let unpushed = git_text(clone, &["rev-list", "--count", "HEAD", "--not", "--remotes"])?;
    Ok((changes, unpushed.trim().parse().unwrap_or(usize::MAX)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::io::git::test_repo::{commit_file, git, trio};

    // `status.showUntrackedFiles=no` hides no work, also not inside a submodule (`--untracked-files` does not reach one). A
    // clean clone and one that holds only an ignored file are not held back.
    #[test]
    fn an_untracked_file_is_work_whatever_the_git_settings_say() {
        let repo = trio();
        let (clone, other) = (repo.watched.as_path(), repo.pusher.to_string_lossy());
        commit_file(clone, ".gitignore", "*.log\n", "ignore");
        git(
            clone,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                &other,
                "sub",
            ],
        );
        git(clone, &["commit", "-q", "-m", "submodule", "--", ".gitmodules", "sub"]);
        git(clone, &["config", "status.showUntrackedFiles", "no"]);
        let changes = || clone_state(clone).unwrap().0;
        std::fs::write(clone.join("run.log"), "x\n").unwrap();
        assert_eq!(changes(), "");
        std::fs::write(clone.join("sub/new.txt"), "x\n").unwrap();
        assert_eq!(changes(), " M sub\n");
        std::fs::remove_file(clone.join("sub/new.txt")).unwrap();
        std::fs::write(clone.join("new.txt"), "x\n").unwrap();
        assert_eq!(changes(), "?? new.txt\n");
        std::fs::remove_file(clone.join("new.txt")).unwrap();
        // `diff.ignoreSubmodules` hides no change inside a submodule; `ignore=` of `.gitmodules` is what the repository
        // says, and is still honoured.
        git(clone, &["config", "diff.ignoreSubmodules", "all"]);
        std::fs::write(clone.join("sub/README.md"), "changed\n").unwrap();
        assert_eq!(changes(), " M sub\n");
        git(clone, &["config", "-f", ".gitmodules", "submodule.sub.ignore", "all"]);
        git(clone, &["commit", "-q", "-m", "ignore", "--", ".gitmodules"]);
        assert_eq!(changes(), "");
    }
}
