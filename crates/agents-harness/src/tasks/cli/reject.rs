//! `harness tasks reject`: the Worker's report is sent back with the reason (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る). For a Worker in a cloud session, see `crates/agents-harness/src/tasks/cli/cloud.rs`.

use super::args::Common;
use super::organizer::{event, organizer_setup};
use super::pointer::pr_pointer;
use super::session::{Setup, body_with, message_language, not_recorded, plan, refused, send_failed};
use crate::message::cli::send::report as print_sent;
use crate::tasks::core::cloud::{is_cloud, is_mark};
use crate::tasks::core::event::Kind;
use crate::tasks::core::flow::Flow;
use crate::tasks::core::state::{Phase, Task, by_issue, fold};
use crate::{msg, msg_in};

/// The message of a rejection: sent to the Worker's live session (or, for `--record-only`, the id that was given). Err is the exit code the command ends with (a stop, or the plan of `--check`).
fn send_rejection(setup: &mut Setup, task: &Task, reason: &str, common: &Common) -> Result<String, i32> {
    let issue = task.issue.as_str();
    if let Some(id) = common.record_only.as_deref() {
        return Ok(id.to_string());
    }
    let target = match setup.target(&format!("worker:{}", task.worker)) {
        Ok(target) => target,
        Err(why) => return Err(refused(&why)),
    };
    let lang = message_language();
    let own = if task.flow == Flow::Pr {
        let pointer = match pr_pointer(setup, task) {
            Ok(pointer) => pointer,
            Err(why) => return Err(refused(&why)),
        };
        msg_in!(
            lang,
            "tasks.reject_body_pr",
            "Issue {issue} の報告を差し戻す。{pointer} の review の comment を読む: {reason}",
            issue = issue,
            pointer = pointer,
            reason = reason
        )
    } else {
        msg_in!(
            lang,
            "tasks.reject_body",
            "Issue {issue} の報告を差し戻す: {reason}",
            issue = issue,
            reason = reason
        )
    };
    let body = match body_with(&own, common) {
        Ok(body) => body,
        Err(why) => return Err(refused(&why)),
    };
    if common.check {
        return Err(plan(&msg!(
            "tasks.check_reject",
            "差し戻す: Issue {issue}（{clone}、セッション {session}）。理由 {reason}。メッセージを送り、記録に rejected を足す",
            issue = issue,
            clone = task.clone,
            session = target.ident,
            reason = reason
        )));
    }
    let (message, outcome) = match setup.tell(&target, body, None) {
        Ok(done) => done,
        Err(why) => return Err(send_failed(&why)),
    };
    print_sent(&outcome, &message);
    Ok(message.id)
}

/// `harness tasks reject`: the Worker's report is sent back with the reason; the Worker is told and the task is working again.
pub fn reject(issue: &str, reason: &str, common: &Common) -> i32 {
    let mut setup = match organizer_setup("reject", common.check) {
        Ok(setup) => setup,
        Err(why) => return refused(&why),
    };
    let log = setup.log.clone();
    let held = match log.hold() {
        Ok(held) => held,
        Err(why) => return refused(&why),
    };
    let tasks = fold(&held.read().0);
    // A cloud Worker is sent back while working too, when `take` refused its report (`crates/agents-harness/src/tasks/cli/cloud.rs`).
    match by_issue(&tasks, issue, &[Phase::Working, Phase::Reported]) {
        Ok(task) if is_cloud(&task.clone) => return super::cloud::reject(&setup, &held, task, reason, common),
        _ => {}
    }
    let task = match by_issue(&tasks, issue, &[Phase::Reported]) {
        Ok(task) => task.clone(),
        Err(refusal) => return refused(&refusal.text()),
    };
    if common.record_only.as_deref().is_some_and(is_mark) {
        return refused(&msg!(
            "tasks.mark_for_clone",
            "--record-only の値がクラウドの Worker の mark である"
        ));
    }
    let message = match send_rejection(&mut setup, &task, reason, common) {
        Ok(id) => id,
        Err(code) => return code,
    };
    // Only `--record-only` reaches this with `--check`: the plan of a send returned above.
    if common.check {
        return plan(&msg!(
            "tasks.check_record_rejected",
            "記録だけを足す: Issue {issue} の rejected（メッセージ {id}）",
            issue = issue,
            id = message
        ));
    }
    let line = event(
        &setup,
        &task.clone,
        task.worker,
        issue,
        Kind::Rejected {
            reason: reason.to_string(),
            message: Some(message.clone()),
        },
    );
    if let Err(why) = held.append(&line) {
        let mend = format!("harness tasks reject {issue} --reason '{reason}' --record-only {message}");
        return not_recorded(common, &message, &why, &mend);
    }
    println!(
        "{}",
        msg!(
            "tasks.rejected",
            "差し戻しを記録した: Issue {issue}（{clone}）は作業中に戻る",
            issue = issue,
            clone = task.clone
        )
    );
    0
}
