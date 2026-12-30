//! What `workers open` prints: the plan, with the candidates and the mark of the one the task log holds.

use crate::msg;

use super::open::Plan;
use super::previous::Candidate;

fn list_separator() -> String {
    msg!("workers.list_separator", "・")
}

/// A candidate as one line: the id, the name, the last state, when it changed, and whether the transcript is there, with the mark of the one the task log holds.
pub(super) fn candidate_line(candidate: &Candidate, chosen: Option<&str>, logged: &[String], theirs: bool) -> String {
    let when = crate::clock::local(candidate.updated_ms / 1000, ' ');
    let mut marks = Vec::new();
    if chosen == Some(candidate.id.as_str()) {
        marks.push(msg!("workers.open_mark_chosen", "開く"));
    }
    if logged.contains(&candidate.id) {
        marks.push(msg!("workers.open_mark_logged", "担当の記録の会話"));
    }
    if theirs {
        marks.push(msg!(
            "workers.open_mark_theirs",
            "このパスを使っていた別のリポジトリの会話"
        ));
    }
    msg!(
        "workers.open_candidate",
        "{id}・名前 {name}・最後の状態 {status}・会話の記録の更新 {when}{marks}",
        id = candidate.id,
        name = candidate.name.as_deref().unwrap_or("-"),
        status = candidate.status.as_deref().unwrap_or("-"),
        when = when,
        marks = if marks.is_empty() {
            String::new()
        } else {
            format!("・{}", marks.join(&list_separator()))
        }
    )
}

/// How many candidates are listed before the rest is counted. The one to open and the ones the task log holds are always listed.
const LISTED: usize = 10;

/// The lines of the plan.
fn plan_lines(plan: &Plan) -> Vec<String> {
    let mut lines = vec![msg!(
        "workers.plan_open",
        "開く Worker: 番号 {number}（clone {clone}・担当 {task}）",
        number = plan.number,
        clone = plan.clone.display(),
        task = plan.task
    )];
    lines.push(match &plan.chosen {
        Some(id) => msg!("workers.plan_conversation", "会話: 前の会話 {id} を続ける", id = id),
        None => msg!("workers.plan_new", "会話: 新しい会話で開く"),
    });
    if plan
        .chosen
        .as_ref()
        .is_some_and(|id| plan.theirs.contains(&format!("claude-{id}")))
    {
        lines.push(msg!(
            "workers.plan_theirs_warning",
            "注意: この会話は、このパスを使っていた別のリポジトリの記録にある。続けると、そのリポジトリの会話の内容がこの作業に入る"
        ));
    }
    if plan.candidates_read {
        lines.extend(candidate_lines(plan));
    }
    lines.extend(super::pane_steps::plan_tail(&plan.placement, &plan.source, &plan.line));
    lines
}

/// The candidates (the newest `LISTED`, and the ones to open and the task log holds even when older, with the count of the rest) and whether the task log's conversation is among them.
fn candidate_lines(plan: &Plan) -> Vec<String> {
    let mut lines = Vec::new();
    if plan.found.is_empty() {
        lines.push(msg!("workers.plan_no_candidates", "候補: 無し（指定した id で開く）"));
    } else {
        lines.push(msg!("workers.plan_candidates", "候補（新しい順）:"));
        let mut hidden = 0;
        for (index, candidate) in plan.found.iter().enumerate() {
            let marked = plan.chosen.as_deref() == Some(candidate.id.as_str()) || plan.logged.contains(&candidate.id);
            if index < LISTED || marked {
                lines.push(format!(
                    "  {}",
                    candidate_line(
                        candidate,
                        plan.chosen.as_deref(),
                        &plan.logged,
                        plan.theirs.contains(&format!("claude-{}", candidate.id))
                    )
                ));
            } else {
                hidden += 1;
            }
        }
        if hidden > 0 {
            lines.push(msg!(
                "workers.plan_candidates_rest",
                "  ほか {count} 件（指定するときは --resume <会話の id>）",
                count = hidden
            ));
        }
    }
    if plan.logged.is_empty() {
        lines.push(msg!(
            "workers.plan_logged_none",
            "担当の記録: 会話の id を持たない（割り当ても報告も）"
        ));
    } else if !plan.found.iter().any(|candidate| plan.logged.contains(&candidate.id)) {
        lines.push(msg!(
            "workers.plan_logged_absent",
            "担当の記録: 記録が持つ会話（{ids}）は、どの候補にも無い",
            ids = plan.logged.join(&list_separator())
        ));
    } else if !plan.chosen.as_ref().is_some_and(|id| plan.logged.contains(id)) {
        lines.push(msg!(
            "workers.plan_logged_other",
            "担当の記録: 開く会話は、記録が持つ会話（{ids}）のどれとも違う",
            ids = plan.logged.join(&list_separator())
        ));
    }
    lines
}

