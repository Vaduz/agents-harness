//! What the clone group says: the events of a fetch, a refusal, a dry run, and a pull.
//!
//! Each function returns events as `(mark, text, tone)`, **plain text**: the screen paints them, and `watch.jsonl` must not hold escape sequences. The first row of a
//! report is the event and the rest are indented detail rows, so nothing lands outside the frame, and a pipe that takes one line at a time reads the same material.

use crate::msg;
use crate::watch::cli::tree::Pending;
use crate::watch::cli::tree::settings::server::ServerSpec;
use crate::watch::core::git_output::Incoming;
use crate::watch::core::plan::{AfterPullHook, Plan, describe_plan};
use crate::watch::core::tree_state::Occupant;
use crate::watch::core::types::{
    clone::{IncomingCommit, IncomingView},
    event::{Mark, Tone},
};

/// An event before it gets a time: its mark, its text, and its tone.
pub type Said = (Mark, String, Option<Tone>);

/// Commits and paths are **not all printed**. Forty of them arriving on a Monday must not scroll the terminal away, and what is left out is announced rather than cut silently.
const MAX_COMMITS_SHOWN: usize = 10;
const MAX_PATHS_SHOWN: usize = 15;
/// How many incoming paths the snapshot keeps for the screen to fold by directory.
const MAX_PATHS_KEPT: usize = 400;

pub(super) fn detail(text: String) -> Said {
    (Mark::Info, format!("  {text}"), Some(Tone::Dim))
}

pub(super) fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

/// `git fetch` failed. The watch goes on.
pub fn fetch_failed(detail: &str) -> Said {
    (
        Mark::Warn,
        msg!(
            "watch.tree.fetch_failed",
            "git fetch が失敗した。監視は続ける: {detail}",
            detail = detail
        ),
        None,
    )
}

/// The clone is level with the remote (only with `--verbose`).
pub fn in_sync(remote: &str, sha: &str) -> Said {
    (
        Mark::Info,
        msg!(
            "watch.tree.in_sync",
            "{remote} と同じ（{sha}）",
            remote = remote,
            sha = short(sha)
        ),
        Some(Tone::Dim),
    )
}

/// The pull is refused because a blocked path is among the incoming ones.
pub fn refused_blocked(incoming: &Incoming, remote: &str, plan: &Plan) -> Vec<Said> {
    let mut said = vec![(
        Mark::Warn,
        msg!(
            "watch.tree.waiting_blocked",
            "{count} commit が {remote} で待っているが、pull しない",
            count = incoming.behind,
            remote = remote
        ),
        None,
    )];
    for blocker in &plan.blockers {
        said.push(detail(format!("{} - {}", blocker.path, blocker.reason)));
    }
    said.push(detail(msg!(
        "watch.tree.pull_by_hand",
        "内容を確認して、手動で pull すること。"
    )));
    said
}

/// The pull is refused because it would overwrite uncommitted changes.
pub fn refused_dirty(incoming: &Incoming, remote: &str, conflicts: &[String]) -> Vec<Said> {
    let mut said = vec![(
        Mark::Warn,
        msg!(
            "watch.tree.waiting_dirty",
            "{count} commit が {remote} で待っているが、未 commit の変更と重なる",
            count = incoming.behind,
            remote = remote
        ),
        None,
    )];
    for path in conflicts {
        said.push(detail(path.clone()));
    }
    said.push(detail(msg!("watch.tree.commit_or_restore", "commit するか戻すこと。")));
    said
}

