//! `harness tasks list`: each Worker clone next to the Organizer's clone with its task as the log leaves it, and the state of its live session read now (the same reading as `harness sessions`), so the list is right with the watch stopped.

use serde_json::{Value, json};

use super::session::stop;
use crate::clone_place::here;
use crate::external_text;
use crate::message::core::target::Peer;
use crate::message::io::dirs;
use crate::message::io::peers::{Incomplete, Sessions};
use crate::msg;
use crate::records::io::access::{Use, access};
use crate::tasks::core::cloud::{is_cloud, record_number};
use crate::tasks::core::flow::Flow;
use crate::tasks::core::state::{Task, fold};
use crate::tasks::io::store::TaskLog;
use crate::worker_clone::{clone_dir, clone_resolved};
use crate::workers::cloud::records::Records;

/// One row: a Worker clone, its task if it has one, and the session in it.
struct Row {
    worker: u32,
    clone: String,
    task: Option<Task>,
    session: Option<Peer>,
}

impl Row {
    /// What `--worker` takes for the row: the number of a clone, or the name of a cloud Worker.
    fn label(&self) -> String {
        if is_cloud(&self.clone) {
            self.clone.clone()
        } else {
            self.worker.to_string()
        }
    }

    /// What stands in the SESSION column of a cloud Worker, whose session is not on this machine.
    fn session_cell(&self) -> String {
        if is_cloud(&self.clone) {
            "cloud".to_string()
        } else {
            cell(self.session.as_ref().map(|peer| peer.ident.as_str()))
        }
    }
}

fn live_in(peers: &[Peer], dir: &std::path::Path) -> Option<Peer> {
    peers.iter().find(|peer| peer.works_in(dir)).cloned()
}

fn idle_seconds(peer: &Peer, now_ms: i64) -> Option<i64> {
    peer.status
        .is_idle()
        .then_some(peer.status_at_ms)
        .flatten()
        .map(|at| (now_ms - at).max(0) / 1000)
}

fn cell(text: Option<&str>) -> String {
    text.unwrap_or("-").to_string()
}

/// `harness tasks list`.
pub fn list(as_json: bool) -> i32 {
    let dirs = match dirs::current() {
        Ok(dirs) => dirs,
        Err(why) => return stop(&why),
    };
    let here = here();
    let records = access(&dirs, &here, Use::Read).say();
    let (events, skipped) = if records.usable {
        TaskLog::of(&dirs, &here.repo).read()
    } else {
        (Vec::new(), 0)
    };
    if skipped > 0 {
        eprintln!(
            "{}",
            msg!(
                "tasks.skipped_lines",
                "担当の記録に、読めない行が {count} 行ある（その行は無いものとして読んだ）",
                count = skipped
            )
        );
    }
    let tasks = fold(&events);
    // The rows show which session works in each clone; no pane is looked at.
    let peers = Sessions::new().peers().unwrap_or_else(Incomplete::without_panes);
    let now = crate::clock::now_ms();
    let mut rows: Vec<Row> = here
        .numbers
        .iter()
        .map(|number| {
            let dir = clone_dir(&here.organizer_root, number);
            let clone = dir
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().to_string());
            Row {
                worker: *number,
                task: tasks.get(&clone).cloned(),
                session: live_in(&peers, &clone_resolved(&here.organizer_root, *number)),
                clone,
            }
        })
        .collect();
    // A task whose clone is no longer next to the Organizer's clone is still on the list.
    let named: Vec<String> = rows.iter().map(|row| row.clone.clone()).collect();
    for task in tasks.values().filter(|task| !named.contains(&task.clone)) {
        rows.push(Row {
            worker: task.worker,
            clone: task.clone.clone(),
            task: Some(task.clone()),
            session: None,
        });
    }
    // A cloud Worker with no task is listed like a clone with none.
    if let Ok(records) = Records::of(&here.root).and_then(|records| records.all()) {
        for record in records {
            if !rows.iter().any(|row| row.clone == record.name) {
                rows.push(Row {
                    worker: record_number(&record.name),
                    clone: record.name,
                    task: None,
                    session: None,
                });
            }
        }
    }
    if as_json {
        let list: Vec<Value> = rows.iter().map(|row| row_json(row, now)).collect();
        println!("{}", Value::Array(list));
        return 0;
    }
    print_table(&rows, now);
    0
}

