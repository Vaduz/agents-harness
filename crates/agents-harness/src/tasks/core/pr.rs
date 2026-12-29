//! The judgements about a pull request in the PR flow: whether a report can be made, and whether an acceptance can be recorded (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ). The facts are read by the caller (`tasks::io::github`); nothing here reads a disk or starts a process.

use crate::msg;

/// What GitHub says of one pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrView {
    pub number: u64,
    /// `OPEN`, `CLOSED` or `MERGED`.
    pub state: String,
    pub head_oid: String,
    pub base: String,
    pub title: String,
    pub body: String,
}

/// Whether the branch holds the tip of the default branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follows {
    /// It holds the tip that was just fetched.
    Yes,
    /// It does not.
    No,
    /// It holds the tip that was fetched last (nothing could be fetched here: Codex's sandbox).
    YesButStale,
}

/// The facts a report is judged on. `prs` is None where GitHub cannot be asked (Codex's sandbox).
pub struct ReportFacts<'a> {
    pub issue: &'a str,
    /// The branch HEAD is on, None for a detached HEAD.
    pub branch: Option<&'a str>,
    pub default_branch: &'a str,
    pub head: &'a str,
    /// What `origin/<branch>` points at, None when there is no such branch on the remote.
    pub remote_head: Option<&'a str>,
    pub follows: Follows,
    pub prs: Option<&'a [PrView]>,
}

/// What a report may say beyond what was checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    pub branch: String,
    /// The number of the pull request; None when GitHub could not be asked.
    pub pr: Option<u64>,
    /// The pull request was not looked at (Codex's sandbox), so the Organizer has to.
    pub pr_unverified: bool,
    /// The default branch was not fetched, so what the branch holds may be old.
    pub fresh_unverified: bool,
}

/// Whether `text` names `#<issue>` (the digits end there: a longer number that starts with the same digits is another Issue).
pub fn names_issue(text: &str, issue: &str) -> bool {
    mentions(text, issue).next().is_some()
}

/// The byte offsets of `#<issue>` in `text`.
fn mentions<'a>(text: &'a str, issue: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.match_indices('#').filter_map(move |(at, _)| {
        let rest = &text[at + 1..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (digits == issue).then_some(at)
    })
}

/// Whether the body says `Fix #<issue>` in a form GitHub closes the Issue by: `fix`, `fixes`, `fixed`, `close`, `closes`, `closed`, `resolve`, `resolves` or `resolved` (any case), an optional colon and spaces, then `#<issue>`.
pub fn closes_issue(body: &str, issue: &str) -> bool {
    const WORDS: [&str; 9] = [
        "fix", "fixes", "fixed", "close", "closes", "closed", "resolve", "resolves", "resolved",
    ];
    mentions(body, issue).any(|at| {
        let before = body[..at]
            .trim_end_matches(' ')
            .trim_end_matches(':')
            .trim_end_matches(' ');
        let word: String = before
            .chars()
            .rev()
            .take_while(char::is_ascii_alphabetic)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let start = before.len() - word.len();
        let alone = before[..start]
            .chars()
            .next_back()
            .is_none_or(|ch| !ch.is_alphanumeric());
        alone && WORDS.contains(&word.to_ascii_lowercase().as_str())
    })
}

/// The form a title is asked to have, for the text of a refusal.
fn title_form(issue: &str) -> String {
    msg!("tasks.pr_title_form", "type: 要約（#{issue}）", issue = issue)
}

