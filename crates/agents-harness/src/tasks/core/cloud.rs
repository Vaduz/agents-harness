//! A task of a Worker that runs in a cloud session (→ docs/decisions/tasks.md#クラウドの-worker-の担当は同じ記録に持ち報告は-issue-の-comment-から取り込む): how its name is told apart from a clone's, the id each message to it carries, and the block it writes on the Issue. No disk, no process.

use serde_json::{Value, json};

use crate::marked::{self, Broken};

/// What the name of a cloud Worker starts with. It is not a number, so it is never read as the number of a clone.
const PREFIX: &str = "cloud-";

/// What is added to the number of a cloud Worker for the `worker` of its records, which has to be a number: no clone has such a number, so no reader takes the record for one of this machine's.
const NUMBER_BASE: u32 = 1000;

/// The tag of the markers of a report (→ `crate::marked`).
const TAG: &str = "harness-cloud-report";

/// The longest text a block holds, so that the comment stays under GitHub's limit with the footer a session appends.
pub const TEXT_MAX: usize = 40_000;

/// The number of a name (`cloud-2` is 2), or None when `text` is not the name of a cloud Worker.
pub fn number_of(text: &str) -> Option<u32> {
    let digits = text.strip_prefix(PREFIX)?;
    let number: u32 = digits.parse().ok()?;
    ((1..NUMBER_BASE).contains(&number) && digits == number.to_string()).then_some(number)
}

pub fn is_cloud(name: &str) -> bool {
    number_of(name).is_some()
}

pub fn name_of(number: u32) -> String {
    format!("{PREFIX}{number}")
}

/// The `worker` of a record of the cloud Worker `name`.
pub fn record_number(name: &str) -> u32 {
    NUMBER_BASE + number_of(name).unwrap_or(0)
}

/// The id of a message to a cloud Worker: it stands where the id of a `harness message` stands in the record, and the report that answers the message repeats it.
pub fn mark(first: u32, second: u32) -> String {
    format!("{PREFIX}{first:08x}{second:08x}")
}

pub fn is_mark(text: &str) -> bool {
    text.strip_prefix(PREFIX)
        .is_some_and(|hex| hex.len() == 16 && hex.chars().all(|ch| matches!(ch, '0'..='9' | 'a'..='f')))
}

/// What a block says: the work is done, there is a question, or the Worker cannot go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Report,
    Question,
    Blocked,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Report => "report",
            Kind::Question => "question",
            Kind::Blocked => "blocked",
        }
    }

    fn parse(text: &str) -> Option<Kind> {
        [Kind::Report, Kind::Question, Kind::Blocked]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub mark: String,
    pub issue: String,
    pub kind: Kind,
    /// The 40 digits of HEAD of the session's clone.
    pub commit: String,
    /// The branch HEAD is on, empty for none.
    pub branch: String,
    pub summary: String,
    pub text: String,
}

/// The comment the Worker posts.
pub fn render(report: &Report) -> String {
    let value = json!({
        "mark": report.mark,
        "issue": report.issue,
        "kind": report.kind.as_str(),
        "commit": report.commit,
        "branch": report.branch,
        "summary": report.summary,
        "text": report.text,
    });
    format!("harness cloud-report\n\n{}", marked::block(TAG, &report.mark, &value))
}

fn read(value: &Value, mark: &str, issue: &str) -> Option<Report> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let report = Report {
        mark: text("mark")?,
        issue: text("issue")?,
        kind: Kind::parse(&text("kind")?)?,
        commit: text("commit")?,
        branch: text("branch")?,
        summary: text("summary")?,
        text: text("text")?,
    };
    let commit = report.commit.len() == 40 && report.commit.chars().all(|ch| ch.is_ascii_hexdigit());
    (report.mark == mark && report.issue == issue && commit).then_some(report)
}

/// The blocks that answer the message `mark` about `issue`, among the comments (the association of the author, the body) oldest first; the last one is what the Worker says now. Only a comment of somebody with a part in the repository is read.
/// A block that was changed or cannot be read is Err.
pub fn answers<'a>(
    comments: impl IntoIterator<Item = (&'a str, &'a str)>,
    mark: &str,
    issue: &str,
) -> Vec<Result<Report, Broken>> {
    comments
        .into_iter()
        .filter(|(association, _)| marked::trusted(association))
        .flat_map(|(_, body)| marked::blocks(body, TAG, mark))
        .map(|found| found.and_then(|value| read(&value, mark, issue).ok_or(Broken)))
        .collect()
}

/// Whether `branch` may be given to git as a branch name: it was read from a comment.
pub fn safe_branch(branch: &str) -> bool {
    !branch.is_empty()
        && !branch.starts_with(['-', '/', '.'])
        && !branch.ends_with(['/', '.'])
        && !branch.contains("..")
        && !branch.contains("//")
        && branch.chars().all(|ch| ch.is_alphanumeric() || "-_./#".contains(ch))
}

