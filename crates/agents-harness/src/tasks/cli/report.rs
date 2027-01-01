//! `harness tasks report`: a Worker says its Issue is done. Refused while the clone has changes that are not committed or commits that are on no remote (the judgement `harness workers remove` takes, `unsaved_work::clone_hold`), and for an Issue the
//! clone does not hold. Outside the sandbox it tells the Organizer and writes the record; inside Codex's sandbox it decides the same, and leaves the message and the record in the outbox for the Stop hook to deliver.

use super::args::Common;
use super::report_content::empty_refusal;
use super::report_pr::judged_for;
use super::session::{
    Setup, extra_text, join_body, message_language, not_recorded, plan, refused, send_failed, sendable, setup,
};
use crate::iso;
use crate::message::cli::send::report as print_sent;
use crate::message::core::organizer::choose_in_clone;
use crate::message::core::schema::Message;
use crate::message::io::outbox as message_outbox;
use crate::message::io::salt::salt;
use crate::process::git::git_in;
use crate::records::io::access::Use;
use crate::tasks::core::event::{Event, Kind, Role};
use crate::tasks::core::organizer::OUTBOX_TO;
use crate::tasks::core::pr::Judged;
use crate::tasks::core::state::{Phase, fold, open_task};
use crate::tasks::io::outbox as task_outbox;
use crate::unsaved_work::{Unsaved, clone_hold, clone_state};
use crate::worker_clone::Place;
use crate::{msg, msg_in};

/// Why the clone cannot be reported yet, or None. Err is a git that cannot be read.
pub(super) fn unsaved(root: &std::path::Path, name: &str) -> Result<Option<String>, String> {
    let (changes, unpushed) = clone_state(root)?;
    Ok(clone_hold(&changes, unpushed).map(|hold| match hold {
        Unsaved::Changes => msg!(
            "tasks.report_dirty",
            "clone {clone} に commit していない変更がある。commit して push してから、harness tasks report をもう一度実行する",
            clone = name
        ),
        Unsaved::Unpushed(count) => msg!(
            "tasks.report_unpushed",
            "clone {clone} に、どの remote にも無い commit が {count} 件ある。push してから、harness tasks report をもう一度実行する",
            clone = name,
            count = count
        ),
    }))
}

fn head(setup: &Setup) -> Result<String, String> {
    match git_in(&setup.here.root, &["rev-parse", "--short=12", "HEAD"], 20) {
        Some(done) if done.success() && !done.stdout.trim().is_empty() => Ok(done.stdout.trim().to_string()),
        _ => Err(msg!(
            "tasks.no_head",
            "clone {clone} の HEAD を読めない",
            clone = setup.here.name
        )),
    }
}

/// The message of a report: sent to the Organizer's live session (or, for `--record-only`, the id that was given). Err is the exit code the command ends with (a stop, or the plan of `--check`).
fn send_report(setup: &mut Setup, (issue, commit): (&str, &str), body: String, common: &Common) -> Result<String, i32> {
    if let Some(id) = common.record_only.as_deref() {
        return Ok(id.to_string());
    }
    let body = sendable(body).map_err(|why| refused(&why))?;
    let target = choose_in_clone(
        setup.located().map_err(|why| refused(&why))?,
        &setup.here.organizer_root,
        &setup.sender.ident,
    )
    .map_err(|why| refused(&why))?
    .clone();
    if common.check {
        return Err(plan(&msg!(
            "tasks.check_report",
            "報告する: Issue {issue}（{clone}、commit {commit}）→ Organizer {session}。メッセージを送り、記録に reported を足す",
            issue = issue,
            clone = setup.here.name,
            commit = commit,
            session = target.ident
        )));
    }
    let (message, outcome) = setup.tell(&target, body, None).map_err(|why| send_failed(&why))?;
    print_sent(&outcome, &message);
    Ok(message.id)
}

