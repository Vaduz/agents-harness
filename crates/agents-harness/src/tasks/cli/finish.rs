//! The verbs an Organizer types that only write the record: `accept` and `withdraw` (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る). `accept` then runs the `task_accept` phase.

use super::organizer::{event, organizer_setup};
use super::phase::after_finish;
use super::session::plan;
use super::session::refused;
use crate::msg;
use crate::tasks::core::cloud::is_cloud;
use crate::tasks::core::event::Kind;
use crate::tasks::core::flow::Flow;
use crate::tasks::core::pr::{PrView, refuse_accept};
use crate::tasks::core::state::{Phase, Task, by_issue, fold};
use crate::tasks::io::github::{pr_by_number, prs_of_branch, remote_has_branch};
use crate::tasks::io::reset::{Outcome, reset};

/// `harness tasks accept` and `withdraw`: a record with no message. `accept` takes a reported task; `withdraw` takes any open one, so the Organizer can move the Issue to another clone.
pub fn finish(issue: &str, withdraw: Option<Option<String>>, check: bool, head: Option<&str>) -> i32 {
    let verb = if withdraw.is_some() { "withdraw" } else { "accept" };
    let setup = match organizer_setup(verb, check) {
        Ok(setup) => setup,
        Err(why) => return refused(&why),
    };
    let log = setup.log.clone();
    let held = match log.hold() {
        Ok(held) => held,
        Err(why) => return refused(&why),
    };
    let phases: &[Phase] = if withdraw.is_some() {
        &[Phase::Working, Phase::Reported]
    } else {
        &[Phase::Reported]
    };
    let tasks = fold(&held.read().0);
    let task = match by_issue(&tasks, issue, phases) {
        Ok(task) => task.clone(),
        Err(refusal) => return refused(&refusal.text()),
    };
    // In the PR flow an acceptance needs the pull request merged, at the head that was reported. It is read from GitHub under the lock, since the answer decides what is written.
    let merged = if verb == "accept" && task.flow == Flow::Pr {
        match merged_pr(&setup, &task, head) {
            Ok(pr) => Some(pr),
            Err(why) => return refused(&why),
        }
    } else if head.is_some() {
        // `--head` is compared with the head GitHub reports; the push flow never asks GitHub, so the value could not be checked.
        return refused(&msg!(
            "tasks.head_push_flow",
            "--head は PR の形の担当だけが取る（Issue {issue} は push の形で、GitHub に問わない）",
            issue = issue
        ));
    } else {
        None
    };
    if check {
        return plan(&msg!(
            "tasks.check_finish",
            "記録に {verb} を足す: Issue {issue}（{clone}）",
            verb = verb,
            issue = issue,
            clone = task.clone
        ))
        .max(after_finish(&setup, &task, verb, true));
    }
    let kind = match withdraw {
        Some(reason) => Kind::Withdrawn { reason },
        None => Kind::Accepted,
    };
    if let Err(why) = held.append(&event(&setup, &task.clone, task.worker, issue, kind)) {
        return refused(&why);
    }
    println!(
        "{}",
        if verb == "accept" {
            msg!(
                "tasks.accepted",
                "受け入れを記録した: Issue {issue}（{clone}）は終了",
                issue = issue,
                clone = task.clone
            )
        } else {
            if is_cloud(&task.clone) {
                msg!(
                    "tasks.withdrawn_cloud",
                    "取り下げを記録した: Issue {issue}（{clone}）は終了。クラウドのセッションは止まらないので、push していない作業があるかをブラウザで確認する",
                    issue = issue,
                    clone = task.clone
                )
            } else {
                msg!(
                    "tasks.withdrawn",
                    "取り下げを記録した: Issue {issue}（{clone}）は終了。割り当て直す前に、clone に作業途中の変更が残っていないかを確認する",
                    issue = issue,
                    clone = task.clone
                )
            }
        }
    );
    drop(held);
    if let Some(pr) = &merged {
        reset_after_merge(&setup, &task, pr);
    }
    after_finish(&setup, &task, verb, false)
}

/// The pull request of the task, once it is merged at the head that was reported. Err is why the acceptance cannot be recorded.
fn merged_pr(setup: &super::session::Setup, task: &Task, head: Option<&str>) -> Result<PrView, String> {
    let root = &setup.here.root;
    let reported = task.commit.clone().unwrap_or_default();
    let pr = if let Some(number) = task.pr {
        pr_by_number(root, number)?
    } else {
        let clone = crate::worker_clone::clone_dir(&setup.here.organizer_root, task.worker);
        let branch = task
                .branch
                .clone()
                .or_else(|| crate::tasks::io::github::current_branch(&clone))
                .ok_or_else(|| {
                    msg!(
                        "tasks.accept_no_pr",
                        "Issue {issue} の PR を見つけられない。報告に PR の番号も branch も無く、Worker の clone は branch に居ない。Worker に PR を開くか PR の branch に切り替えるよう伝えて（harness message send --to worker:{worker}）から、もう一度受け入れる。受け入れないなら harness tasks withdraw {issue} で取り下げる",
                        issue = task.issue.clone(),
                        worker = task.worker
                    )
                })?;
        let mut found = prs_of_branch(root, &branch)?;
        found.sort_by_key(|pr| std::cmp::Reverse(pr.state == "MERGED"));
        found.into_iter().next().ok_or_else(|| {
            msg!(
                "tasks.accept_no_pr_for_branch",
                "branch {branch} の PR が無い。Worker に PR を開くよう伝えて（harness message send --to worker:{worker}）から、もう一度受け入れる。受け入れないなら harness tasks withdraw {issue} で取り下げる",
                branch = branch,
                worker = task.worker,
                issue = task.issue.clone()
            )
        })?
    };
    refuse_accept(&pr, &reported, &task.issue, head).map_or(Ok(pr), Err)
}

/// After the acceptance is recorded: the reset of the Worker's clone, and the word about a branch that is still on `origin` (the harness deletes no branch on GitHub; the Organizer types the line).
fn reset_after_merge(setup: &super::session::Setup, task: &Task, pr: &PrView) {
    // A cloud Worker has no clone here to bring back.
    let clone = crate::worker_clone::clone_dir(&setup.here.organizer_root, task.worker);
    let outcome = (!is_cloud(&task.clone)).then(|| reset(&clone, &pr.head_oid, task.branch.as_deref()));
    match outcome {
        None => {}
        Some(outcome) => match outcome {
            Outcome::Done { default, deleted } => println!(
                "{}",
                msg!(
                    "tasks.reset_done",
                    "Worker の clone を {default} の先頭に戻した（merge 済みの branch: {branch}）",
                    default = default,
                    branch = deleted.unwrap_or_else(|| "-".to_string())
                )
            ),
            Outcome::Left { why, lines } => {
                println!(
                    "{}",
                    msg!("tasks.reset_left", "Worker の clone は戻していない: {why}", why = why)
                );
                for line in lines {
                    println!("  {line}");
                }
            }
        },
    }
    if let Some(branch) = task
        .branch
        .as_ref()
        .filter(|branch| remote_has_branch(&setup.here.root, branch).unwrap_or(false))
    {
        println!(
            "{}",
            msg!(
                "tasks.remote_branch_left",
                "origin に branch {branch} が残っている。削除するなら Organizer が次を実行する: git push origin --delete {branch}",
                branch = branch.clone()
            )
        );
    }
}
