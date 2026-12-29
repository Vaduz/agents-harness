//! The sentence a Worker's SessionStart hook puts into the context: which Issue the clone holds, how far it has come, since when, and why the last report was sent back.
//!
//! A restarted session or a compacted conversation has only the conversation record to know its task from; this puts the task, as the machine has it, in front of it (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).

use super::state::{Phase, Task};
use crate::msg;

/// The sentence for a task that is not done; None for a done one (nothing is held).
pub fn session_note(task: &Task) -> Option<String> {
    let reason = task.reason.as_ref().map_or(String::new(), |reason| {
        msg!(
            "tasks.note_reason",
            "直近の報告は差し戻された: {reason}。",
            reason = reason
        )
    });
    match task.phase {
        Phase::Working => Some(msg!(
            "tasks.note_working",
            "この clone（{clone}）の担当は Issue {issue}（作業中。{assigned} に割り当てられた）。{reason}割り当て（差し戻しの後は差し戻しも）の内容は harness tasks brief で読み直せる。終えたら、commit して push してから harness tasks report {issue} --summary '…' で報告する（--summary か --body-file が要る）。",
            clone = task.clone,
            issue = task.issue,
            assigned = task.assigned_at,
            reason = reason
        )),
        Phase::Reported => Some(msg!(
            "tasks.note_reported",
            "この clone（{clone}）の担当は Issue {issue}（{since} に報告済み）。Organizer が受け入れるか差し戻すのを待っている。次の割り当てまで、新しい作業は始めない。",
            clone = task.clone,
            issue = task.issue,
            since = task.since
        )),
        Phase::Done => None,
    }
}

/// A word that a Worker types into a command line or a sentence, kept to the characters a clone name and an Issue label are made of: letters and digits (of any
/// script), `-`, `_`, `.`, `#` and `/`. Anything else (a control character, a quote, a space) is dropped, so that a name written by someone else cannot reach the terminal as one.
fn plain(word: &str) -> String {
    word.chars()
        .filter(|ch| ch.is_alphanumeric() || "-_.#/".contains(*ch))
        .collect()
}

/// The first input of a new conversation in a clone whose task is being worked (`Working`): where the task is, the command that reads what it was handed over with (`harness tasks brief`), and that the session starts on its own. None for any other phase, so a clone with nothing to work on keeps the launch line it had
/// (→ docs/decisions/restart.md#作業中の担当を持つ-clone-の新しい会話には担当を言う最初の入力を渡す).
///
/// It is made from the record alone and holds no text that someone wrote (neither the body of a message, the conditions to start, nor the reason of a rejection) and no message id: those are read by the new session with `harness tasks brief`.
pub fn first_prompt(task: &Task) -> Option<String> {
    if task.phase != Phase::Working {
        return None;
    }
    Some(msg!(
        "tasks.first_prompt",
        "この clone（{clone}）の担当は Issue {issue}（作業中）です。harness tasks brief を実行して、割り当て（差し戻しの後は差し戻しも）の内容を読んでください。読めなければ、担当の Issue を読んでください。着手の条件に従って、自分から着手し、終えたら、commit して push してから harness tasks report {issue} --summary <1 行の要約> で報告してください（--summary か --body-file が要ります）。",
        clone = plain(&task.clone),
        issue = plain(&task.issue)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn task(phase: Phase, reason: Option<&str>) -> Task {
        Task {
            clone: "repo4".into(),
            worker: 4,
            issue: "656".into(),
            phase,
            assigned_at: "2026-11-10T03:00:00.000Z".into(),
            since: "2026-11-10T04:00:00.000Z".into(),
            session: None,
            assigned_message: None,
            rejected_message: None,
            reason: reason.map(str::to_string),
            alerted: BTreeSet::new(),
            flow: crate::tasks::core::flow::Flow::Push,
            merge_method: crate::tasks::core::flow::MergeMethod::Squash,
            commit: None,
            pr: None,
            branch: None,
        }
    }

    #[test]
    fn the_first_input_is_for_a_task_being_worked_and_names_the_command_and_no_message() {
        // Failing example (an input is made): a task being worked, also after a rejection; the input names the Issue and the commands, and holds no message id.
        // Passing examples (nothing): reported and done.
        let mut working = task(Phase::Working, None);
        working.assigned_message = Some("m-1a-b2".into());
        working.rejected_message = Some("m-3c-d4".into());
        for text in [
            first_prompt(&working).unwrap(),
            first_prompt(&task(Phase::Working, None)).unwrap(),
        ] {
            assert!(
                text.contains("Issue 656")
                    && text.contains("harness tasks brief")
                    && text.contains("harness tasks report"),
                "{text}"
            );
            assert!(text.contains("担当の Issue を読んでください"), "{text}");
            assert!(
                !text.contains("m-1a-b2") && !text.contains("m-3c-d4") && !text.contains("message read"),
                "{text}"
            );
        }
        assert_eq!(first_prompt(&task(Phase::Reported, None)), None);
        assert_eq!(first_prompt(&task(Phase::Done, None)), None);
    }

    #[test]
    fn what_someone_else_wrote_does_not_reach_the_first_input() {
        // Failing example: a clone name and an Issue label that hold a control character, a quote and a space, and a reason of a rejection. None of them is in the input.
        // Passing example: the plain names are kept as they are.
        let mut hostile = task(Phase::Working, Some("理由 \u{1b}[31m"));
        hostile.clone = "r4\u{1b}[2J'x y".into();
        hostile.issue = "6\n5\u{7}6\";rm".into();
        let text = first_prompt(&hostile).unwrap();
        assert!(
            !text.chars().any(|ch| ch.is_control() || ch == '\'' || ch == '"'),
            "{text:?}"
        );
        assert!(text.contains("Issue 656rm"), "{text}");
        assert!(!text.contains("理由"), "{text}");
        assert_eq!(plain("agents-harness4"), "agents-harness4");
        assert_eq!(plain("#label-1"), "#label-1");
    }

    #[test]
    fn the_note_names_the_issue_and_the_phase_and_the_reason_of_a_rejection_and_a_done_task_has_none() {
        let working = session_note(&task(Phase::Working, None)).unwrap();
        assert!(
            working.contains("Issue 656")
                && working.contains("作業中")
                && working.contains("harness tasks report")
                && working.contains("harness tasks brief"),
            "{working}"
        );
        assert!(!working.contains("差し戻された"), "{working}");
        let sent_back = session_note(&task(Phase::Working, Some("判定表が足りない"))).unwrap();
        assert!(sent_back.contains("差し戻された: 判定表が足りない"), "{sent_back}");
        let reported = session_note(&task(Phase::Reported, None)).unwrap();
        assert!(
            reported.contains("報告済み") && reported.contains("04:00"),
            "{reported}"
        );
        assert_eq!(session_note(&task(Phase::Done, None)), None);
    }
}