pub(super) fn show(plan: &Plan) {
    for line in plan_lines(plan) {
        println!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workers::limits::Placement;
    use std::path::PathBuf;

    const A: &str = "11111111-1111-4111-8111-111111111111";

    fn id(n: usize) -> String {
        format!("{n:08x}-1111-4111-8111-111111111111")
    }

    fn plan(count: usize, chosen: Option<String>, logged: Vec<String>) -> Plan {
        Plan {
            number: 2,
            clone: PathBuf::from("/w/repo2"),
            agent: "claude".into(),
            task: "Issue 1（作業中）".into(),
            theirs: std::collections::BTreeSet::from([format!("claude-{}", id(2))]),
            placement: Placement::NewWindow { name: "workers".into() },
            source: "設定".into(),
            line: "claude".into(),
            copy: Vec::new(),
            found: (1..=count)
                .map(|n| Candidate {
                    id: id(n),
                    name: None,
                    status: None,
                    updated_ms: 1_000_000 - i64::try_from(n).unwrap(),
                })
                .collect(),
            chosen,
            logged,
            candidates_read: true,
        }
    }

    #[test]
    fn the_task_logs_conversation_is_marked_or_the_lines_say_none_matches() {
        // Passing: the log's conversation is the one to open, so it is marked and nothing says it differs.
        let text = plan_lines(&plan(2, Some(id(1)), vec![id(1)])).join("\n");
        assert!(
            text.contains("担当の記録の会話") && !text.contains("のどれとも違う") && !text.contains("どの候補にも無い"),
            "{text}"
        );
        // Failing: it is a candidate but not the newest (the mark is on that one, and the lines say the one to open differs); it is no candidate; the log holds none.
        let text = plan_lines(&plan(3, Some(id(1)), vec![id(3)])).join("\n");
        assert!(
            text.contains("担当の記録の会話") && text.contains("のどれとも違う"),
            "{text}"
        );
        let text = plan_lines(&plan(2, Some(id(1)), vec![A.to_string()])).join("\n");
        assert!(
            text.contains("どの候補にも無い") && !text.contains("担当の記録の会話"),
            "{text}"
        );
        let text = plan_lines(&plan(2, Some(id(1)), Vec::new())).join("\n");
        assert!(text.contains("会話の id を持たない"), "{text}");
    }

    #[test]
    fn a_conversation_of_another_repository_is_marked_and_opening_it_warns() {
        // The plan holds two candidates, and the second is another repository's (the fixture).
        let text = plan_lines(&plan(2, Some(id(1)), Vec::new())).join("\n");
        let line = |n: usize| {
            text.lines()
                .find(|line| line.starts_with(&format!("  {}", id(n))))
                .unwrap()
        };
        assert!(
            line(2).contains("別のリポジトリ") && !line(1).contains("別のリポジトリ"),
            "{text}"
        );
        assert!(!text.contains("注意:"), "{text}");
        // Given by hand, it opens with a warning.
        let text = plan_lines(&plan(2, Some(id(2)), Vec::new())).join("\n");
        assert!(
            text.contains("注意:") && text.contains("内容がこの作業に入る"),
            "{text}"
        );
    }

    #[test]
    fn the_list_shows_the_newest_ten_the_marked_ones_and_the_count_of_the_rest() {
        let ids = |text: &str| (1..=15).filter(|n| text.contains(&id(*n))).collect::<Vec<_>>();
        // 15 candidates, the log's one is the 13th: ten, that one and "4 more" (15 - 10 - 1).
        let text = plan_lines(&plan(15, Some(id(1)), vec![id(13)])).join("\n");
        assert_eq!(ids(&text), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13], "{text}");
        assert!(text.contains("ほか 4 件"), "{text}");
        // Passing: ten or fewer list all and count nothing.
        let text = plan_lines(&plan(10, Some(id(1)), Vec::new())).join("\n");
        assert_eq!(ids(&text).len(), 10, "{text}");
        assert!(!text.contains("ほか"), "{text}");
    }
}
