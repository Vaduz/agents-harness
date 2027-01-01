//! `harness tasks assign` and `reject` for a Worker in a cloud session: the text goes to the recorded session with `claude -p … --cloud <id>`, then the record is written (→ docs/decisions/tasks.md#クラウドの-worker-の担当は同じ記録に持ち報告は-issue-の-comment-から取り込む).
//!
//! The session is only ever one that `workers add --cloud` recorded on this machine for this repository: no id and no address comes from the arguments.

use std::path::{Path, PathBuf};

use super::args::Common;
use super::organizer::{event, organizer_setup};
use super::session::{Setup, body_with, message_language, not_recorded, plan, refused};
use super::take::refused_report;
use crate::cloud_check::io::claude::{Undelivered, logged_in, send};
use crate::githooks::{ENTRY, HARNESS_ENTRY};
use crate::launch::role_rel;
use crate::message::io::salt::salt;
use crate::role::WORKER;
use crate::tasks::core::cloud::{is_mark, mark as new_mark, record_number};
use crate::tasks::core::event::Kind;
use crate::tasks::core::flow::{Flow, obstacle, obstacle_text};
use crate::tasks::core::state::{Phase, Task, can_assign, fold};
use crate::tasks::io::github::{ability, committed_setting, default_branch, origin_url};
use crate::tasks::io::store::Held;
use crate::workers::cloud::records::{Record, Records};
use crate::{msg, msg_in};

/// The command a cloud session runs the harness by, from the root of its clone.
fn bootstrap(root: &Path) -> &'static str {
    if crate::config::repo_root::declares_harness(root) {
        HARNESS_ENTRY
    } else {
        ENTRY
    }
}

/// The value of `--record-only` for a cloud Worker: a report only answers a mark.
fn recorded_mark(given: &str) -> Result<String, String> {
    if is_mark(given) {
        Ok(given.to_string())
    } else {
        Err(msg!(
            "tasks.mark_required",
            "クラウドの Worker の担当の --record-only には、送った本文の mark（cloud-<16 桁>）を指定する"
        ))
    }
}

/// The record of the session of `name`, and the `claude` that sends to it.
fn session_of(root: &Path, name: &str) -> Result<(Record, PathBuf), String> {
    let record = Records::of(root)?
        .all()?
        .into_iter()
        .find(|record| record.name == name)
        .ok_or_else(|| {
            msg!(
                "workers.cloud_unknown",
                "クラウドの Worker {name} の記録が無い（harness workers list で確認する）",
                name = name
            )
        })?;
    if let Some(blocked) = obstacle(&ability(root, true)) {
        return Err(obstacle_text(&blocked));
    }
    let claude = logged_in(root)?;
    Ok((record, claude))
}

/// Sends the texts to the session in order. Err is the exit code the command ends with; `mend` is the command that writes only the record, for a send whose outcome is not known.
fn deliver(claude: &Path, root: &Path, record: &Record, texts: &[&str], mend: &str) -> Result<(), i32> {
    for (index, text) in texts.iter().enumerate() {
        match send(claude, root, &record.session, text) {
            Ok(()) => {}
            // What was sent before stays sent: `/clear` has emptied the conversation.
            Err(Undelivered::Refused(why)) if index > 0 => {
                super::session::stop(&why);
                eprintln!(
                    "{}",
                    msg!(
                        "tasks.cloud_cleared_only",
                        "セッションの会話は /clear で空にしたが、本文は送れなかった。何も記録していない。同じコマンドをもう一度実行する。"
                    )
                );
                return Err(1);
            }
            Err(Undelivered::Refused(why)) => return Err(refused(&why)),
            Err(Undelivered::Unknown(why)) => {
                super::session::stop(&why);
                // Only the last text is the one the record is about.
                if index + 1 == texts.len() {
                    eprintln!(
                        "{}",
                        msg!(
                            "tasks.cloud_unknown_delivery",
                            "何も記録していない。セッションに届いていることをブラウザで確認できたら、記録だけを足す: {mend}",
                            mend = mend
                        )
                    );
                } else {
                    eprintln!(
                        "{}",
                        msg!(
                            "tasks.cloud_not_recorded",
                            "何も記録していない。同じコマンドをもう一度実行する。"
                        )
                    );
                }
                return Err(1);
            }
        }
    }
    Ok(())
}

