//! `harness tasks brief`: the assignment of this clone's task, and the last rejection, as the messages that carried them (→ docs/decisions/tasks.md#担当の割り当ての文は-harness-tasks-brief-で読み直す).
//!
//! A new conversation after `restart --new` is not the one an assignment was addressed to, so `harness message read` does not show it (a message is the reader's own only), and a conversation that was compacted or resumed no
//! longer has the text. The task, which is tied to the clone, has the ids of the messages; this reads them from the store with no check of who they were addressed to, since they are the ones the record of this clone's task names, and writes nothing (not even that they were read).

use super::session::stop;
use crate::clone_place::here;
use crate::message::io::dirs;
use crate::message::io::store::Store;
use crate::msg;
use crate::records::io::access::{Use, access};
use crate::tasks::core::flow::Flow;
use crate::tasks::core::state::{Phase, Task, fold};
use crate::tasks::io::store::TaskLog;
use crate::worker_clone::Place;

/// One message as the brief shows it: the sender, the time, and the body between rules; or, when the store does not have it, that it is gone.
fn block(title: &str, id: &str, store: &Store) -> String {
    match store.read(id) {
        Some(message) => msg!(
            "tasks.brief_block",
            "{title}（送り手 {from}・{sent}）\n---\n{body}\n---",
            title = title,
            from = message.from,
            sent = message.sent_at,
            body = message.body.trim_end_matches('\n')
        ),
        None => msg!(
            "tasks.brief_gone",
            "{title}は、メッセージの保存先に無い。担当の Issue を読む。",
            title = title
        ),
    }
}

/// The line that says the task is in the PR flow, how it is merged, and which pull request it has.
fn flow_line(task: &Task) -> String {
    msg!(
        "tasks.brief_flow_pr",
        "流れは PR の形（merge は {method}）。branch で作業して push し、title が「type: 要約（#{issue}）」で本文に Fix #{issue} と書いた PR を出して報告する。既定のブランチへは push しない。PR {pr}・branch {branch}。",
        method = task.merge_method.as_str(),
        issue = task.issue.clone(),
        pr = task.pr.map_or_else(|| "-".to_string(), |number| format!("#{number}")),
        branch = task.branch.clone().unwrap_or_else(|| "-".to_string())
    )
}

/// The text of the brief for `task`: where the task is, and what carried it. None when the task is done (nothing is held).
pub fn text(task: &Task, store: &Store) -> Option<String> {
    if task.phase == Phase::Done {
        return None;
    }
    let mut parts = vec![msg!(
        "tasks.brief_head",
        "この clone（{clone}）の担当は Issue {issue}（{phase}。{assigned} に割り当てられた）。",
        clone = task.clone,
        issue = task.issue,
        phase = task.phase.label(),
        assigned = task.assigned_at
    )];
    if task.flow == Flow::Pr {
        parts.push(flow_line(task));
    }
    match &task.assigned_message {
        Some(id) => parts.push(block(&msg!("tasks.brief_assigned", "割り当てのメッセージ"), id, store)),
        None => parts.push(msg!(
            "tasks.brief_no_message",
            "割り当てはメッセージで伝えていない。担当の Issue を読む。"
        )),
    }
    if let Some(id) = &task.rejected_message {
        parts.push(block(
            &msg!("tasks.brief_rejected", "直近の差し戻しのメッセージ"),
            id,
            store,
        ));
    }
    Some(parts.join("\n\n"))
}