/// The first reason a report cannot be made in the PR flow, or the judgement. The order is the order the Worker fixes things in: the branch, what is pushed, what follows the default branch, then the pull request.
pub fn judge_report(facts: &ReportFacts) -> Result<Judged, String> {
    let Some(branch) = facts.branch else {
        return Err(msg!(
            "tasks.pr_detached",
            "HEAD が branch に居ない（detached）。PR の形では、branch で作業して push し、PR を出してから報告する"
        ));
    };
    if branch == facts.default_branch {
        return Err(msg!(
            "tasks.pr_on_default",
            "既定のブランチ（{branch}）に居る。PR の形では、branch を切って commit し、push して PR を出してから報告する",
            branch = branch
        ));
    }
    if facts.remote_head != Some(facts.head) {
        return Err(msg!(
            "tasks.pr_not_pushed",
            "origin/{branch} が HEAD と一致しない。branch を push してから報告する",
            branch = branch
        ));
    }
    if facts.follows == Follows::No {
        return Err(msg!(
            "tasks.pr_behind_default",
            "branch が origin/{default} の先頭を含まない。origin/{default} を branch に merge し、チェックをもう一度実行して push し、もう一度報告する（rebase して force push はしない）",
            default = facts.default_branch
        ));
    }
    let fresh_unverified = facts.follows == Follows::YesButStale;
    let Some(prs) = facts.prs else {
        return Ok(Judged {
            branch: branch.to_string(),
            pr: None,
            pr_unverified: true,
            fresh_unverified,
        });
    };
    let open: Vec<&PrView> = prs.iter().filter(|pr| pr.state == "OPEN").collect();
    let pr = match open[..] {
        [] => {
            return Err(msg!(
                "tasks.pr_none",
                "branch {branch} の OPEN の PR が無い。gh pr create で、本文に Fix #{issue} と書いて出してから報告する",
                branch = branch,
                issue = facts.issue
            ));
        }
        [one] => one,
        _ => {
            let numbers: Vec<String> = open.iter().map(|pr| format!("#{}", pr.number)).collect();
            return Err(msg!(
                "tasks.pr_several",
                "branch {branch} の OPEN の PR が複数ある（{numbers}）。1 つにしてから報告する",
                branch = branch,
                numbers = numbers.join(&msg!("tasks.pr_list_separator", "・"))
            ));
        }
    };
    if pr.base != facts.default_branch {
        return Err(msg!(
            "tasks.pr_wrong_base",
            "PR #{number} の base が {base}。既定のブランチ（{default}）に向けてから報告する",
            number = pr.number,
            base = pr.base.clone(),
            default = facts.default_branch
        ));
    }
    if pr.head_oid != facts.head {
        return Err(msg!(
            "tasks.pr_head_differs",
            "PR #{number} の head が HEAD と違う。push が PR に届いてから報告する",
            number = pr.number
        ));
    }
    if pr.title.trim().is_empty() || !names_issue(&pr.title, facts.issue) {
        return Err(msg!(
            "tasks.pr_title",
            "PR #{number} の title が、Issue {issue} を名指す形でない。「{form}」の形にする（squash の commit の件名になる）",
            number = pr.number,
            issue = facts.issue,
            form = title_form(facts.issue)
        ));
    }
    if !closes_issue(&pr.body, facts.issue) {
        return Err(msg!(
            "tasks.pr_body",
            "PR #{number} の本文に Fix #{issue} が無い。本文に Fix #{issue} と書く（merge で Issue が閉じる）",
            number = pr.number,
            issue = facts.issue
        ));
    }
    Ok(Judged {
        branch: branch.to_string(),
        pr: Some(pr.number),
        pr_unverified: false,
        fresh_unverified,
    })
}

/// The reason an acceptance cannot be recorded in the PR flow, or None. It can when the pull request is merged and the head that was merged is the commit that was reported (`reported` is the 12 digits the report records, or the whole id), or, when the branch moved after the report, the head the Organizer names with `--head` (`named`, lower-case hex of 12 digits or more; the form is checked where the arguments are read). A head nobody named is never accepted. An empty `reported` is refused with or without `named`.
pub fn refuse_accept(pr: &PrView, reported: &str, issue: &str, named: Option<&str>) -> Option<String> {
    if pr.state != "MERGED" {
        return Some(msg!(
            "tasks.accept_not_merged",
            "PR #{number} は merge されていない（{state}）。レビューして gh pr merge を実行してから、受け入れる",
            number = pr.number,
            state = pr.state.clone()
        ));
    }
    let merged: String = pr.head_oid.chars().take(12).collect();
    if reported.is_empty() {
        return Some(msg!(
            "tasks.accept_no_reported",
            "Issue {issue} の報告に commit が無いので、PR #{number} で merge された head（{merged}）と比べられない。harness tasks withdraw で取り下げる",
            issue = issue,
            number = pr.number,
            merged = merged
        ));
    }
    if let Some(named) = named {
        return (!pr.head_oid.starts_with(named)).then(|| {
            msg!(
                "tasks.accept_head_differs",
                "--head の値（{named}）が、PR #{number} で merge された head（{merged}）と違う。確認した head を書く",
                named = named,
                number = pr.number,
                merged = merged
            )
        });
    }
    (!pr.head_oid.starts_with(reported)).then(|| {
        msg!(
            "tasks.accept_other_head",
            "PR #{number} で merge された head（{merged}）が、報告した commit（{reported}）と違う。報告の後に branch が進んでいる。merge した head の差分を確認してから、harness tasks accept {issue} --head {merged} を実行すると受け入れを記録する",
            number = pr.number,
            merged = merged,
            reported = reported,
            issue = issue
        )
    })
}

#[cfg(test)]
mod tests;
