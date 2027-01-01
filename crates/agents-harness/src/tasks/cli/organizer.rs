//! The verbs an Organizer types: `assign` (here), `reject`, `accept` and `withdraw` (in the files beside this one). `assign` and `reject` write the record and tell the Worker in one command (the message first, then the record, under the log's lock); `accept` and `withdraw` only write the record
//! (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).

use super::args::Common;
use super::session::{Setup, body_with, message_language, not_recorded, plan, refused, send_failed, setup};
use crate::iso;
use crate::message::cli::send::report as print_sent;
use crate::records::io::access::Use;
use crate::tasks::core::cloud::is_mark;
use crate::tasks::core::event::{Event, Kind, Role};
use crate::tasks::core::flow::{Flow, Setting, obstacle, obstacle_text};
use crate::tasks::core::state::{can_assign, fold};
use crate::tasks::io::github::{ability, committed_setting};
use crate::worker_clone::Place;
use crate::{msg, msg_in};

/// The setup of a verb only an Organizer's clone may type, outside Codex's sandbox, whose records are its repository's (`check` is `--check`).
pub(super) fn organizer_setup(verb: &str, check: bool) -> Result<Setup, String> {
    let setup = setup()?;
    if setup.sender.sandboxed {
        return Err(msg!(
            "tasks.sandboxed",
            "Codex の sandbox の中では harness tasks {verb} を実行できない（sandbox の中で使えるのは report・list・brief）",
            verb = verb
        ));
    }
    match setup.here.place {
        Place::Organizer => setup.records(Use::writing(check)).map(|()| setup),
        _ => Err(msg!(
            "tasks.not_organizer",
            "harness tasks {verb} は Organizer の clone で実行する。ここは {clone}（Organizer の clone ではない）",
            verb = verb,
            clone = setup.here.name
        )),
    }
}

pub(super) fn event(setup: &Setup, task_clone: &str, worker: u32, issue: &str, kind: Kind) -> Event {
    Event {
        at: iso::format(crate::clock::now_ms()),
        repo: setup.here.repo.clone(),
        issue: issue.to_string(),
        clone: task_clone.to_string(),
        worker,
        by: setup.by(Role::Organizer),
        kind,
    }
}

/// The message of an assignment: sent to the Worker's live session (or, for `--record-only`, the id that was given and no session). Err is the exit code the command ends with (a stop, or the plan of `--check`).
fn send_assignment(
    setup: &mut Setup,
    (issue, worker, clone): (&str, u32, &str),
    note: Option<&str>,
    flow: Setting,
    common: &Common,
) -> Result<(String, Option<String>), i32> {
    if let Some(id) = common.record_only.as_deref() {
        return Ok((id.to_string(), None));
    }
    let target = setup.target(&format!("worker:{worker}")).map_err(|why| refused(&why))?;
    // The text that goes into the message is in the language of the messages between agents, not the display language.
    let lang = message_language();
    let note = note.map_or(String::new(), |note| {
        msg_in!(lang, "tasks.assign_note", "着手条件: {note}。", note = note)
    });
    let own = if flow.flow == Flow::Pr {
        msg_in!(
            lang,
            "tasks.assign_body_pr",
            "Issue {issue} を割り当てる。{note}PR の形で進める: branch で作業して push し、PR（title は「type: 要約（#{issue}）」の形、本文に Fix #{issue}）を gh pr create で出してから harness tasks report {issue} --summary '…' で報告する（--summary か --body-file が要る）。既定のブランチへは push しない。",
            issue = issue,
            note = note
        )
    } else {
        msg_in!(
            lang,
            "tasks.assign_body",
            "Issue {issue} を割り当てる。{note}完了したら、commit して push してから harness tasks report {issue} --summary '…' で報告する（--summary か --body-file が要る）。",
            issue = issue,
            note = note
        )
    };
    let body = body_with(&own, common).map_err(|why| refused(&why))?;
    if common.check {
        return Err(plan(&msg!(
            "tasks.check_assign",
            "割り当てる: Issue {issue} → {clone}（Worker {worker}、セッション {session}）。メッセージを送り、記録に assigned を足す",
            issue = issue,
            clone = clone,
            worker = worker,
            session = target.ident
        )));
    }
    let (message, outcome) = setup.tell(&target, body, None).map_err(|why| send_failed(&why))?;
    print_sent(&outcome, &message);
    Ok((message.id, Some(target.ident)))
}

