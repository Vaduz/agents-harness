//! `workers remove`: ends the agent of one Worker and closes its pane, unless that would lose work (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする).
//!
//! What the harness stops, even with `--check`: the minimum is reached; the agent is `busy` or `waiting` (a Claude agent whose state cannot be read is stopped too, since it cannot be confirmed idle; a Codex
//! agent's state may not be readable, so only the clone check applies when it is unknown; a pane with no agent has no state to check); the clone has changes that are not committed, or commits that are on no remote.
//! Whether the Worker still holds an Issue is the Organizer's judgement, and there is no `--force`. The clone is never removed, and the pane is closed with `kill-pane`, which ends the agent and its children.

use std::path::Path;

use crate::message::io::peers::Sessions;
use crate::phases::cli::execute::Flow;
use crate::phases::cli::real::run_phase;
use crate::{git_status, msg};

use super::limits::{check_remove, read_limits};
use super::phase::{Moment, phase_context};
use super::spawn::LAYOUT;
use super::{Ctx, refuse};
use crate::session_status::Status;
use crate::unsaved_work::{Held, Unsaved, clone_hold, clone_state, state_hold};
use crate::worker_panes::{WorkerPane, find_workers};

/// The reason to stop for the state of the agent in a pane (`state_hold`, worded for removing a Worker).
pub fn judge_status(agent: Option<&str>, status: Option<&Status>) -> Result<(), String> {
    let name = agent.unwrap_or_default();
    match state_hold(agent, status) {
        None => Ok(()),
        Some(Held::Active(status)) => Err(msg!(
            "workers.agent_busy",
            "{agent} の状態が {status} で、作業中か入力待ち。idle になってから削除する",
            agent = name,
            status = status
        )),
        Some(Held::Unreadable(status)) => Err(msg!(
            "workers.agent_unknown",
            "{agent} の状態を読めない（{status}）ので、idle と確認できない。そのペインの画面を確認する",
            agent = name,
            status = status.as_ref().map_or("-", |status| status.as_str())
        )),
    }
}

/// The reason to stop for the state of the clone (`clone_hold`, worded for removing a Worker).
pub fn judge_clone(clone: &Path, changes: &str, unpushed: usize) -> Result<(), String> {
    match clone_hold(changes, unpushed) {
        None => Ok(()),
        Some(Unsaved::Changes) => Err(msg!(
            "workers.clone_dirty",
            "clone {clone} に commit していない変更がある。commit して push してから削除する",
            clone = clone.display()
        )),
        Some(Unsaved::Unpushed(count)) => Err(msg!(
            "workers.clone_unpushed",
            "clone {clone} に、どの remote にも無い commit が {count} 件ある。push してから削除する",
            clone = clone.display(),
            count = count
        )),
    }
}

/// List separator (in the display language).
fn list_separator() -> String {
    msg!("workers.list_separator", "・")
}

/// The unmerged paths in the output of `git status --porcelain` (the two-letter codes of a conflict: `DD`, `AU`, `UD`, `UA`, `DU`, `AA`, `UU`).
fn unmerged_paths(changes: &str) -> Vec<String> {
    git_status::parse_lines(changes)
        .into_iter()
        .filter(git_status::Entry::is_unmerged)
        .map(|entry| entry.path)
        .collect()
}

/// What stays in a clone that holds the removal back, and what to do next (who types what): an operation in progress (`operations`: the marks inside the
/// git-dir, from `operations_in_progress`), the conflicted files, and the next step. The clone is never changed from here (the Organizer does not write another
/// clone's working tree), so the next step is for the agent of that clone or a person. Empty if nothing is left to say (`changes` is empty and no operation).
fn hold_detail(operations: &[String], changes: &str) -> String {
    let conflicts = unmerged_paths(changes);
    let mut parts = Vec::new();
    if !operations.is_empty() {
        parts.push(msg!(
            "workers.hold.operations",
            "途中の操作: {operations}",
            operations = operations.join(&list_separator())
        ));
    }
    if !conflicts.is_empty() {
        let shown: Vec<String> = conflicts.iter().take(5).cloned().collect();
        let more = conflicts.len().saturating_sub(5);
        parts.push(msg!(
            "workers.hold.conflicts",
            "衝突したファイル: {paths}{more}",
            paths = shown.join(&list_separator()),
            more = if more > 0 {
                msg!("workers.hold.more", " ほか {count} 件", count = more)
            } else {
                String::new()
            }
        ));
    }
    if !operations.is_empty() {
        parts.push(msg!(
            "workers.hold.next_operation",
            "次にすること: その clone のエージェントが git rebase --abort（merge の途中は git merge --abort。衝突した commit が自動のバージョンアップの commit なら git rebase --skip）を実行する。エージェントが動けないときは、人がその clone で実行する（Organizer は他の clone のワーキングツリーを変更しない）"
        ));
    } else if !changes.trim().is_empty() {
        parts.push(msg!(
            "workers.hold.next_changes",
            "次にすること: その clone のエージェントが commit して push する。変更を捨てるかは人が決める（clone の内容を削除する指定や戻す指定は無い）"
        ));
    }
    parts.join("。")
}