/// What the record of a cloud Worker's session says of the Issues given before it: a name is used again once its record is removed, and the log keeps the tasks under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Earlier {
    /// It cannot be told what the session has been given: a record of an earlier version, or something has been sent to it.
    Unknown,
    /// The log had no task under the name when the session was started, and nothing has been sent to it since.
    Nothing,
    /// The mark of the last assignment an earlier session of the name was given, and nothing has been sent to this one since.
    Task(String),
}

/// Whether the session gets `/clear` before the assignment of `issue`: it does when it has worked on another Issue, or when that cannot be known. `last` is the Issue and the mark of the last assignment the log
/// has under the Worker's name.
pub fn clear_first(last: Option<(&str, Option<&str>)>, issue: &str, earlier: &Earlier) -> bool {
    match last {
        None => *earlier == Earlier::Unknown,
        Some((held, _)) if held == issue => false,
        Some((_, mark)) => !matches!(earlier, Earlier::Task(before) if mark == Some(before.as_str())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARK: &str = "cloud-0123456789abcdef";

    fn report(kind: Kind, mark: &str, commit: char) -> Report {
        Report {
            mark: mark.to_string(),
            issue: "712".to_string(),
            kind,
            commit: commit.to_string().repeat(40),
            branch: "issue-712".to_string(),
            summary: "done".to_string(),
            text: "a\n```\nb".to_string(),
        }
    }

    fn found(comments: &[(&str, String)]) -> Option<Result<Report, Broken>> {
        answers(
            comments.iter().map(|(association, body)| (*association, body.as_str())),
            MARK,
            "712",
        )
        .pop()
    }

    #[test]
    fn clear_is_sent_unless_the_session_has_worked_on_no_other_issue() {
        let before = "cloud-1111111111111111";
        let own = Some("cloud-2222222222222222");
        let earlier = Earlier::Task(before.to_string());
        // Failing (no `/clear`): nothing under the name, the same Issue again, and a task that is still the earlier session's.
        for (last, record) in [
            (None, Earlier::Nothing),
            (None, earlier.clone()),
            (Some(("713", own)), Earlier::Unknown),
            (Some(("713", own)), Earlier::Nothing),
            (Some(("712", Some(before))), earlier.clone()),
        ] {
            assert!(!clear_first(last, "713", &record), "{last:?} {record:?}");
        }
        // Passing: a task of this session, a record that cannot tell, and a log line without a mark.
        for (last, record) in [
            (None, Earlier::Unknown),
            (Some(("712", own)), earlier.clone()),
            (Some(("712", own)), Earlier::Nothing),
            (Some(("712", own)), Earlier::Unknown),
            (Some(("712", None)), earlier),
            (Some(("712", None)), Earlier::Unknown),
        ] {
            assert!(clear_first(last, "713", &record), "{last:?} {record:?}");
        }
    }

    #[test]
    fn a_name_and_a_mark_are_not_what_a_clone_or_a_message_has() {
        assert!(is_cloud("cloud-1") && is_cloud("cloud-12"));
        for text in [
            "2",
            "cloud-",
            "cloud-0",
            "cloud-01",
            "cloud-+1",
            "Cloud-1",
            "cloud1",
            "cloud-1000",
        ] {
            assert!(!is_cloud(text), "{text}");
        }
        assert_eq!(record_number("cloud-2"), 1002);
        assert!(is_mark(MARK) && is_mark(&mark(1, u32::MAX)));
        for text in [
            "m-1-12345678",
            "cloud-1",
            "cloud-0123456789ABCDEF",
            "cloud-0123456789abcdef0",
        ] {
            assert!(!is_mark(text), "{text}");
        }
    }

    #[test]
    fn the_last_block_of_this_message_from_somebody_with_a_part_is_read() {
        let ok = render(&report(Kind::Report, MARK, 'a'));
        let read = |body: &str, by: &'static str| found(&[(by, body.to_string())]);
        // Passing: by the owner, with the line the environment adds at the end.
        assert_eq!(
            read(&format!("{ok}\nGenerated by Claude Code\n"), "OWNER"),
            Some(Ok(report(Kind::Report, MARK, 'a')))
        );
        // Failing: by somebody with no part, an answer to an earlier message, and the inside changed.
        assert_eq!(read(&ok, "NONE"), None);
        let old = render(&report(Kind::Report, "cloud-ffffffffffffffff", 'a'));
        assert_eq!(read(&old, "OWNER"), None);
        assert_eq!(read(&ok.replace("\"done\"", "\"done!\""), "OWNER"), Some(Err(Broken)));
        // A later block takes the place of an earlier one, whoever without a part writes after it.
        let question = render(&report(Kind::Question, MARK, 'b'));
        let comments = [
            ("OWNER", question),
            ("OWNER", ok.clone()),
            ("NONE", ok.replace("done", "no")),
        ];
        assert_eq!(found(&comments), Some(Ok(report(Kind::Report, MARK, 'a'))));
    }

    #[test]
    fn a_branch_that_git_would_read_as_something_else_is_not_taken() {
        for name in ["issue-712", "claude/a.b_c"] {
            assert!(safe_branch(name), "{name}");
        }
        for name in ["", "-x", "a..b", "a b", "a:b", "+a", "a/", "/a", "a*"] {
            assert!(!safe_branch(name), "{name}");
        }
    }
}
