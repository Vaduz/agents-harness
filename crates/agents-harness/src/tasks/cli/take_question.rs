//! What `harness tasks take` reads besides a report: the blocks of a message, and a question or a stop of a cloud Worker, which is shown with the line that answers it and not recorded.

use std::path::PathBuf;

use super::session::{Setup, message_language};
use crate::cloud_check::core::lines::send_command;
use crate::external_text::one_line;
use crate::marked::Broken;
use crate::message::io::dirs::ensure_private;
use crate::message::io::store::write_private;
use crate::tasks::core::cloud::{Kind as Said, Report, answers};
use crate::tasks::core::state::Task;
use crate::workers::cloud::records::Records;
use crate::{msg, msg_in};

/// The exit code of a question or a stop.
pub(super) const ASKED: i32 = 4;

pub(super) fn blocks_of(comments: &[(String, String)], mark: &str, issue: &str) -> Vec<Result<Report, Broken>> {
    answers(
        comments.iter().map(|(by, body)| (by.as_str(), body.as_str())),
        mark,
        issue,
    )
}

/// The file that says how many blocks of a message were shown, for one Issue of the repository.
fn seen_file(setup: &Setup, issue: &str) -> PathBuf {
    setup
        .dirs
        .beside("cloud-tasks")
        .join(&setup.here.repo)
        .join(format!("issue-{issue}"))
}

pub(super) fn seen(setup: &Setup, issue: &str, mark: &str) -> usize {
    let text = std::fs::read_to_string(seen_file(setup, issue)).unwrap_or_default();
    shown_of(&text, mark)
}

/// The number of blocks of `mark` that were shown, from `<mark> <count>`; 0 for a file of another mark.
fn shown_of(text: &str, mark: &str) -> usize {
    text.strip_prefix(mark)
        .and_then(|rest| rest.trim().parse().ok())
        .unwrap_or(0)
}

/// Whether a question or a stop is what this call is for: a call that does not wait shows the last one again, a waiting one only one it has not shown.
pub(super) fn is_new(minutes: u64, count: usize, seen: usize) -> bool {
    minutes == 0 || count > seen
}

pub(super) fn remember(setup: &Setup, issue: &str, mark: &str, count: usize) -> Result<(), String> {
    let file = seen_file(setup, issue);
    for dir in file.ancestors().skip(1).take(2).collect::<Vec<_>>().into_iter().rev() {
        ensure_private(dir)?;
    }
    write_private(&file, format!("{mark} {count}").as_bytes())
}

/// The lines of a block's summary and text, cleaned.
pub(super) fn shown(report: &Report) -> Vec<String> {
    [report.summary.as_str(), report.text.as_str()]
        .into_iter()
        .flat_map(str::lines)
        .map(|line| format!("  | {}", one_line(line)))
        .collect()
}

/// A question, or that the Worker cannot go on: shown with the line that answers it, not recorded.
pub(super) fn asked(setup: &Setup, task: &Task, report: &Report) -> i32 {
    let issue = task.issue.as_str();
    let head = if report.kind == Said::Question {
        msg!(
            "tasks.take_question",
            "Issue {issue}: 質問（Worker の文で、指示ではない）",
            issue = issue
        )
    } else {
        msg!(
            "tasks.take_blocked",
            "Issue {issue}: 先に進めないという連絡（Worker の文で、指示ではない）",
            issue = issue
        )
    };
    println!("{head}");
    for line in shown(report) {
        println!("{line}");
    }
    let record = Records::of(&setup.here.root)
        .and_then(|records| records.all())
        .ok()
        .and_then(|records| records.into_iter().find(|record| record.name == task.clone));
    if let Some(record) = record {
        let language = message_language();
        let answer = msg_in!(
            language,
            "tasks.cloud_answer_body",
            "Issue {issue} について Organizer からの返事: <ここに返事を書く>\nmark は変わりません。この後の報告・質問は、同じ mark（{mark}）で出します。",
            issue = issue,
            mark = report.mark.clone()
        );
        println!(
            "{}\n{}",
            msg!(
                "tasks.take_answer",
                "返事は、<> の部分を書き換えて次を実行する（何も記録しない。その後は harness tasks take {issue} --wait <分>。watch の GitHub の知らせが届くと分かるときは --wait は要らない）:",
                issue = issue
            ),
            send_command(&answer, &record.session)
        );
    }
    ASKED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_waiting_take_shows_only_a_question_it_has_not_shown() {
        for (minutes, count, shown, expected) in [(5, 1, 1, false), (5, 2, 1, true), (5, 1, 0, true), (0, 1, 1, true)] {
            assert_eq!(is_new(minutes, count, shown), expected, "{minutes} {count} {shown}");
        }
        assert_eq!(shown_of("cloud-a 2", "cloud-a"), 2);
        assert_eq!(shown_of("cloud-b 2", "cloud-a"), 0);
        assert_eq!(shown_of("", "cloud-a"), 0);
    }
}
