//! What `records adopt` says about a plan besides the records themselves: the cloud Workers, the approvals and the tasks (→ docs/decisions/records.md#クラウドの-worker-の記録も移し名前が重なる分は移さない).

use crate::external_text::one_line;
use crate::msg;
use crate::records::io::plan::Plan;

/// What there is to say about the cloud Workers of a plan. `set` is the set under `set-aside/` that holds the records not taken; `--check` has none yet.
fn cloud_notes(plan: &Plan, set: Option<&str>) -> Vec<String> {
    let mut lines = Vec::new();
    if !plan.clouds.is_empty() {
        lines.push(msg!(
            "records.clouds_taken",
            "クラウドの Worker の記録も引き継ぐ: {names}。",
            names = plan.clouds.join(", ")
        ));
    }
    for (name, issue) in &plan.clouds_left {
        let kept = match set {
            Some(set) => format!("set-aside/{set}/cloud-workers/{name}.json"),
            None => "set-aside/".to_string(),
        };
        lines.push(msg!(
            "records.cloud_left",
            "{name} の記録は引き継がない（ここに同じ名前の記録がある）。{kept} に残る。引き継ぐには、この引き継ぎを取り消し、harness workers remove --worker {name} の後に、もう一度引き継ぐ。",
            name = name,
            kept = kept
        ));
        if let Some(issue) = issue {
            lines.push(msg!(
                "records.cloud_left_task",
                "担当の記録は合わせるので、Issue {issue} は、ここの {name} のセッションの担当として表示される。そのセッションは、この Issue を受け取っていない。harness tasks withdraw {issue} で取り下げるか、上の手順で引き継ぎ直す。",
                issue = one_line(issue),
                name = name
            ));
        }
    }
    lines
}

/// What there is to say about the approvals and the tasks of a plan.
pub fn notes(plan: &Plan, set: Option<&str>) -> Vec<String> {
    let mut lines = cloud_notes(plan, set);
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