/// `harness tasks assign`.
pub fn assign(issue: &str, worker: u32, note: Option<String>, common: &Common) -> i32 {
    if common.record_only.as_deref().is_some_and(is_mark) {
        return refused(&msg!(
            "tasks.mark_for_clone",
            "--record-only の値がクラウドの Worker の mark である"
        ));
    }
    let mut setup = match organizer_setup("assign", common.check) {
        Ok(setup) => setup,
        Err(why) => return refused(&why),
    };
    if !setup.here.numbers.contains(&worker) {
        return refused(&msg!(
            "tasks.no_such_worker",
            "Worker {worker} の clone は無い（Organizer の clone の隣にある Worker の clone は {listed}。harness tasks list で確認する）",
            worker = worker,
            listed = if setup.here.numbers.is_empty() {
                "-".to_string()
            } else {
                setup
                    .here
                    .numbers
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        ));
    }
    let clone = crate::worker_clone::clone_dir(&setup.here.root, worker)
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().to_string());
    let log = setup.log.clone();
    let held = match log.hold() {
        Ok(held) => held,
        Err(why) => return refused(&why),
    };
    if let Err(why) = held.remember(&setup.here.organizer_root) {
        return refused(&why);
    }
    // Decided and written under one lock: two assignments cannot both pass.
    if let Err(refusal) = can_assign(&fold(&held.read().0), &clone, issue) {
        return refused(&refusal.text());
    }
    // The flow is read from the settings committed at HEAD of this clone and written into the task, so the task keeps it. In the PR flow, a pull request that cannot be made stops the assignment before anything is sent.
    let flow = match committed_setting(&setup.here.root) {
        Ok(flow) => flow,
        Err(why) => return refused(&why),
    };
    let blocked = (flow.flow == Flow::Pr && common.record_only.is_none())
        .then(|| obstacle(&ability(&setup.here.root, true)))
        .flatten();
    if let Some(blocked) = blocked {
        return refused(&obstacle_text(&blocked));
    }
    let mend = format!(
        "harness tasks assign {issue} --worker {worker}{} --record-only <メッセージの id>",
        note.as_ref().map_or(String::new(), |note| format!(" --note '{note}'"))
    );
    let (message, session) = match send_assignment(&mut setup, (issue, worker, &clone), note.as_deref(), flow, common) {
        Ok(done) => done,
        Err(code) => return code,
    };
    if common.check {
        return plan(&msg!(
            "tasks.check_record",
            "記録だけを足す: Issue {issue} の assigned（メッセージ {id}）",
            issue = issue,
            id = message
        ));
    }
    let line = event(
        &setup,
        &clone,
        worker,
        issue,
        Kind::Assigned {
            session,
            message: Some(message.clone()),
            note,
            flow: (flow.flow == Flow::Pr).then(|| flow.flow.as_str().to_string()),
            merge_method: (flow.flow == Flow::Pr).then(|| flow.merge_method.as_str().to_string()),
        },
    );
    if let Err(why) = held.append(&line) {
        return not_recorded(common, &message, &why, &mend.replace("<メッセージの id>", &message));
    }
    println!(
        "{}",
        msg!(
            "tasks.assigned",
            "割り当てを記録した: Issue {issue} → {clone}（Worker {worker}）",
            issue = issue,
            clone = clone,
            worker = worker
        )
    );
    0
}