/// `harness tasks brief`.
pub fn brief() -> i32 {
    let dirs = match dirs::current() {
        Ok(dirs) => dirs,
        Err(why) => return stop(&why),
    };
    let here = here();
    if !matches!(here.place, Place::Worker { .. }) {
        println!(
            "{}",
            msg!(
                "tasks.brief_not_worker",
                "この clone（{clone}）は Worker の clone でないので、担当を持たない",
                clone = here.name
            )
        );
        return 0;
    }
    let records = access(&dirs, &here, Use::Read);
    records.say();
    if !records.usable {
        return 0;
    }
    let (events, _skipped) = TaskLog::of(&dirs, &here.repo).read();
    let tasks = fold(&events);
    let store = Store::at(&dirs.store);
    match tasks.get(&here.name).and_then(|task| text(task, &store)) {
        Some(text) => {
            println!("{text}");
            // A Worker that has not pulled the default branch since the setting changed is told.
            if let Some(warning) = tasks
                .get(&here.name)
                .and_then(|task| super::report_pr::flow_warning(&here.root, task.flow))
            {
                println!("{warning}");
            }
        }
        None => println!(
            "{}",
            msg!(
                "tasks.brief_none",
                "この clone（{clone}）には、終わっていない担当が無い",
                clone = here.name
            )
        ),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::{Message, State};
    use crate::tempdir::TempDir;
    use std::collections::BTreeSet;

    fn task(phase: Phase, assigned: Option<&str>, rejected: Option<&str>) -> Task {
        Task {
            clone: "site2".into(),
            worker: 2,
            issue: "656".into(),
            phase,
            assigned_at: "2026-11-11T01:00:00.000Z".into(),
            since: "2026-11-11T01:00:00.000Z".into(),
            session: None,
            reason: None,
            assigned_message: assigned.map(str::to_string),
            rejected_message: rejected.map(str::to_string),
            alerted: BTreeSet::new(),
            flow: Flow::Push,
            merge_method: crate::tasks::core::flow::MergeMethod::Squash,
            commit: None,
            pr: None,
            branch: None,
        }
    }

    fn put(store: &Store, id: &str, from: &str, body: &str) {
        store
            .write(&Message {
                id: id.into(),
                from: from.into(),
                to: "claude-earlier".into(),
                body: body.into(),
                sent_at: "2026-11-11T01:00:00.000Z".into(),
                reply_to: None,
                state: State::Pending,
                read_at: None,
            })
            .expect("can write to the store");
    }

    #[test]
    fn the_brief_shows_the_assignment_and_the_rejection_the_task_names_and_says_when_one_is_gone() {
        let dir = TempDir::new("agents-harness-brief-").expect("temporary directory");
        let store = Store::at(&dir.path);
        put(&store, "m-1-aaaaaaaa", "claude-org", "着手条件: 判定表を足す\n");
        put(&store, "m-2-bbbbbbbb", "claude-org", "直す点: 例が足りない\n");
        // Failing examples (the bodies are shown): an assignment; an assignment and a rejection, with the sender and the time.
        let text = text(&task(Phase::Working, Some("m-1-aaaaaaaa"), None), &store).unwrap();
        assert!(
            text.contains("Issue 656")
                && text.contains("着手条件: 判定表を足す")
                && text.contains("送り手 claude-org・2026-11-11T01:00:00.000Z"),
            "{text}"
        );
        assert!(!text.contains("差し戻し"), "{text}");
        let text = super::text(
            &task(Phase::Working, Some("m-1-aaaaaaaa"), Some("m-2-bbbbbbbb")),
            &store,
        )
        .unwrap();
        assert!(
            text.contains("着手条件: 判定表を足す") && text.contains("直す点: 例が足りない"),
            "{text}"
        );
        // A body that is not in the store (gone) and an assignment that was not sent as a message say so, and point at the Issue.
        let text = super::text(&task(Phase::Working, Some("m-9-cccccccc"), None), &store).unwrap();
        assert!(
            text.contains("保存先に無い") && text.contains("担当の Issue を読む"),
            "{text}"
        );
        let text = super::text(&task(Phase::Reported, None, None), &store).unwrap();
        assert!(
            text.contains("報告済み") && text.contains("メッセージで伝えていない"),
            "{text}"
        );
        // Passing example: a done task holds nothing.
        assert_eq!(
            super::text(&task(Phase::Done, Some("m-1-aaaaaaaa"), None), &store),
            None
        );
    }
}