/// The pull is refused because an agent session works in the clone. `allowed` is `[watch] pull_allow_roles`: when it is empty the lines are the plain ones (who and where); when roles
/// are listed, each line also says the role of the session, or that it cannot be read (told apart from a role that is merely not listed), and the hint names the listed roles.
pub fn refused_occupied(occupants: &[Occupant], allowed: &[String]) -> Vec<Said> {
    let listed = !allowed.is_empty();
    let mut said = vec![(
        Mark::Warn,
        if listed {
            msg!(
                "watch.tree.occupied_roles",
                "この clone では、pull_allow_roles に無い役割か、役割が読めないエージェントのセッションが動いているので、pull はしない（merge が編集中の clone を変えるため）"
            )
        } else {
            msg!(
                "watch.tree.occupied",
                "この clone ではエージェントのセッションが動いているので、pull はしない（merge が編集中の clone を変えるため）"
            )
        },
        None,
    )];
    for occupant in occupants {
        let line = format!("{} (pid {}) {}", occupant.agent, occupant.pid, occupant.cwd);
        if !listed {
            said.push(detail(line));
            continue;
        }
        said.push(detail(match &occupant.role {
            Some(role) => msg!(
                "watch.tree.occupant_role",
                "{line}（役割 {role}）",
                line = line,
                role = role
            ),
            None => msg!(
                "watch.tree.occupant_role_unreadable",
                "{line}（役割が読めない）",
                line = line
            ),
        }));
    }
    said.push(detail(if listed {
        msg!(
            "watch.tree.occupied_roles_hint",
            "pull を許す役割は {roles}。役割はハーネスが起動したペインの AGENT_ROLE で、持たないセッション（手動で起動したものなど）は許されない。",
            roles = allowed.join(&msg!("watch.list_separator", "・"))
        )
    } else {
        msg!(
            "watch.tree.occupied_hint",
            "pull を使うのは、人が編集しない配信用の別の checkout にすること。"
        )
    }));
    said
}

/// The sessions have not been read yet, so nothing is pulled yet.
pub fn waiting_for_sessions() -> Said {
    (
        Mark::Info,
        msg!(
            "watch.tree.waiting_sessions",
            "エージェントのセッションの一覧を読むまで、pull は待つ"
        ),
        Some(Tone::Dim),
    )
}

/// What each restart would actually do, for the servers that can say: a plan saying `restart web` does not tell anybody whether that means building first, and a dry run
/// exists precisely to be read before trusting the real one.
fn restart_steps(plan: &Plan, servers: &[ServerSpec]) -> Vec<Said> {
    plan.restart
        .iter()
        .filter_map(|id| {
            let steps = servers.iter().find(|server| &server.id == id)?.restart_steps();
            (!steps.is_empty()).then(|| detail(format!("{id}: {}", steps.join(" → "))))
        })
        .collect()
}

