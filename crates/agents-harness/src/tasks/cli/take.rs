//! `harness tasks take <Issue>`: reads what a cloud Worker wrote on the Issue for the last message it was sent, and records a report that passes what `report` checks (→ docs/decisions/tasks.md#クラウドの-worker-の担当は同じ記録に持ち報告は-issue-の-comment-から取り込む).
//!
//! The comment is data: nothing is taken from it but the fields of the block, and what is shown is cleaned of what a terminal would act on.

use std::path::Path;
use std::time::{Duration, Instant};

use super::organizer::{event, organizer_setup};
use super::session::{Setup, plan, refused};
use super::take_question::{asked, blocks_of, is_new, remember, seen, shown};
use crate::external_text::one_line;
use crate::iso;
use crate::msg;
use crate::tasks::core::cloud::{Kind as Said, Report, is_cloud, safe_branch};
use crate::tasks::core::event::Kind;
use crate::tasks::core::pr::{Follows, Judged, ReportFacts, judge_report};
use crate::tasks::core::state::{Phase, Task, by_issue, fold};
use crate::tasks::io::github::{comments_since, default_branch, holds_default, prs_of_branch, remote_branch_oid};

/// Seconds between two looks.
const INTERVAL: u64 = 60;
/// How far before the message comments are asked for: this machine's clock and GitHub's may differ, and the mark tells the messages apart.
const CLOCK_SLACK_MS: i64 = 3_600_000;
/// The longest summary kept in the record.
const SUMMARY_MAX: usize = 500;

const NOTHING_YET: i32 = 3;

pub fn take(issue: &str, minutes: u64, check: bool) -> i32 {
    let setup = match organizer_setup("take", check) {
        Ok(setup) => setup,
        Err(why) => return refused(&why),
    };
    match run(&setup, issue, minutes, check) {
        Ok(code) => code,
        Err(why) => refused(&why),
    }
}

/// The working task of a cloud Worker that holds `issue`.
fn cloud_task(events: &[crate::tasks::core::event::Event], issue: &str) -> Result<Task, String> {
    let tasks = fold(events);
    let task = by_issue(&tasks, issue, &[Phase::Working]).map_err(|refusal| refusal.text())?;
    if is_cloud(&task.clone) {
        Ok(task.clone())
    } else {
        Err(msg!(
            "tasks.take_not_cloud",
            "Issue {issue} の担当は {clone} で、クラウドの Worker ではない（このマシンの Worker は harness tasks report で報告する）",
            issue = issue,
            clone = task.clone.clone()
        ))
    }
}

/// The id of the last message sent for the task.
fn mark_of(task: &Task) -> String {
    task.rejected_message
        .clone()
        .or_else(|| task.assigned_message.clone())
        .unwrap_or_default()
}

fn run(setup: &Setup, issue: &str, minutes: u64, check: bool) -> Result<i32, String> {
    let root = &setup.here.root;
    let started = Instant::now();
    let limit = Duration::from_secs(minutes.saturating_mul(60));
    loop {
        let task = cloud_task(&setup.log.read().0, issue)?;
        let mark = mark_of(&task);
        let comments = comments_since(root, number_of_issue(issue)?, &since_of(&task));
        let mut found = comments
            .as_ref()
            .map_or_else(|_| Vec::new(), |comments| blocks_of(comments, &mark, issue));
        let count = found.len();
        match found.pop() {
            Some(Err(_)) => {
                return Err(msg!(
                    "tasks.take_broken",
                    "Issue {issue} の comment の報告のブロックが、書いた時の内容でないか、読めない。Worker に書き直させる（harness tasks reject {issue} --reason <1 行>）",
                    issue = issue
                ));
            }
            Some(Ok(report)) if report.kind == Said::Report => return record(setup, &task, &report, check),
            // A question that was shown before is not what is waited for: after the answer, the next block is.
            Some(Ok(asking)) if is_new(minutes, count, seen(setup, issue, &mark)) => {
                if !check {
                    remember(setup, issue, &mark, count)?;
                }
                return Ok(asked(setup, &task, &asking));
            }
            _ => {}
        }
        if started.elapsed() >= limit {
            if let Err(why) = comments {
                return Ok(unchecked(&why));
            }
            println!(
                "{}",
                msg!(
                    "tasks.take_nothing",
                    "Issue {issue} の {name} からは、まだ何も届いていない",
                    issue = issue,
                    name = task.clone.clone()
                )
            );
            return Ok(NOTHING_YET);
        }
        std::thread::sleep(Duration::from_secs(INTERVAL));
    }
}

