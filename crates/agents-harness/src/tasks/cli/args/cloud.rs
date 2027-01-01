//! The arguments that are about a Worker in a cloud session: which Worker an assignment names, `report --mark` and `take`.

use super::parsed::parse;
use super::{Request, WorkerRef, valued_of};
use crate::msg;
use crate::tasks::core::cloud::{Kind, is_cloud, is_mark};

/// The value of `--worker`.
pub(super) fn worker_ref(worker: &str) -> Result<WorkerRef, String> {
    if is_cloud(worker) {
        return Ok(WorkerRef::Cloud(worker.to_string()));
    }
    worker
        .parse::<u32>()
        .ok()
        .filter(|number| *number >= 1)
        .map(WorkerRef::Clone)
        .ok_or_else(|| {
            msg!(
                "tasks.worker_form",
                "--worker の値（{worker}）は 1 以上の整数か cloud-<番号> で書く",
                worker = worker
            )
        })
}

pub(super) fn take_request(verb: &str, rest: &[String]) -> Result<Request, String> {
    let parsed = parse(rest, verb, &["--check"], valued_of(verb))?;
    let wait = match parsed.value("--wait") {
        None => 0,
        Some(text) => text
            .parse::<u64>()
            .map_err(|_| msg!("tasks.wait_form", "--wait の値（{wait}）は分の整数で書く", wait = text))?,
    };
    Ok(Request::Take {
        issue: parsed.issue(verb, true)?.unwrap_or_default(),
        wait,
        check: parsed.flag("--check"),
    })
}

/// `report`: in a Worker's clone, or (with `--mark`) in a cloud session.
pub(super) fn report_request(verb: &str, rest: &[String]) -> Result<Request, String> {
    let parsed = parse(
        rest,
        verb,
        &["--check", "--stdin", "--question", "--blocked"],
        valued_of(verb),
    )?;
    let (question, blocked) = (parsed.flag("--question"), parsed.flag("--blocked"));
    let Some(mark) = parsed.value("--mark") else {
        if question || blocked {
            return Err(msg!(
                "tasks.question_without_mark",
                "--question と --blocked は、クラウドのセッションの report（--mark を付けるもの）だけが取る"
            ));
        }
        return Ok(Request::Report {
            issue: parsed.issue(verb, false)?,
            summary: parsed.line("--summary")?,
            common: parsed.common()?,
        });
    };
    if !is_mark(mark) {
        return Err(msg!(
            "tasks.mark_form",
            "--mark の値（{mark}）が、割り当てか差し戻しのメッセージの mark の形でない",
            mark = mark
        ));
    }
    let common = parsed.common()?;
    if (question && blocked) || common.record_only.is_some() {
        return Err(msg!(
            "tasks.mark_flags",
            "--mark を付けるときは、--question と --blocked はどちらか 1 つで、--record-only は使えない"
        ));
    }
    Ok(Request::CloudReport {
        issue: parsed.issue(verb, true)?.unwrap_or_default(),
        mark: mark.to_string(),
        kind: match (question, blocked) {
            (true, _) => Kind::Question,
            (_, true) => Kind::Blocked,
            _ => Kind::Report,
        },
        summary: parsed.line("--summary")?,
        common,
    })
}