/// `harness tasks report`.
pub fn report(issue: Option<&str>, summary: Option<String>, common: &Common) -> i32 {
    let used = Use::writing(common.check);
    let mut setup = match setup().and_then(|setup| setup.records(used).map(|()| setup)) {
        Ok(setup) => setup,
        Err(why) => return refused(&why),
    };
    let Place::Worker { number, .. } = setup.here.place.clone() else {
        return refused(&msg!(
            "tasks.not_worker",
            "harness tasks report は Worker の clone で実行する。ここは {clone}",
            clone = setup.here.name
        ));
    };
    // A report with nothing the Organizer can judge by is refused here, on the arguments alone, before the sandbox split, so `--check` and the sandbox decide the same.
    let extra = match extra_text(common) {
        Ok(extra) => extra,
        Err(why) => return refused(&why),
    };
    if let Some(why) = empty_refusal(summary.as_deref(), extra.as_deref(), common) {
        return refused(&why);
    }
    let log = setup.log.clone();
    // Outside the sandbox the decision and the write are under one lock; inside, the log can only be read.
    let held = if setup.sender.sandboxed {
        None
    } else {
        match log.hold() {
            Ok(held) => Some(held),
            Err(why) => return refused(&why),
        }
    };
    let events = held.as_ref().map_or_else(|| log.read().0, |held| held.read().0);
    let task = match open_task(&fold(&events), &setup.here.name, issue, &[Phase::Working]) {
        Ok(task) => task.clone(),
        Err(refusal) => return refused(&refusal.text()),
    };
    match unsaved(&setup.here.root, &setup.here.name) {
        Ok(None) => {}
        Ok(Some(why)) => return refused(&why),
        Err(why) => return refused(&why),
    }
    // The PR flow adds what only it can check: the branch, what follows the default branch, and the pull request.
    let judged = match judged_for(&setup, &task) {
        Ok(judged) => judged,
        Err(why) => return refused(&why),
    };
    let commit = match head(&setup) {
        Ok(commit) => commit,
        Err(why) => return refused(&why),
    };
    let lang = message_language();
    let own = msg_in!(
        lang,
        "tasks.report_body",
        "Issue {issue} の完了報告（{clone}）。commit {commit}。{summary}",
        issue = task.issue,
        clone = setup.here.name,
        commit = commit,
        summary = summary.clone().unwrap_or_default()
    );
    let own = match &judged {
        Some(judged) => format!("{own}\n{}", pr_lines(lang, judged)),
        None => own,
    };
    let body = join_body(own.trim_end(), extra.as_deref());
    if setup.sender.sandboxed {
        let branch = judged.as_ref().map(|judged| judged.branch.clone());
        return in_sandbox(&setup, (&task.issue, &commit, branch), summary, body, common);
    }
    let mend = format!(
        "harness tasks report {}{} --record-only <メッセージの id>",
        task.issue,
        summary
            .as_ref()
            .map_or(String::new(), |text| format!(" --summary '{text}'"))
    );
    let message_id = match send_report(&mut setup, (&task.issue, &commit), body, common) {
        Ok(id) => id,
        Err(code) => return code,
    };
    if common.check {
        return plan(&msg!(
            "tasks.check_record_only",
            "記録だけを足す: Issue {issue} の reported（メッセージ {id}）",
            issue = task.issue,
            id = message_id
        ));
    }
    let line = Event {
        at: iso::format(crate::clock::now_ms()),
        repo: setup.here.repo.clone(),
        issue: task.issue.clone(),
        clone: setup.here.name.clone(),
        worker: number,
        by: setup.by(Role::Worker),
        kind: Kind::Reported {
            commit,
            message: Some(message_id.clone()),
            summary,
            pr: judged.as_ref().and_then(|judged| judged.pr),
            branch: judged.map(|judged| judged.branch),
        },
    };
    finish(&setup, held.as_ref(), &line, (&message_id, &mend), common)
}