/// The dry-run report, which says what would arrive in the same shape as what did. `prefixed` marks it `(dry-run)` for a run that was asked to be one (`--dry-run`); `--once`
/// always reports this way and needs no mark.
pub fn dry_run(
    pending: &Pending,
    manager: &str,
    hooks: &[&AfterPullHook],
    servers: &[ServerSpec],
    prefixed: bool,
) -> Vec<Said> {
    let Pending { incoming, plan } = pending;
    // Named rather than counted: the point of a dry run is seeing which commands would run.
    let then = if hooks.is_empty() {
        String::new()
    } else {
        msg!(
            "watch.tree.then_hooks",
            " その後 {labels}",
            labels = hooks
                .iter()
                .map(|hook| hook.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let head = msg!(
        "watch.tree.would_come_in",
        "{count} commit が入る → {what}{then}",
        count = incoming.behind,
        what = describe_plan(plan, manager),
        then = then
    );
    let head = if prefixed {
        format!("{} {head}", msg!("watch.tree.dry_run_mark", "（dry-run）"))
    } else {
        head
    };
    let mut said = vec![(Mark::Change, head, None)];
    let shown = incoming.paths.iter().take(MAX_PATHS_SHOWN);
    said.extend(shown.map(|path| detail(path.clone())));
    let rest = incoming.paths.len().saturating_sub(MAX_PATHS_SHOWN);
    if rest > 0 {
        said.push(detail(msg!(
            "watch.tree.more_files",
            "... あと {count} ファイル",
            count = rest
        )));
    }
    said.extend(restart_steps(plan, servers));
    said
}

/// The material of the incoming view, with the commits and the paths capped as the screen's report is.
pub fn incoming_view(incoming: &Incoming, plan_text: &str, now_ms: i64) -> IncomingView {
    IncomingView {
        now_ms,
        from_sha: incoming.from_sha.clone(),
        to_sha: incoming.sha.clone(),
        commits: incoming
            .commits
            .iter()
            .take(MAX_COMMITS_SHOWN)
            .map(|commit| IncomingCommit {
                sha: commit.sha.clone(),
                subject: commit.subject.clone(),
                author: commit.author.clone(),
                at_ms: commit.at_ms,
            })
            .collect(),
        total_commits: incoming.behind,
        files: incoming.paths.iter().take(MAX_PATHS_KEPT).cloned().collect(),
        total_files: if incoming.stat.files > 0 {
            incoming.stat.files
        } else {
            u32::try_from(incoming.paths.len()).unwrap_or(u32::MAX)
        },
        insertions: incoming.stat.insertions,
        deletions: incoming.stat.deletions,
        plan: plan_text.to_string(),
    }
}

/// What a pull brought: one heading, then the commits, the diff summary, and what follows. `view` is read **before the merge** (afterwards there are no incoming commits).
pub fn pulled(view: &IncomingView) -> Vec<Said> {
    let mut said = vec![(
        Mark::Change,
        msg!(
            "watch.tree.pulled",
            "{count} commit を pull した  {from} -> {to}",
            count = view.total_commits,
            from = short(&view.from_sha),
            to = short(&view.to_sha)
        ),
        None,
    )];
    for commit in &view.commits {
        said.push(detail(format!(
            "{} {} ({})",
            short(&commit.sha),
            commit.subject,
            commit.author
        )));
    }
    let left = (view.total_commits as usize).saturating_sub(view.commits.len());
    if left > 0 {
        said.push(detail(msg!(
            "watch.tree.more_commits",
            "... あと {count} commit",
            count = left
        )));
    }
    said.push(detail(msg!(
        "watch.tree.diff_stat",
        "{files} file  +{insertions} -{deletions}",
        files = view.total_files,
        insertions = view.insertions,
        deletions = view.deletions
    )));
    said.push(detail(format!("-> {}", view.plan)));
    said
}

/// A step of the pull that started or ended: a heading row.
pub fn step(text: String) -> Said {
    (Mark::Step, text, None)
}

pub fn step_ok(text: String) -> Said {
    (Mark::Step, text, Some(Tone::Ok))
}

pub fn failure(text: String) -> Said {
    (Mark::Error, text, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::git_output::{Commit, DiffStat};
    use crate::watch::core::plan::{Blocker, Plan};

    fn incoming(commits: usize, paths: usize) -> Incoming {
        Incoming {
            sha: "b".repeat(40),
            from_sha: "a".repeat(40),
            behind: u32::try_from(commits).unwrap(),
            paths: (0..paths).map(|at| format!("dir/file{at}.ts")).collect(),
            commits: (0..commits)
                .map(|at| Commit {
                    sha: format!("{at:040}"),
                    subject: format!("subject {at}"),
                    author: "Someone".to_string(),
                    at_ms: 1_000,
                })
                .collect(),
            stat: DiffStat {
                files: u32::try_from(paths).unwrap(),
                insertions: 7,
                deletions: 3,
            },
        }
    }

    fn plan() -> Plan {
        Plan {
            blockers: Vec::new(),
            install: true,
            restart: vec!["web".to_string(), "api".to_string()],
        }
    }

    fn pending(commits: usize, paths: usize) -> Pending {
        Pending {
            incoming: incoming(commits, paths),
            plan: plan(),
        }
    }

    fn texts(said: &[Said]) -> Vec<&str> {
        said.iter().map(|(_, text, _)| text.as_str()).collect()
    }

    #[test]
    fn a_dry_run_names_the_plan_caps_the_paths_and_lists_the_steps() {
        let servers = vec![crate::watch::cli::tree::settings::server::server_for_start(
            "web",
            Some("build"),
        )];
        let said = dry_run(&pending(3, 20), "bun", &[], &servers, false);
        assert_eq!(said[0].0, Mark::Change);
        let head = &said[0].1;
        assert!(
            head.contains('3') && head.contains("bun install") && head.contains("web") && head.contains("api"),
            "{head}"
        );
        assert!(!head.contains("dry-run"), "an unmarked report for --once: {head}");
        // 15 paths, one line about the other 5, then the restart steps of the server that can say (api has no description, so only web).
        assert_eq!(said.len(), 1 + MAX_PATHS_SHOWN + 1 + 1);
        assert!(said[1 + MAX_PATHS_SHOWN].1.contains('5'));
        assert!(said.last().unwrap().1.starts_with("  web:"), "{:?}", said.last());
        // Failing example: a run asked to be a dry run carries the mark.
        let marked = dry_run(&pending(1, 1), "npm", &[], &[], true);
        assert!(
            marked[0].1.contains("dry-run") || marked[0].1.contains("dry"),
            "{}",
            marked[0].1
        );
        // The commands that would follow are named.
        let hook = AfterPullHook {
            label: "cron:restore".to_string(),
            command: "npm".to_string(),
            args: Vec::new(),
            run_on: None,
        };
        let named = dry_run(&pending(1, 1), "npm", &[&hook], &[], false);
        assert!(named[0].1.contains("cron:restore"));
    }

    #[test]
    fn the_refusals_name_what_to_look_at() {
        let blocked_plan = Plan {
            blockers: vec![Blocker {
                path: "data/db.sqlite3".to_string(),
                reason: "the database came from the remote".to_string(),
            }],
            install: false,
            restart: Vec::new(),
        };
        let said = refused_blocked(&incoming(2, 1), "origin/main", &blocked_plan);
        assert_eq!(said[0].0, Mark::Warn);
        assert!(
            texts(&said)
                .iter()
                .any(|text| text.contains("data/db.sqlite3 - the database came from the remote"))
        );
        let said = refused_dirty(&incoming(2, 1), "origin/main", &["src/a.ts".to_string()]);
        assert!(texts(&said).iter().any(|text| text.trim() == "src/a.ts"));
        let plain = Occupant {
            agent: "claude".to_string(),
            pid: 42,
            cwd: "/work/app".to_string(),
            role: None,
        };
        let said = refused_occupied(std::slice::from_ref(&plain), &[]);
        assert!(
            texts(&said)
                .iter()
                .any(|text| text.contains("claude (pid 42) /work/app"))
        );
        // With roles listed, a role that is not listed and an unreadable role are told apart, and the listed roles are named.
        let allowed = ["organizer".to_string()];
        let worker = Occupant {
            role: Some("worker".to_string()),
            ..plain.clone()
        };
        let listed = texts(&refused_occupied(&[worker, plain.clone()], &allowed)).join("\n");
        assert!(listed.contains("(pid 42) /work/app（役割 worker）"), "{listed}");
        assert!(listed.contains("(pid 42) /work/app（役割が読めない）"), "{listed}");
        assert!(listed.contains("organizer"), "{listed}");
        assert!(
            said.iter()
                .skip(1)
                .all(|(mark, text, _)| *mark == Mark::Info && text.starts_with("  "))
        );
    }

    #[test]
    fn a_pull_report_is_a_heading_the_commits_what_was_left_out_the_size_and_the_plan() {
        let view = incoming_view(&incoming(14, 3), "bun install / web", 5);
        assert_eq!(view.commits.len(), MAX_COMMITS_SHOWN);
        assert_eq!(
            (view.total_commits, view.total_files, view.insertions, view.deletions),
            (14, 3, 7, 3)
        );
        let said = pulled(&view);
        assert_eq!(said[0].0, Mark::Change);
        assert!(
            said[0].1.contains("14") && said[0].1.contains("aaaaaaa -> bbbbbbb"),
            "{}",
            said[0].1
        );
        // 10 commits, one line for the other 4, the size, and the plan.
        assert_eq!(said.len(), 1 + MAX_COMMITS_SHOWN + 1 + 1 + 1);
        assert!(said[1].1.contains("subject 0") && said[1].1.contains("Someone"));
        assert!(said[1 + MAX_COMMITS_SHOWN].1.contains('4'));
        assert!(said.last().unwrap().1.contains("bun install / web"));
        // Nothing left out, nothing announced.
        assert_eq!(pulled(&incoming_view(&incoming(2, 1), "x", 5)).len(), 1 + 2 + 1 + 1);
    }

    #[test]
    fn the_files_are_counted_from_the_paths_when_git_gave_no_stat() {
        let mut bare = incoming(1, 4);
        bare.stat = DiffStat::default();
        assert_eq!(incoming_view(&bare, "x", 1).total_files, 4);
    }
}