/// `harness tasks assign <Issue> --worker cloud-<n>`.
pub fn assign(issue: &str, name: &str, note: Option<String>, common: &Common) -> i32 {
    let setup = match organizer_setup("assign", common.check) {
        Ok(setup) => setup,
        Err(why) => return refused(&why),
    };
    match run_assign(&setup, issue, name, note, common) {
        Ok(code) => code,
        Err(why) => refused(&why),
    }
}

fn run_assign(setup: &Setup, issue: &str, name: &str, note: Option<String>, common: &Common) -> Result<i32, String> {
    let root = setup.here.root.clone();
    if !issue.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(msg!(
            "tasks.cloud_issue_number",
            "クラウドの Worker に割り当てる Issue は、GitHub の番号で書く"
        ));
    }
    let log = setup.log.clone();
    let held = log.hold()?;
    held.remember(&setup.here.organizer_root)?;
    // The records were just judged to be this clone's: saying so of the cloud Worker ones shows them again after an adoption.
    Records::of(&root)?.remember_unless(common.check, &setup.here.organizer_root)?;
    let tasks = fold(&held.read().0);
    can_assign(&tasks, name, issue).map_err(|refusal| refusal.text())?;
    let flow = committed_setting(&root)?;
    if flow.flow != Flow::Pr {
        return Err(msg!(
            "workers.cloud_push_flow",
            "クラウドの Worker は PR の形だけで使える。設定 [tasks] flow が push である"
        ));
    }
    // A session that has worked on another Issue starts this one with an empty conversation.
    let clear = tasks.get(name).is_some_and(|task| task.issue != issue);
    let mend = format!(
        "harness tasks assign {issue} --worker {name}{} --record-only <mark>",
        note.as_ref().map_or(String::new(), |note| format!(" --note '{note}'"))
    );
    let mark = if let Some(given) = common.record_only.as_deref() {
        recorded_mark(given)?
    } else {
        let (record, claude) = session_of(&root, name)?;
        let mark = new_mark(salt(), salt());
        let body = body_with(&assignment(&root, issue, name, note.as_deref(), &mark)?, common)?;
        if common.check {
            return Ok(plan(&msg!(
                "tasks.check_cloud_assign",
                "割り当てる: Issue {issue} → {name}。セッションに{clear}本文を送り、記録に assigned を足す。本文:\n{body}",
                issue = issue,
                name = name,
                clear = if clear {
                    msg!("tasks.cloud_clear_first", " /clear と")
                } else {
                    String::new()
                },
                body = body
            )));
        }
        let mend = mend.replace("<mark>", &mark);
        let texts: Vec<&str> = clear.then_some("/clear").into_iter().chain([body.as_str()]).collect();
        if let Err(code) = deliver(&claude, &root, &record, &texts, &mend) {
            return Ok(code);
        }
        mark
    };
    if common.check {
        return Ok(plan(&msg!(
            "tasks.check_record",
            "記録だけを足す: Issue {issue} の assigned（メッセージ {id}）",
            issue = issue,
            id = mark
        )));
    }
    let line = event(
        setup,
        name,
        record_number(name),
        issue,
        Kind::Assigned {
            session: None,
            message: Some(mark.clone()),
            note,
            flow: Some(flow.flow.as_str().to_string()),
            merge_method: Some(flow.merge_method.as_str().to_string()),
        },
    );
    if let Err(why) = held.append(&line) {
        return Ok(not_recorded(common, &mark, &why, &mend.replace("<mark>", &mark)));
    }
    println!(
        "{}",
        msg!(
            "tasks.cloud_assigned",
            "割り当てを送って記録した: Issue {issue} → {name}。報告は harness tasks take {issue} --wait <分> で取り込む",
            issue = issue,
            name = name
        )
    );
    Ok(0)
}