/// The lines a report adds in the PR flow: the pull request and the branch, and what was not verified so that the Organizer looks at it.
fn pr_lines(lang: crate::i18n::Lang, judged: &Judged) -> String {
    let mut lines = vec![match judged.pr {
        Some(number) => msg_in!(
            lang,
            "tasks.report_pr",
            "PR #{number}（branch {branch}）。",
            number = number,
            branch = judged.branch.clone()
        ),
        None => msg_in!(
            lang,
            "tasks.report_pr_branch",
            "branch {branch}（PR の番号は未確認）。",
            branch = judged.branch.clone()
        ),
    }];
    if judged.pr_unverified {
        lines.push(msg_in!(
            lang,
            "tasks.report_pr_unverified",
            "PR は確かめていない（sandbox の中では GitHub に問えない）。Organizer が PR の head・base・title・本文を見る。"
        ));
    }
    if judged.fresh_unverified {
        lines.push(msg_in!(
            lang,
            "tasks.report_fresh_unverified",
            "既定のブランチを fetch していないので、追従は前に fetch した先頭で見た。Organizer が merge の前に確かめる。"
        ));
    }
    lines.join("")
}

/// Writes the record of a report and says so; when the message was already sent and the record cannot be written, says which stage is done and how to write only the record.
fn finish(
    setup: &Setup,
    held: Option<&crate::tasks::io::store::Held<'_>>,
    line: &Event,
    (message_id, mend): (&str, &str),
    common: &Common,
) -> i32 {
    let appended = held.map_or_else(|| Err(String::new()), |held| held.append(line));
    if let Err(why) = appended {
        return not_recorded(common, message_id, &why, &mend.replace("<メッセージの id>", message_id));
    }
    println!(
        "{}",
        msg!(
            "tasks.reported",
            "報告を記録した: Issue {issue}（{clone}）。Organizer が受け入れるか差し戻すまで、この Issue は報告済み",
            issue = line.issue,
            clone = setup.here.name
        )
    );
    0
}

/// Inside Codex's sandbox: nothing outside the temporary directory can be written and no process is visible, so the message (`to` is `tasks:organizer`, which only the delivery of the outbox knows) and the record are left in the outbox. The Stop hook resolves the name, delivers the
/// message, and then writes the record.
fn in_sandbox(
    setup: &Setup,
    (issue, commit, branch): (&str, &str, Option<String>),
    summary: Option<String>,
    body: String,
    common: &Common,
) -> i32 {
    if common.record_only.is_some() {
        return refused(&msg!(
            "tasks.sandbox_record_only",
            "Codex の sandbox の中では --record-only を使えない（記録はターンの終わりにフックが書く）"
        ));
    }
    let body = match sendable(body) {
        Ok(body) => body,
        Err(why) => return refused(&why),
    };
    if common.check {
        return plan(&msg!(
            "tasks.check_report_outbox",
            "Codex の sandbox の中なので、メッセージと記録を送り箱に残す（Issue {issue}、commit {commit}）。宛先の解決・通知・記録は、ターンの終わりにフックが行う",
            issue = issue,
            commit = commit
        ));
    }
    let now = crate::clock::now_ms();
    let entry = Message::pending(
        now,
        salt(),
        setup.sender.ident.clone(),
        OUTBOX_TO.to_string(),
        body,
        None,
    );
    let record = task_outbox::Entry {
        message: entry.id.clone(),
        issue: issue.to_string(),
        commit: commit.to_string(),
        summary,
        branch,
        at: iso::format(now),
    };
    // The record first: a message that was written without its record would be delivered and never recorded.
    if let Err(why) = task_outbox::write(&setup.dirs.outbox, &setup.sender.ident, &record) {
        return refused(&why);
    }
    match message_outbox::write(&setup.dirs.outbox, &setup.sender.ident, &entry) {
        Ok(path) => {
            println!(
                "{}",
                msg!(
                    "tasks.report_outboxed",
                    "Codex の sandbox の中なので、報告を送り箱 {path} に残した。ターンの終わりにフックが Organizer へ送り、記録する",
                    path = path.display()
                )
            );
            0
        }
        Err(why) => refused(&why),
    }
}
