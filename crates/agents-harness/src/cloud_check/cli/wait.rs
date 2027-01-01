//! `harness cloud-check wait`: looks for the result of the last request until it is there or the time is over, and says what it is. The Organizer runs it in the background, so no turn of a session is spent looking.

use std::time::{Duration, Instant};

use crate::cloud_check::core::judge::{Comment, Expected, Verdict, judge};
use crate::cloud_check::core::result::{RunResult, Step};
use crate::cloud_check::io::store::Request;
use crate::iso;
use crate::msg;
use crate::tasks::cli::session::setup;
use crate::tasks::io::github::comments_since;

/// Seconds between two looks.
const INTERVAL: u64 = 60;
/// How far before the request comments are asked for: this machine's clock and GitHub's may differ, and the nonce tells the runs apart.
const CLOCK_SLACK_MS: i64 = 3_600_000;

pub fn wait(issue: &str, minutes: u64) -> i32 {
    match look(issue, minutes) {
        Ok((code, text)) => {
            println!("{text}");
            code
        }
        // Not 1: nothing here says a command of the pull request failed, so the Organizer must not send the work back for it.
        Err(why) => {
            eprintln!("{why}");
            3
        }
    }
}

fn no_result(why: &str) -> (i32, String) {
    (
        3,
        msg!(
            "cloud_check.no_result",
            "有効な結果が無い（{why}）。成功と扱わず、このマシンでチェックを実行する",
            why = why
        ),
    )
}

fn look(issue: &str, minutes: u64) -> Result<(i32, String), String> {
    let store = super::session::store()?;
    let setup = setup()?;
    let root = setup.here.root.clone();
    let request = store.read(issue).ok_or_else(|| {
        msg!(
            "cloud_check.no_request",
            "Issue {issue} の依頼の記録が無い。先に harness cloud-check request {issue} を実行する",
            issue = issue
        )
    })?;
    let expected = Expected {
        nonce: request.nonce.clone(),
        commit: request.commit.clone(),
        steps: request.steps.clone(),
    };
    let since = iso::format(request.asked_ms - CLOCK_SLACK_MS);
    let started = Instant::now();
    loop {
        let comments = comments_since(&root, request.pr, &since);
        let verdict = comments.as_ref().ok().map(|found| {
            let found: Vec<Comment> = found
                .iter()
                .map(|(association, body)| Comment {
                    association: association.clone(),
                    body: body.clone(),
                })
                .collect();
            judge(&expected, &found)
        });
        // A report made after the request makes the result one of an older commit.
        let moved = super::request::reported_task(&setup, issue)
            .is_ok_and(|task| task.commit.is_some_and(|commit| !request.commit.starts_with(&commit)));
        if moved {
            return Ok(no_result(&msg!(
                "cloud_check.report_moved",
                "依頼の後に、別の commit が報告された"
            )));
        }
        match verdict {
            Some(Verdict::Passed(result)) => return Ok((0, passed(&request, &result))),
            Some(Verdict::Failed(result)) => return Ok((1, failed(&request, &result))),
            Some(Verdict::Invalid(why)) => return Ok(no_result(&why)),
            Some(Verdict::Pending) | None => {}
        }
        if started.elapsed() >= Duration::from_secs(minutes.saturating_mul(60)) {
            let why = comments.err().unwrap_or_else(|| {
                msg!(
                    "cloud_check.timed_out",
                    "{minutes} 分の間に結果が PR に届かなかった",
                    minutes = minutes
                )
            });
            return Ok(no_result(&why));
        }
        std::thread::sleep(Duration::from_secs(INTERVAL));
    }
}

fn step_lines(step: &Step) -> Vec<String> {
    let mut lines = vec![msg!(
        "cloud_check.step",
        "終了コード {exit}（{seconds} 秒）: {command}",
        exit = step.exit,
        seconds = step.seconds,
        command = step.command.clone()
    )];
    lines.extend(step.not_run.iter().map(|line| format!("  {line}")));
    lines.extend(step.tail.iter().map(|line| format!("  | {line}")));
    lines
}

fn report(head: String, request: &Request, result: &RunResult) -> String {
    let mut lines = vec![
        head,
        msg!(
            "cloud_check.result_of",
            "PR #{pr} の commit {commit}（root: {root}）",
            pr = request.pr,
            commit = request.commit.clone(),
            root = result.root.clone()
        ),
    ];
    lines.extend(result.steps.iter().flat_map(step_lines));
    lines.join("\n")
}

fn passed(request: &Request, result: &RunResult) -> String {
    report(msg!("cloud_check.passed", "成功"), request, result)
}

fn failed(request: &Request, result: &RunResult) -> String {
    report(msg!("cloud_check.failed", "失敗"), request, result)
}
