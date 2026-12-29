//! The pull request a message to a Worker points at: its number and its address (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ).

use super::session::Setup;
use crate::msg;
use crate::tasks::core::state::Task;
use crate::tasks::io::github::{origin_url, prs_of_branch};

/// The pull request of a task as the message names it: its number and its address. The number is the one the report recorded, or the one GitHub names for the branch; a task whose pull request cannot be found is not sent back, since the Worker would be sent to no review.
pub(super) fn pr_pointer(setup: &Setup, task: &Task) -> Result<String, String> {
    let number = if let Some(number) = task.pr {
        number
    } else {
        let clone = crate::worker_clone::clone_dir(&setup.here.organizer_root, task.worker);
        let branch = task
            .branch
            .clone()
            .or_else(|| crate::tasks::io::github::current_branch(&clone))
            .ok_or_else(|| no_pr(task))?;
        let prs = prs_of_branch(&setup.here.root, &branch)?;
        prs.iter()
            .find(|pr| pr.state == "OPEN")
            .map(|pr| pr.number)
            .ok_or_else(|| no_pr(task))?
    };
    let address = origin_url(&setup.here.root)
        .map(|url| crate::worker_clone::comparable(&url))
        .map_or(String::new(), |place| format!(" (https://{place}/pull/{number})"));
    Ok(format!("PR #{number}{address}"))
}

fn no_pr(task: &Task) -> String {
    msg!(
        "tasks.reject_no_pr",
        "Issue {issue} の PR を見つけられない。OPEN の PR が無いか、branch を決められない。Worker に PR を開くよう伝えて（harness message send --to worker:{worker}）から差し戻すか、harness tasks withdraw {issue} で取り下げる",
        issue = task.issue.clone(),
        worker = task.worker
    )
}