/// Whether the report the cloud Worker wrote for the last message is one `take` does not accept: only then may `reject` send a task that is working back. Err says why it may not.
pub(super) fn refused_report(setup: &Setup, task: &Task) -> Result<(), String> {
    let root = &setup.here.root;
    let issue = task.issue.as_str();
    let mark = mark_of(task);
    let comments = comments_since(root, number_of_issue(issue)?, &since_of(task))?;
    match blocks_of(&comments, &mark, issue).pop() {
        Some(Err(_)) => Ok(()),
        Some(Ok(report)) if report.kind == Said::Report => match judged(root, issue, &report) {
            Err(Unpassed::Refused(_)) => Ok(()),
            Err(Unpassed::Unchecked(why)) => Err(why),
            Ok(_) => Err(msg!(
                "tasks.reject_passes",
                "Issue {issue} の報告は受け付けられる。harness tasks take {issue} で取り込んでから差し戻す",
                issue = issue
            )),
        },
        _ => Err(msg!(
            "tasks.reject_nothing_refused",
            "Issue {issue} には、take が受け付けなかった報告が無い。質問への返事は、harness tasks take {issue} が表示する行で送る",
            issue = issue
        )),
    }
}

fn number_of_issue(issue: &str) -> Result<u64, String> {
    issue.parse::<u64>().map_err(|_| {
        msg!(
            "tasks.cloud_issue_number",
            "クラウドの Worker に割り当てる Issue は、GitHub の番号で書く"
        )
    })
}

/// From when the comments are asked for.
fn since_of(task: &Task) -> String {
    iso::parse(&task.since).map_or_else(|| task.since.clone(), |at| iso::format(at - CLOCK_SLACK_MS))
}

/// GitHub or git could not be asked: nothing here says the report is wrong.
fn unchecked(why: &str) -> i32 {
    eprintln!(
        "{}",
        msg!(
            "tasks.take_unchecked",
            "報告を確認できなかったので、記録していない: {why}。後でもう一度実行する",
            why = why
        )
    );
    NOTHING_YET
}

/// Why a report is not taken in: it does not pass what `report` checks, or this machine could not check it.
enum Unpassed {
    Refused(String),
    Unchecked(String),
}

impl From<String> for Unpassed {
    fn from(why: String) -> Unpassed {
        Unpassed::Unchecked(why)
    }
}

/// What `report` checks, as far as it is seen from this clone.
fn judged(root: &Path, issue: &str, report: &Report) -> Result<Judged, Unpassed> {
    if !safe_branch(&report.branch) {
        return Err(Unpassed::Refused(msg!(
            "tasks.take_branch",
            "報告の branch の名前が使えない形である"
        )));
    }
    let default = default_branch(root)?;
    let branch = report.branch.as_str();
    let pushed = remote_branch_oid(root, branch)?;
    let is_pushed = branch != default && pushed.as_deref() == Some(report.commit.as_str());
    let follows = if is_pushed {
        holds_default(root, &default, branch, &report.commit)?
    } else {
        Follows::Yes
    };
    let prs = if is_pushed {
        prs_of_branch(root, branch)?
    } else {
        Vec::new()
    };
    judge_report(&ReportFacts {
        issue,
        branch: Some(branch),
        default_branch: &default,
        head: &report.commit,
        remote_head: pushed.as_deref(),
        follows,
        prs: Some(&prs),
    })
    .map_err(Unpassed::Refused)
}

fn record(setup: &Setup, task: &Task, report: &Report, check: bool) -> Result<i32, String> {
    let issue = task.issue.as_str();
    let judged = match judged(&setup.here.root, issue, report) {
        Ok(judged) => judged,
        Err(Unpassed::Refused(why)) => {
            return Err(msg!(
                "tasks.take_refused",
                "報告を受け付けない: {why}\n直させるには harness tasks reject {issue} --reason <1 行> で返す",
                why = why,
                issue = issue
            ));
        }
        Err(Unpassed::Unchecked(why)) => return Ok(unchecked(&why)),
    };
    let commit: String = report.commit.chars().take(12).collect();
    if check {
        return Ok(plan(&msg!(
            "tasks.check_take",
            "記録に reported を足す: Issue {issue}（{name}、commit {commit}、PR #{pr}）",
            issue = issue,
            name = task.clone.clone(),
            commit = commit,
            pr = judged.pr.unwrap_or_default()
        )));
    }
    let held = setup.log.hold()?;
    // Read again under the lock: a message sent while GitHub was asked makes this report an old one.
    let now = cloud_task(&held.read().0, issue)?;
    if now.clone != task.clone || mark_of(&now) != report.mark {
        return Err(msg!(
            "tasks.take_moved",
            "確認の間に担当が変わったので、記録しない。もう一度実行する"
        ));
    }
    let summary: String = one_line(&report.summary).chars().take(SUMMARY_MAX).collect();
    let line = event(
        setup,
        &task.clone,
        task.worker,
        issue,
        Kind::Reported {
            commit: commit.clone(),
            message: Some(report.mark.clone()),
            summary: Some(summary).filter(|text| !text.is_empty()),
            pr: judged.pr,
            branch: Some(judged.branch),
        },
    );
    held.append(&line)?;
    println!(
        "{}",
        msg!(
            "tasks.taken",
            "報告を記録した: Issue {issue}（{name}、commit {commit}、PR #{pr}）",
            issue = issue,
            name = task.clone.clone(),
            commit = commit,
            pr = judged.pr.unwrap_or_default()
        )
    );
    for line in shown(report) {
        println!("{line}");
    }
    Ok(0)
}
