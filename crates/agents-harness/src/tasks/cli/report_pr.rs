//! The part of `harness tasks report` that is only for the PR flow: the facts about the branch and the pull request, read in the clone, and the judgement on them (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ).

use super::session::Setup;
use crate::msg;
use crate::tasks::core::flow::{obstacle, obstacle_text};
use crate::tasks::core::pr::{Judged, ReportFacts, judge_report};
use crate::tasks::io::github::{
    ability, committed_setting, current_branch, default_branch, follows, prs_of_branch, ref_oid,
};

/// Judges the report of `issue` in the PR flow. Outside the sandbox it fetches the default branch and asks GitHub for the pull request; inside it decides from git alone (nothing can be fetched, and GitHub is not reachable) and the
/// judgement says what it did not verify. Err is the reason to refuse the report.
pub(super) fn judge_pr(setup: &Setup, issue: &str) -> Result<Judged, String> {
    let root = &setup.here.root;
    let sandboxed = setup.sender.sandboxed;
    if let Some(blocked) = (!sandboxed).then(|| obstacle(&ability(root, false))).flatten() {
        return Err(obstacle_text(&blocked));
    }
    let default = default_branch(root)?;
    let branch = current_branch(root);
    let head = ref_oid(root, "HEAD").unwrap_or_default();
    let remote_head = branch
        .as_deref()
        .and_then(|name| ref_oid(root, &format!("refs/remotes/origin/{name}")));
    let follows = follows(root, &default, !sandboxed)?;
    // Inside the sandbox no pull request is asked for (None); on no branch or on the default branch the judgement refuses before it looks at one, so none is asked for either.
    let prs = match (&branch, sandboxed) {
        (Some(name), false) if *name != default => Some(prs_of_branch(root, name)?),
        (_, false) => Some(Vec::new()),
        (_, true) => None,
    };
    judge_report(&ReportFacts {
        issue,
        branch: branch.as_deref(),
        default_branch: &default,
        head: &head,
        remote_head: remote_head.as_deref(),
        follows,
        prs: prs.as_deref(),
    })
}

/// A warning when the flow this clone has committed is not the flow the task was assigned under (the Worker has not pulled the default branch since the Organizer changed the setting), None when they agree or cannot be compared.
pub(super) fn flow_warning(root: &std::path::Path, assigned: crate::tasks::core::flow::Flow) -> Option<String> {
    let own = committed_setting(root).ok()?.flow;
    (own != assigned).then(|| {
        msg!(
            "tasks.flow_differs",
            "この clone に commit した [tasks] flow（{own}）が、割り当てたときの流れ（{assigned}）と違う。既定のブランチを pull して、build し直す",
            own = own.as_str(),
            assigned = assigned.as_str()
        )
    })
}

/// The judgement of a report for `task`: None in the push flow (nothing more is checked), the judgement in the PR flow (with the warning when the clone's committed flow differs from the task's). Err is the reason to refuse.
pub(super) fn judged_for(setup: &Setup, task: &crate::tasks::core::state::Task) -> Result<Option<Judged>, String> {
    if task.flow != crate::tasks::core::flow::Flow::Pr {
        return Ok(None);
    }
    if let Some(warning) = flow_warning(&setup.here.root, task.flow) {
        eprintln!("{warning}");
    }
    judge_pr(setup, &task.issue).map(Some)
}
