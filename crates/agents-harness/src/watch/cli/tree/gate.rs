//! What the acting side asks again right before it acts: the observer looked earlier, and the checkout can have moved since.

use crate::msg;
use crate::watch::cli::tree::{Pending, TreeRuntime};
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::io::git;
use crate::watch::io::git_merge::{self, MergeFailure};
use crate::watch::io::stream_command::Emit;

/// Whether the checkout is still on the watched branch. When it is not, the observer is asked to look again, and it says why.
pub fn still_on_branch(rt: &TreeRuntime) -> bool {
    let on = git::check_branch(&rt.root, &rt.settings.branch).is_ok();
    if !on {
        rt.lock().recheck = true;
    }
    on
}

/// Merges what was observed, or does nothing (None) when the checkout is no longer what the observer judged: another branch, a HEAD that moved, or a git operation started. The plan, the blocked
/// paths, and the dirty files were judged against the HEAD that was read, so a HEAD that moved since is judged again rather than merged into.
///
/// A switch made between these questions and git's own start is still possible: git has no "merge only if HEAD is this".
pub fn merge_observed(rt: &TreeRuntime, pending: &Pending, emit: &Emit) -> Option<Result<(), MergeFailure>> {
    let _gate = rt.git_gate.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !still_on_branch(rt) {
        return None;
    }
    if git::head(&rt.root).as_deref() != Ok(pending.incoming.from_sha.as_str()) {
        rt.lock().recheck = true;
        let text = msg!(
            "watch.tree.head_moved",
            "pull を確認した後に HEAD が動いたので、確認し直してから merge する"
        );
        emit(Mark::Info, text, Some(Tone::Dim));
        return None;
    }
    // Someone may have started an operation since the observer looked; even a merge that fails to start would take a resolved revert's state with it.
    if git_merge::operation_in_progress(&rt.root).is_some() {
        rt.lock().recheck = true;
        return None;
    }
    Some(git_merge::merge(&rt.root, &pending.incoming.sha))
}
