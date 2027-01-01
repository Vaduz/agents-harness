//! What `records adopt` says about a plan besides the records themselves: the cloud Workers, the approvals and the tasks (→ docs/decisions/records.md#クラウドの-worker-の記録も移し名前が重なるときは引き継がない).

use crate::external_text::one_line;
use crate::msg;
use crate::records::io::plan::Plan;

/// What there is to say about the approvals and the tasks of a plan.
pub fn notes(plan: &Plan) -> Vec<String> {
    let mut lines = Vec::new();
    if !plan.clouds.is_empty() {
        lines.push(msg!(
            "records.clouds_taken",
            "クラウドの Worker の記録も引き継ぐ: {names}。",
            names = plan.clouds.join(", ")
        ));
    }
    if plan.found.counts.schedule > 0 {
        lines.push(if plan.certain() {
            msg!("records.approvals_taken", "予定の承認も引き継ぐ。")
        } else {
            msg!(
                "records.approvals_left",
                "この clone のものと確定できないので、予定の承認は引き継がない。依頼は harness schedule approve で承認し直す。"
            )
        });
    }
    for (task, now) in &plan.hidden {
        lines.push(msg!(
            "records.hidden_task",
            "{clone} の Issue {issue}（{phase}）は、同じ clone に後の割り当て（Issue {now}）があるので、一覧に出ない。",
            clone = one_line(&task.clone),
            issue = one_line(&task.issue),
            phase = task.phase.label(),
            now = one_line(now)
        ));
    }
    for task in &plan.missing {
        lines.push(msg!(
            "records.missing_clone",
            "{clone} の Issue {issue}（{phase}）の clone は、この clone の隣に無い。",
            clone = one_line(&task.clone),
            issue = one_line(&task.issue),
            phase = task.phase.label()
        ));
    }
    lines
}