/// Checks the clone of a Worker: nothing uncommitted and nothing that is on no remote. A refusal for uncommitted changes also says what is left in the clone (an
/// operation in progress, conflicted files) and what to do next.
fn check_clone(clone: &Path) -> Result<(), String> {
    let (changes, unpushed) = clone_state(clone)?;
    judge_clone(clone, &changes, unpushed).map_err(|why| {
        let detail = hold_detail(&crate::process::git::operations_in_progress(clone), &changes);
        if detail.is_empty() {
            why
        } else {
            format!("{why}。{detail}")
        }
    })
}

/// The `harness sessions` status of the agent `pid` of a Worker pane (None if no session row is found for it).
pub fn agent_status(agent: Option<(i64, &'static str)>) -> Option<Status> {
    agent.and_then(|(pid, _)| Sessions::new().status_of(pid))
}

/// The Worker pane to remove, or the reason there is not exactly one for `number`.
fn pick(workers: &[WorkerPane], number: u32, own_pane: &str) -> Result<WorkerPane, String> {
    let found: Vec<&WorkerPane> = workers.iter().filter(|worker| worker.number == number).collect();
    match found[..] {
        [one] if one.pane != own_pane => Ok(one.clone()),
        _ => Err(msg!(
            "workers.remove_target",
            "Worker {number} のペイン（自分のペイン以外）が {found} 個あり、1 個ではない。harness workers list で確認する",
            number = number,
            found = found.len()
        )),
    }
}

/// `workers remove --worker <number>`. `checking` is `--check`.
pub fn remove(ctx: &Ctx, number: u32, checking: bool) -> i32 {
    match decide(ctx, number) {
        Ok(target) => carry_out(ctx, &target, checking),
        Err(problem) => refuse(&problem),
    }
}

/// The Worker to remove, after every check passed; or the reason to stop.
fn decide(ctx: &Ctx, number: u32) -> Result<WorkerPane, String> {
    let limits = read_limits()?;
    let workers = find_workers(&ctx.tmux, &ctx.session, &ctx.parent, &ctx.name)?;
    let target = pick(&workers, number, &ctx.pane)?;
    check_remove(workers.len(), limits)?;
    let agent = target.agent.map(|(_, name)| name);
    let status = agent_status(target.agent);
    judge_status(agent, status.as_ref())?;
    check_clone(&target.clone)?;
    Ok(target)
}

/// Shows what will be done, and unless `checking`, closes the pane and puts the window's panes at equal widths again.
fn carry_out(ctx: &Ctx, target: &WorkerPane, checking: bool) -> i32 {
    println!(
        "{}",
        msg!(
            "workers.plan_remove",
            "削除する Worker: 番号 {number}（ペイン {pane}・window {window}・clone {clone}。clone は削除しない）",
            number = target.number,
            pane = target.pane,
            window = target.window_name,
            clone = target.clone.display()
        )
    );
    if checking {
        run_phase(&phase_context(Moment::Remove, ctx, &target.clone, target.number), true);
        println!("\n{}", msg!("workers.checked", "--check なので何もしていない。"));
        return 0;
    }
    let closed = ctx.tmux.out(&["kill-pane", "-t", &target.pane]);
    if let Err(problem) = closed {
        return refuse(&problem.to_string());
    }
    // The window is gone when that was its only pane, and then there is nothing to arrange.
    let _ = ctx.tmux.out(&["select-layout", "-t", &target.window_id, LAYOUT]);
    println!(
        "\n{}",
        msg!(
            "workers.removed",
            "Worker {number} のペイン {pane} を閉じた。clone {clone} は残っている。",
            number = target.number,
            pane = target.pane,
            clone = target.clone.display()
        )
    );
    // The operation is done and cannot be taken back, so a `required` row that fails only makes the exit code 1.
    i32::from(run_phase(&phase_context(Moment::Remove, ctx, &target.clone, target.number), false) == Flow::Stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::{CLAUDE, CODEX};
    use std::path::PathBuf;

    fn worker(number: u32, pane: &str) -> WorkerPane {
        WorkerPane {
            number,
            pane: pane.to_string(),
            window_id: "@1".to_string(),
            window_name: "workers".to_string(),
            agent: None,
            clone: PathBuf::from("/x"),
        }
    }

    #[test]
    fn an_agent_that_is_not_idle_is_not_removed() {
        // (agent, status, stops)
        let rows: &[(Option<&str>, Option<&str>, bool)] = &[
            // Failing examples.
            (Some(CLAUDE), Some("busy"), true),
            (Some(CLAUDE), Some("waiting"), true),
            (Some(CODEX), Some("busy"), true),
            (Some(CLAUDE), Some("?"), true),
            (Some(CLAUDE), Some("thinking"), true),
            (Some(CLAUDE), None, true),
            // Passing examples: idle, no agent in the pane, and a Codex agent whose state is not readable.
            (Some(CLAUDE), Some("idle"), false),
            (None, None, false),
            (None, Some("busy"), false),
            (Some(CODEX), None, false),
            (Some(CODEX), Some("?"), false),
        ];
        for (agent, status, stops) in rows {
            let status = status.map(|word| Status::from_host(Some(word)));
            assert_eq!(
                judge_status(*agent, status.as_ref()).is_err(),
                *stops,
                "{agent:?} {status:?}"
            );
        }
    }

    #[test]
    fn a_clone_with_work_that_is_not_pushed_is_not_removed() {
        let clone = Path::new("/home/me/Code/repo2");
        // (git status --porcelain, commits on no remote, stops)
        let rows: &[(&str, usize, bool)] = &[
            (" M src/lib.rs\n", 0, true),
            ("?? note.md\n", 0, true),
            ("", 1, true),
            (" M a\n", 3, true),
            ("", 0, false),
            ("\n", 0, false),
        ];
        for (changes, unpushed, stops) in rows {
            let got = judge_clone(clone, changes, *unpushed);
            assert_eq!(got.is_err(), *stops, "{changes:?} {unpushed}");
        }
        assert!(judge_clone(clone, " M a\n", 0).unwrap_err().contains("repo2"));
    }

    // A clone stopped in a rebase on conflicts: the refusal names the operation, the conflicted files, and who types what next. The
    // passing example: a clone with only uncommitted changes gets the next step for changes, and a clean clone has nothing to say.
    #[test]
    fn a_clone_stopped_in_a_rebase_says_what_is_left_and_what_to_do() {
        let changes = "UU docs/a.md\nUU .config/mise/conf.d/agents-harness.toml\n M src/lib.rs\nAA b.md\n";
        let detail = hold_detail(&["rebase-merge".to_string()], changes);
        assert_eq!(
            detail,
            "途中の操作: rebase-merge。衝突したファイル: docs/a.md・.config/mise/conf.d/agents-harness.toml・b.md。\
             次にすること: その clone のエージェントが git rebase --abort（merge の途中は git merge --abort。衝突した commit が自動のバージョンアップの commit なら \
             git rebase --skip）を実行する。エージェントが動けないときは、人がその clone で実行する（Organizer は他の clone のワーキングツリーを変更しない）"
        );
        let many = [
            "UU f1.md", "UU f2.md", "UU f3.md", "UU f4.md", "UU f5.md", "UU f6.md", "UU f7.md",
        ]
        .join("\n");
        assert!(hold_detail(&["MERGE_HEAD".to_string()], &many).contains("f5.md ほか 2 件"));
        let plain = hold_detail(&[], " M src/lib.rs\n");
        assert!(
            plain.starts_with("次にすること: その clone のエージェントが commit して push する"),
            "{plain}"
        );
        assert!(!plain.contains("途中の操作") && !plain.contains("衝突"), "{plain}");
        assert_eq!(hold_detail(&[], ""), "");
    }

    #[test]
    fn exactly_one_pane_of_another_session_member_is_picked() {
        let workers = vec![worker(2, "%5"), worker(3, "%6"), worker(3, "%7")];
        assert_eq!(pick(&workers, 2, "%1").unwrap().pane, "%5");
        // Failing examples: no pane for the number, two panes for it, and the caller's own pane.
        assert!(pick(&workers, 4, "%1").is_err());
        assert!(pick(&workers, 3, "%1").is_err());
        assert!(pick(&workers, 2, "%5").is_err());
    }
}