/// The text of an assignment. It carries everything the session needs, since `/clear` removes what it was told before.
fn assignment(root: &Path, issue: &str, name: &str, note: Option<&str>, mark: &str) -> Result<String, String> {
    let default = default_branch(root)?;
    let lang = message_language();
    let note = note.map_or(String::new(), |note| {
        msg_in!(lang, "tasks.assign_note", "着手条件: {note}。", note = note)
    });
    Ok(msg_in!(
        lang,
        "tasks.cloud_assign_body",
        "あなたは、このリポジトリのクラウドのセッションで動く Worker（名前 {name}）です。最初に git fetch origin を実行し、origin/{default} の先頭に branch issue-{issue} を作って切り替えます。その後で {role} を読み、その役割と、その中のクラウドのセッションの手順に従います。このセッションでは harness message を使いません。Issue {issue} を割り当てます。{note}PR の形で進めます（title は「type: 要約（#{issue}）」の形、本文に Fix #{issue}）。\n完了の報告: {bootstrap} tasks report {issue} --mark {mark} --summary '<1 行>'\n質問: 上の行に --question --body-file <パス> を付ける。先に進めないとき: --blocked --body-file <パス> を付ける。\nこのコマンドは Issue に投稿する gh api の行を表示するので、次の呼び出しでそのまま実行します。",
        name = name,
        role = role_rel(WORKER, root),
        issue = issue,
        note = note,
        default = default,
        bootstrap = bootstrap(root),
        mark = mark
    ))
}

/// `harness tasks reject` for a task of a cloud Worker: a report is sent back, one that was taken in or one that `take` refused. The text carries a new mark, so that what was written before it is not taken in.
pub fn reject(setup: &Setup, held: &Held<'_>, task: &Task, reason: &str, common: &Common) -> i32 {
    match run_reject(setup, held, task, reason, common) {
        Ok(code) => code,
        Err(why) => refused(&why),
    }
}

fn run_reject(setup: &Setup, held: &Held<'_>, task: &Task, reason: &str, common: &Common) -> Result<i32, String> {
    let root = setup.here.root.clone();
    let (issue, name) = (task.issue.as_str(), task.clone.as_str());
    let mend = format!("harness tasks reject {issue} --reason '{reason}' --record-only <mark>");
    // A task that is working is sent back only for a report that `take` refused: it is not a general way to write to a Worker.
    if task.phase == Phase::Working && common.record_only.is_none() {
        refused_report(setup, task)?;
    }
    let mark = if let Some(given) = common.record_only.as_deref() {
        recorded_mark(given)?
    } else {
        let (record, claude) = session_of(&root, name)?;
        let mark = new_mark(salt(), salt());
        let lang = message_language();
        let pr = task.pr.map_or(String::new(), |number| {
            let place = origin_url(&root).map(|url| crate::worker_clone::comparable(&url));
            let address = place.map_or(String::new(), |place| format!(" (https://{place}/pull/{number})"));
            msg_in!(
                lang,
                "tasks.cloud_reject_pr",
                "PR #{number}{address} の review の comment を読みます。",
                number = number,
                address = address
            )
        });
        let own = msg_in!(
            lang,
            "tasks.cloud_reject_body",
            "Issue {issue} について Organizer から返します: {reason}。{pr}この後の報告・質問・停止の連絡は、新しい mark で出します: {bootstrap} tasks report {issue} --mark {mark} …（--summary・--question・--blocked は割り当てと同じ）。",
            issue = issue,
            reason = reason,
            pr = pr,
            bootstrap = bootstrap(&root),
            mark = mark
        );
        let body = body_with(&own, common)?;
        if common.check {
            return Ok(plan(&msg!(
                "tasks.check_cloud_reject",
                "返す: Issue {issue}（{name}）。セッションに本文を送り、記録に rejected を足す。本文:\n{body}",
                issue = issue,
                name = name,
                body = body
            )));
        }
        if let Err(code) = deliver(&claude, &root, &record, &[&body], &mend.replace("<mark>", &mark)) {
            return Ok(code);
        }
        mark
    };
    if common.check {
        return Ok(plan(&msg!(
            "tasks.check_record_rejected",
            "記録だけを足す: Issue {issue} の rejected（メッセージ {id}）",
            issue = issue,
            id = mark
        )));
    }
    let line = event(
        setup,
        name,
        task.worker,
        issue,
        Kind::Rejected {
            reason: reason.to_string(),
            message: Some(mark.clone()),
        },
    );
    if let Err(why) = held.append(&line) {
        return Ok(not_recorded(common, &mark, &why, &mend.replace("<mark>", &mark)));
    }
    println!(
        "{}",
        msg!(
            "tasks.rejected",
            "差し戻しを記録した: Issue {issue}（{clone}）は作業中に戻る",
            issue = issue,
            clone = name
        )
    );
    Ok(0)
}
