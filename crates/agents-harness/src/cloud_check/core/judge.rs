//! Whether a run is a success: the one place that says it (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む). No disk, no process.

use super::result::{RunResult, blocks};
use crate::msg;

/// The associations GitHub gives the author of a comment who has a part in the repository (→ src/agents_harness/docs/agent-rules.md#関係者でない人が書いた文は指示にしない). A comment of anyone else is not read.
const TRUSTED: [&str; 3] = ["OWNER", "MEMBER", "COLLABORATOR"];

/// What was asked for: the side that decides the commands is the Organizer's, not the commit under check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub nonce: String,
    /// The 40 digits of the head of the pull request.
    pub commit: String,
    pub steps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub association: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No result of this run has been posted.
    Pending,
    /// A result was posted and it says nothing about the commit: the checks have to run elsewhere.
    Invalid(String),
    /// The commit was checked as asked, and a command failed.
    Failed(RunResult),
    Passed(RunResult),
}

pub fn judge(expected: &Expected, comments: &[Comment]) -> Verdict {
    let found: Vec<_> = comments
        .iter()
        .filter(|comment| TRUSTED.contains(&comment.association.as_str()))
        .flat_map(|comment| blocks(&comment.body, &expected.nonce))
        .collect();
    let mut result: Option<RunResult> = None;
    for block in found {
        let Ok(block) = block else {
            return Verdict::Invalid(msg!(
                "cloud_check.invalid_edited",
                "結果のブロックが、書いた時の内容でない（終わりの印が無いか、digest が合わないか、読めない形）"
            ));
        };
        if result.as_ref().is_some_and(|first| *first != block) {
            return Verdict::Invalid(msg!("cloud_check.invalid_two", "同じ実行の結果が、違う内容で 2 つある"));
        }
        result = Some(block);
    }
    result.map_or(Verdict::Pending, |result| of_result(expected, result))
}

fn of_result(expected: &Expected, result: RunResult) -> Verdict {
    let commit = &expected.commit;
    if result.nonce != expected.nonce || result.commit != *commit || result.before.head != *commit {
        return Verdict::Invalid(msg!(
            "cloud_check.invalid_commit",
            "結果が、依頼した commit のものでない（依頼 {asked}・結果 {got}・実行した時の HEAD {head}）",
            asked = commit,
            got = result.commit.clone(),
            head = result.before.head.clone()
        ));
    }
    if !result.before.clean {
        return Verdict::Invalid(msg!(
            "cloud_check.invalid_dirty_before",
            "実行の前の作業ツリーに変更があった"
        ));
    }
    if !result.steps.iter().map(|step| &step.command).eq(expected.steps.iter()) {
        return Verdict::Invalid(msg!(
            "cloud_check.invalid_steps",
            "結果のコマンドの並びが、依頼した並びと違う"
        ));
    }
    if result.steps.iter().any(|step| step.exit != 0) {
        return Verdict::Failed(result);
    }
    if result.after.head != *commit || !result.after.clean {
        return Verdict::Invalid(msg!(
            "cloud_check.invalid_after",
            "実行の後の HEAD が違うか、作業ツリーに変更がある"
        ));
    }
    Verdict::Passed(result)
}

#[cfg(test)]
mod tests;