fn row_json(row: &Row, now: i64) -> Value {
    let mut value = json!({
        "worker": if is_cloud(&row.clone) { json!(row.clone) } else { json!(row.worker) },
        "clone": row.clone,
        "issue": row.task.as_ref().map(|task| &task.issue),
        "phase": row.task.as_ref().map(|task| task.phase.as_str()),
        "assignedAt": row.task.as_ref().map(|task| &task.assigned_at),
        "since": row.task.as_ref().map(|task| &task.since),
        "rejectedFor": row.task.as_ref().and_then(|task| task.reason.as_ref()),
        "alerted": row.task.as_ref().map(|task| task.alerted.iter().map(|kind| kind.as_str()).collect::<Vec<_>>()),
        "session": row.session.as_ref().map(|peer| json!({
            "identifier": peer.ident,
            "status": peer.status.as_str(),
            "idleSeconds": idle_seconds(peer, now),
        })),
    });
    // The keys of the PR flow are there only for a task of that flow, so a list of the push flow is what it always was.
    if let Some(task) = row.task.as_ref().filter(|task| task.flow == Flow::Pr) {
        value["flow"] = json!(task.flow.as_str());
        value["mergeMethod"] = json!(task.merge_method.as_str());
        value["pr"] = json!(task.pr);
        value["branch"] = json!(task.branch);
    }
    value
}

fn print_table(rows: &[Row], now: i64) {
    for line in table_lines(rows, now) {
        println!("{line}");
    }
}

fn table_lines(rows: &[Row], now: i64) -> Vec<String> {
    let header = [
        msg!("tasks.col_worker", "WORKER"),
        msg!("tasks.col_clone", "CLONE"),
        msg!("tasks.col_issue", "ISSUE"),
        msg!("tasks.col_phase", "段階"),
        msg!("tasks.col_since", "SINCE"),
        msg!("tasks.col_session", "SESSION"),
        msg!("tasks.col_status", "状態"),
    ];
    let mut lines: Vec<[String; 7]> = vec![header];
    for row in rows {
        let task = row.task.as_ref();
        let status = row.session.as_ref().map(|peer| match idle_seconds(peer, now) {
            Some(seconds) => format!("{} {}m", peer.status, seconds / 60),
            None => peer.status.to_string(),
        });
        lines.push(
            [
                row.label(),
                row.clone.clone(),
                cell(task.map(|task| task.issue.as_str())),
                task.map_or_else(|| "-".to_string(), |task| task.phase.label()),
                cell(task.map(|task| task.since.as_str())),
                row.session_cell(),
                cell(status.as_deref()),
            ]
            .map(|text| external_text::one_line(&text)),
        );
    }
    let widths: Vec<usize> = (0..7)
        .map(|column| lines.iter().map(|line| line[column].chars().count()).max().unwrap_or(0))
        .collect();
    let mut out = Vec::new();
    for line in &lines {
        let cells: Vec<String> = line
            .iter()
            .zip(&widths)
            .map(|(text, width)| format!("{text}{}", " ".repeat(width - text.chars().count())))
            .collect();
        out.push(cells.join("  ").trim_end().to_string());
    }
    for row in rows {
        if let Some(task) = row.task.as_ref().filter(|task| task.flow == Flow::Pr) {
            out.push(external_text::one_line(&msg!(
                "tasks.row_pr",
                "{clone}: PR の形（merge は {method}）。PR {pr}・branch {branch}",
                clone = row.clone,
                method = task.merge_method.as_str(),
                pr = task.pr.map_or_else(|| "-".to_string(), |number| format!("#{number}")),
                branch = task.branch.clone().unwrap_or_else(|| "-".to_string())
            )));
        }
        if let Some(reason) = row.task.as_ref().and_then(|task| task.reason.as_ref()) {
            out.push(external_text::one_line(&msg!(
                "tasks.rejected_for",
                "{clone}: 差し戻しの理由: {reason}",
                clone = row.clone,
                reason = reason
            )));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_carries_nothing_a_terminal_would_act_on() {
        let row = |clone: &str| Row {
            worker: 2,
            clone: clone.to_string(),
            task: None,
            session: None,
        };
        // Failing example: a conceal sequence, a newline and a C1 control in a name. Passing example: Japanese stays.
        for (clone, shown) in [("a\u{1b}[8mb\nc\u{9b}d", "ab cd"), ("担当の clone", "担当の clone")] {
            let lines = table_lines(&[row(clone)], 0);
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(lines[1].contains(shown), "{lines:?}");
            assert!(
                lines.iter().all(|line| !line.chars().any(char::is_control)),
                "{lines:?}"
            );
        }
    }
}
