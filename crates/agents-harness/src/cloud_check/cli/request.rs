//! `harness cloud-check request`: decides whether the checks of a reported pull request can run in a cloud session, keeps what is asked for, and prints the commands the Organizer types. It starts nothing and writes nothing
//! to GitHub (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む).

use std::path::Path;

use crate::cloud_check::core::lines::{self, Run};
use crate::cloud_check::io::store::{Request, Store};
use crate::config::committed;
use crate::githooks::{ENTRY, HARNESS_ENTRY};
use crate::message::io::salt::salt;
use crate::msg;
use crate::pin::exe::which;
use crate::process::timed::run_with_env;
use crate::records::io::access::Use;
use crate::tasks::cli::session::{Setup, setup};
use crate::tasks::core::flow::{Flow, obstacle, obstacle_text};
use crate::tasks::core::state::{Phase, Task, by_issue, fold};
use crate::tasks::io::github::{
    ability, committed_push_check, default_branch, head_is_own, pr_by_number, prs_of_branch,
};

/// Why there is no request: the checks run on this machine (3), or the command stops (1).
enum Stop {
    /// The repository did not choose the cloud: nothing to note anywhere.
    NotChosen,
    /// The cloud was chosen and cannot be used.
    Local(String),
    Refused(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Stop {
        Stop::Refused(why)
    }
}

pub fn request(issue: &str, also: &[String]) -> i32 {
    match run(issue, also) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(Stop::NotChosen) => {
            println!(
                "{}",
                msg!(
                    "cloud_check.not_chosen",
                    "設定 [tasks] pr_checks が local なので、このマシンでチェックを実行する"
                )
            );
            3
        }
        Err(Stop::Local(why)) => {
            println!(
                "{}",
                msg!(
                    "cloud_check.local",
                    "このマシンでチェックを実行する（クラウドのセッションを使わない理由: {why}）。そのことを、検収のコメントに書く",
                    why = why
                )
            );
            3
        }
        Err(Stop::Refused(why)) => {
            eprintln!("{why}");
            1
        }
    }
}

/// `[tasks] pr_checks` as `HEAD` of the Organizer's clone holds it.
fn in_cloud(root: &Path) -> Result<bool, String> {
    let table = committed::section_at(root, "tasks")?;
    match table.get("pr_checks").map(toml::Value::as_str) {
        None => Ok(false),
        Some(Some("local")) => Ok(false),
        Some(Some("cloud")) => Ok(true),
        Some(_) => Err(msg!(
            "cloud_check.setting_invalid",
            "設定 [tasks] pr_checks の値は \"local\" か \"cloud\""
        )),
    }
}

/// `[node] install` as committed, the preparation of a new container; None when there is none.
fn preparation(root: &Path) -> Result<Option<String>, String> {
    let table = committed::section_at(root, "node")?;
    let install = table.get("install").and_then(toml::Value::as_str).unwrap_or("").trim();
    Ok(Some(install.to_string()).filter(|command| !command.is_empty()))
}

/// Whether Claude Code on this machine can send to a cloud session.
fn claude_login(root: &Path) -> Result<(), String> {
    let missing = || msg!("cloud_check.no_claude", "claude が PATH に無い");
    let claude = which("claude").ok_or_else(missing)?;
    let logged_in = run_with_env(&claude, &["auth", "status"], root, 30, &[])
        .ok()
        .and_then(|done| serde_json::from_str::<serde_json::Value>(&done.stdout).ok())
        .is_some_and(|status| {
            status.get("loggedIn") == Some(&serde_json::Value::Bool(true))
                && status.get("authMethod").and_then(serde_json::Value::as_str) == Some("claude.ai")
        });
    if logged_in {
        Ok(())
    } else {
        Err(msg!(
            "cloud_check.no_login",
            "claude.ai にログインしていない（claude auth status）"
        ))
    }
}

/// The task of `issue`, reported, in the PR flow: the only head that is sent to a cloud session is that of the Organizer's own Worker (the rule that holds for a checkout).
pub(super) fn reported_task(setup: &Setup, issue: &str) -> Result<Task, String> {
    setup.records(Use::Read)?;
    let tasks = fold(&setup.log.read().0);
    by_issue(&tasks, issue, &[Phase::Reported])
        .cloned()
        .map_err(|refusal| refusal.text())
}

