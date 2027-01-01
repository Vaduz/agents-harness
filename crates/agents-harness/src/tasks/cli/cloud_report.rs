//! `harness tasks report <Issue> --mark <id>`: what a Worker in a cloud session writes for the Organizer (→ docs/decisions/tasks.md#クラウドの-worker-の担当は同じ記録に持ち報告は-issue-の-comment-から取り込む).
//!
//! There is no task record and no session to send to there. The command checks what can be checked in the session's clone, writes the comment to a file and prints the `gh api` line that posts it: the harness itself only reads GitHub.

use super::args::Common;
use super::report::unsaved;
use super::report_content::empty_refusal;
use super::report_pr::judge_pr;
use super::session::{extra_text, join_body, plan, refused};
use crate::clone_place::here;
use crate::cloud_check::core::result::redact;
use crate::msg;
use crate::process::git::git_in;
use crate::tasks::core::cloud::{Kind, Report, TEXT_MAX, render};
use crate::tasks::core::flow::Flow;
use crate::tasks::io::github::committed_setting;

/// The file of the comment.
fn out_path(mark: &str) -> String {
    format!("/tmp/harness-cloud-report-{mark}.md")
}

pub fn write(issue: &str, mark: &str, kind: Kind, summary: Option<String>, common: &Common) -> i32 {
    match run(issue, mark, kind, summary, common) {
        Ok(code) => code,
        Err(why) => refused(&why),
    }
}

fn run(issue: &str, mark: &str, kind: Kind, summary: Option<String>, common: &Common) -> Result<i32, String> {
    if !std::env::var("CLAUDE_CODE_REMOTE").is_ok_and(|value| value == "true") {
        return Err(msg!(
            "tasks.mark_outside_cloud",
            "--mark を付ける report は、クラウドのセッションの中でだけ使う。このマシンの Worker は、--mark を付けずに harness tasks report を実行する"
        ));
    }
    if !issue.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(msg!(
            "tasks.cloud_issue_number",
            "クラウドの Worker に割り当てる Issue は、GitHub の番号で書く"
        ));
    }
    let here = here();
    let root = &here.root;
    let extra = extra_text(common)?;
    if let Some(why) = empty_refusal(summary.as_deref(), extra.as_deref(), common) {
        return Err(why);
    }
    // A question and a stop are sent in whatever state the clone is in; a report only when it would be accepted from a clone of this machine.
    let branch = if kind == Kind::Report {
        if let Some(why) = unsaved(root, &here.name)? {
            return Err(why);
        }
        if committed_setting(root)?.flow != Flow::Pr {
            return Err(msg!(
                "workers.cloud_push_flow",
                "クラウドの Worker は PR の形だけで使える。設定 [tasks] flow が push である"
            ));
        }
        judge_pr(root, false, issue)?.branch
    } else {
        // Not read for a question or a stop, and a branch the environment made is not posted.
        String::new()
    };
    let commit = git_in(root, &["rev-parse", "HEAD"], 20)
        .filter(crate::process::Done::success)
        .map(|done| done.stdout.trim().to_string())
        .ok_or_else(|| {
            msg!(
                "tasks.no_head",
                "clone {clone} の HEAD を読めない",
                clone = here.name.clone()
            )
        })?;
    let text = join_body("", extra.as_deref()).trim().to_string();
    if text.chars().count() > TEXT_MAX {
        return Err(msg!(
            "tasks.cloud_text_long",
            "本文が {max} 文字を超えている。短くする",
            max = TEXT_MAX
        ));
    }
    // The comment is public: what names the session, a token or a path of this machine is taken out of what the model wrote.
    let home = std::env::var("HOME").unwrap_or_default();
    let clone = root.display().to_string();
    let public = |written: &str| redact(written, &clone, &home);
    let report = Report {
        mark: mark.to_string(),
        issue: issue.to_string(),
        kind,
        commit,
        branch,
        summary: public(&summary.unwrap_or_default()),
        text: public(&text),
    };
    let path = out_path(mark);
    let post = format!("gh api repos/{{owner}}/{{repo}}/issues/{issue}/comments -F body=@{path}");
    if common.check {
        return Ok(plan(&msg!(
            "tasks.check_cloud_report",
            "{kind} を {path} に書き、次の行で Issue に投稿する: {post}",
            kind = kind.as_str(),
            path = path,
            post = post
        )));
    }
    std::fs::write(&path, render(&report)).map_err(|err| {
        msg!(
            "tasks.cloud_write_failed",
            "{path} を書けない: {err}",
            path = path,
            err = err
        )
    })?;
    println!(
        "{}",
        msg!(
            "tasks.cloud_written",
            "まだ届いていない。次のコマンドを、Bash の次の呼び出しで、そのまま実行する:\n{post}",
            post = post
        )
    );
    Ok(0)
}