/// The number and the full head of the pull request of the task, when it is the one that was reported.
fn reported_head(root: &Path, task: &Task) -> Result<(u64, String), String> {
    let differs = || {
        msg!(
            "cloud_check.pr_differs",
            "Issue {issue} の PR が、送れる形でない（OPEN で、base が既定のブランチ、head がこのリポジトリの branch で、報告した commit と同じ PR だけを送る）",
            issue = task.issue.clone()
        )
    };
    let reported = task
        .commit
        .clone()
        .filter(|commit| !commit.is_empty())
        .ok_or_else(differs)?;
    let pr = match (task.pr, task.branch.as_deref()) {
        (Some(number), _) => pr_by_number(root, number)?,
        (None, Some(branch)) => prs_of_branch(root, branch)?
            .into_iter()
            .find(|pr| pr.state == "OPEN")
            .ok_or_else(differs)?,
        (None, None) => return Err(differs()),
    };
    let base = default_branch(root)?;
    if pr.state != "OPEN" || pr.base != base || !pr.head_oid.starts_with(&reported) || !head_is_own(root, pr.number)? {
        return Err(differs());
    }
    Ok((pr.number, pr.head_oid))
}

fn run(issue: &str, also: &[String]) -> Result<String, Stop> {
    let setup = setup()?;
    let root = setup.here.root.clone();
    let store = super::session::store()?;
    if !in_cloud(&root)? {
        return Err(Stop::NotChosen);
    }
    if setup.sender.sandboxed || setup.sender.ident.starts_with("codex-") {
        return Err(Stop::Local(msg!(
            "cloud_check.codex",
            "Codex のセッションからは使わない"
        )));
    }
    claude_login(&root).map_err(Stop::Local)?;
    if let Some(blocked) = obstacle(&ability(&root, true)) {
        return Err(Stop::Local(obstacle_text(&blocked)));
    }
    let task = reported_task(&setup, issue)?;
    if task.flow != Flow::Pr {
        return Err(Stop::Local(msg!(
            "cloud_check.push_flow",
            "担当が push の形で、PR が無い"
        )));
    }
    let (pr, commit) = reported_head(&root, &task)?;
    let mut steps: Vec<String> = preparation(&root)?.into_iter().collect();
    steps.push(crate::pyshlex::join(&committed_push_check(&root)?));
    steps.extend(also.iter().cloned());
    let Some(session) = store.session() else {
        return Err(Stop::Refused(msg!(
            "cloud_check.start_first",
            "クラウドのセッションが記録されていない。次の順で実行する:\n1. {start}\n2. harness cloud-check session <1 が出した View の行のアドレス>\n3. harness cloud-check request {issue} をもう一度",
            start = lines::start_command(&format!("cloud-check-{}", crate::worker_clone::repo_name(&root))),
            issue = issue
        )));
    };
    ask(&store, &root, &session, (issue, pr, commit, steps))
}

/// Keeps the request and gives the text to print.
fn ask(
    store: &Store,
    root: &Path,
    session: &str,
    (issue, pr, commit, steps): (&str, u64, String, Vec<String>),
) -> Result<String, Stop> {
    let nonce = format!("{:08x}{:08x}", salt(), salt());
    let harness_repository = crate::config::repo_root::declares_harness(root);
    let default = default_branch(root)?;
    let run = lines::run_line(&Run {
        bootstrap: if harness_repository { HARNESS_ENTRY } else { ENTRY },
        default_branch: &default,
        pr,
        commit: &commit,
        nonce: &nonce,
        steps: &steps,
    });
    let post = lines::post_line(pr, &nonce);
    let lang = crate::tasks::cli::session::message_language();
    let send = lines::send_command(&lines::prompt(lang, &run, &post), session);
    store.write(&Request {
        issue: issue.to_string(),
        pr,
        nonce,
        commit: commit.clone(),
        steps: steps.clone(),
        asked_ms: crate::clock::now_ms(),
    })?;
    Ok(msg!(
        "cloud_check.request_printed",
        "PR #{pr} の {commit} を、次のコマンドで確認する:\n{steps}\n\n次の順で実行する:\n1. {send}\n2. harness cloud-check wait {issue}（run_in_background で実行する）\n1 が Session not found で失敗するときは、harness cloud-check session --forget の後、request をもう一度実行する。",
        pr = pr,
        commit = commit,
        steps = steps
            .iter()
            .map(|step| format!("  {step}"))
            .collect::<Vec<_>>()
            .join("\n"),
        send = send,
        issue = issue
    ))
}
