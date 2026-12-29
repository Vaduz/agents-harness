//! Finds the pane an Organizer restarts and checks it, each in the order the stops are listed in the parent module: the pane exists in the same tmux session as the side that ran the command,
//! exactly one agent runs below its shell, its role is worker and its `TMUX_PANE` is the pane, and its location is a clone of the same repository that has a role prompt.
//! `--pane` and `--worker` are turned into a pane id here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::launch::role_rel;
use crate::msg;
use crate::process;
use crate::watch::io::processes::{proc_cwd, proc_environ};
use crate::worker_panes::WorkerPane;

use super::Caller;
use crate::agent_process::{AGENTS, pane_agents, process_table};
use crate::pane_caller::shown;
use crate::process::tmux::{here, is_number, tmux_session};
use crate::restart::args::Pointer;
use crate::restart::either;
use crate::restart::role::{TARGET_ROLE, decide_role};
use crate::worker_panes::{find_workers, tmux};

/// The tmux ref of `pane`. The error is the reason when tmux has no such pane.
fn existing_pane_ref(pane: &str) -> Result<String, String> {
    here()
        .pane_ref(pane)?
        .ok_or_else(|| msg!("restart.target_missing", "対象のペイン {target} が無い", target = pane))
}

/// The pane id that `--pane` or `--worker` points to (`session` is the tmux session id of the side that ran the command). `--worker` takes the pane from `worker_panes::find_workers`, the rule `harness workers` and `harness stop` use. The error is the reason it cannot be decided. `--pane` checks only that tmux has that pane
/// (the false case of `--closed` does not pass the check of the restart target, so it is stopped here).
pub(in crate::restart) fn resolve_target(pointer: &Pointer, session: &str, root: &Path) -> Result<String, String> {
    let number = match pointer {
        Pointer::Pane(pane) => {
            existing_pane_ref(pane)?;
            return Ok(pane.clone());
        }
        Pointer::Worker(number) => *number,
    };
    let clone = crate::worker_clone::clone_resolved(root, number);
    let workers = find_workers(
        &tmux(Vec::new()),
        session,
        crate::worker_clone::clones_parent(root),
        &crate::worker_clone::repo_name(root),
    )?;
    let place_of = |pid: i64| {
        let cwd = proc_cwd(u32::try_from(pid).ok()?)?;
        Some(crate::config::repo_root::resolve(&cwd).unwrap_or(cwd))
    };
    pick_worker_pane(number, &clone, &workers, &place_of)
}

/// The pane of Worker `number` among the Worker panes `workers` that `find_workers` found, or the reason there is not one to restart. The pane is the one `find_workers` names; the checks here are the ones `--worker` adds
/// at this call: exactly one pane, and, if an agent runs in it, that the agent works in `clone` (`place_of` gives where the agent with a pid works). A pane marked as Worker `number` whose agent works elsewhere is a pane
/// `harness workers` counts and `--worker` does not restart; `--pane` points at such a pane on purpose. A pane with no agent passes: `find_target` says that no agent runs in it.
fn pick_worker_pane(
    number: u32,
    clone: &Path,
    workers: &[WorkerPane],
    place_of: &dyn Fn(i64) -> Option<PathBuf>,
) -> Result<String, String> {
    let found: Vec<&WorkerPane> = workers.iter().filter(|worker| worker.number == number).collect();
    let [one] = found[..] else {
        if found.is_empty() {
            return Err(msg!(
                "restart.worker_panes",
                "Worker {value}（{clone}）でエージェントが動くペインが {found} 個で、1 個ではない。harness workers list で確認する",
                value = number,
                clone = clone.display(),
                found = 0
            ));
        }
        return Err(msg!(
            "restart.worker_panes_several",
            "Worker {value}（{clone}）のペインが {found} 個ある: {panes}。--pane でペインを指定する",
            value = number,
            clone = clone.display(),
            found = found.len(),
            panes = found
                .iter()
                .map(|worker| worker.pane.as_str())
                .collect::<Vec<_>>()
                .join(&msg!("restart.list_separator", "、"))
        ));
    };
    if let Some((pid, agent)) = one.agent {
        let place = place_of(pid);
        if !place
            .as_deref()
            .is_some_and(|place| crate::worker_clone::inside(place, clone))
        {
            return Err(msg!(
                "restart.worker_elsewhere",
                "Worker {value} のペイン {pane} の {agent}（pid {pid}）が、clone {clone} の外（{place}）で作業している。そのペインを再起動するなら --pane で指定する",
                value = number,
                pane = one.pane,
                agent = agent,
                pid = pid,
                clone = clone.display(),
                place = place.map_or_else(|| "-".to_string(), |place| place.display().to_string())
            ));
        }
    }
    Ok(one.pane.clone())
}

/// The git root of a process's cwd. None if unreadable or not a git clone.
fn proc_root(pid: i64) -> Option<PathBuf> {
    let cwd = proc_cwd(pid as u32)?;
    process::git::toplevel(&cwd)
}

/// The pane to restart, as found by `target_agent` and the stages after it: the pane id and its tmux ref, the one agent in it, and the clone it runs in.
pub(super) struct TargetPane {
    pub(super) pane: String,
    pub(super) pane_ref: String,
    pub(super) agent: &'static str,
    pub(super) pid: i64,
    pub(super) root: PathBuf,
    pub(super) role_file: String,
}

/// The tmux ref of `target`. Err if the pane does not exist or is in a different tmux session from the side that ran the command.
fn target_pane_ref(target: &str, caller: &Caller) -> Result<String, String> {
    let target_ref = existing_pane_ref(target)?;
    if tmux_session(&target_ref) != tmux_session(caller.pane_ref) {
        return Err(msg!(
            "restart.target_other_session",
            "対象のペイン {target} が、実行したペイン（{caller}）とは別の tmux セッションにある",
            target = target,
            caller = caller.pane_ref
        ));
    }
    Ok(target_ref)
}

/// The one agent (pid, name) among the descendants of the pane's shell. Err if there is not exactly one.
fn target_agent(target: &str) -> Result<(i64, &'static str), String> {
    let shell = here().query(target, "#{pane_pid}")?;
    let table = process_table();
    let agents = match shell.as_deref() {
        Some(shell) if is_number(shell) => pane_agents(shell.parse().unwrap_or(0), &table),
        _ => Vec::new(),
    };
    if agents.len() != 1 {
        return Err(msg!(
            "restart.target_agents",
            "対象のペイン {target} で動く {agents} が {found} 個で、1 個ではない",
            target = target,
            agents = either(AGENTS),
            found = agents.len()
        ));
    }
    Ok(agents[0])
}

/// Whether the target's role is the one that can be restarted (worker). `given` is the `--role` that applies to the target (`--worker N` fixes it), and otherwise the role is
/// the `AGENT_ROLE` of the agent's environment `env`. Err with the reason if it cannot be decided or is not worker.
fn check_target_role(target: &str, given: Option<&str>, env: &BTreeMap<String, String>) -> Result<(), String> {
    let role = decide_role(
        given,
        env.get(crate::role::ENV).map_or("", String::as_str),
        &msg!(
            "restart.role_hint_other",
            "手動で起動したペインなら、--role worker で役割を指定する"
        ),
    )
    .map_err(|problem| {
        msg!(
            "restart.target_role_unknown",
            "対象のペイン {target} の役割が決まらない: {problem}",
            target = target,
            problem = problem
        )
    })?;
    if role != TARGET_ROLE {
        return Err(msg!(
            "restart.target_not_worker",
            "対象のペイン {target} の役割が {target_role} ではない（{role}）。再起動できるのは Worker のペインだけ",
            target = target,
            target_role = TARGET_ROLE,
            role = role
        ));
    }
    Ok(())
}

/// Whether the `TMUX_PANE` of the agent's environment `env` is the target pane. Err if it differs or is absent.
fn check_target_tmux_pane(target: &str, agent: &str, pid: i64, env: &BTreeMap<String, String>) -> Result<(), String> {
    let found = env.get("TMUX_PANE").map_or("", String::as_str);
    if found == target {
        return Ok(());
    }
    Err(msg!(
        "restart.target_tmux_pane",
        "対象の {agent}（pid {pid}）の TMUX_PANE（{found}）が {target} と違う",
        agent = agent,
        pid = pid,
        found = shown(found),
        target = target
    ))
}

/// The location of the target agent (the git root of its cwd) and the role prompt there. Err if the location is not a git clone, is not a clone of the same
/// repository as `root` (told apart by the first commit of git), or has no role prompt.
fn target_location(agent: &str, pid: i64, root: &Path) -> Result<(PathBuf, String), String> {
    let Some(target_root) = proc_root(pid) else {
        return Err(msg!(
            "restart.target_not_git",
            "対象の {agent}（pid {pid}）のディレクトリが git の clone ではない",
            agent = agent,
            pid = pid
        ));
    };
    if !process::git::is_same_repository(
        &process::git::first_commits(&target_root),
        &process::git::first_commits(root),
    ) {
        return Err(msg!(
            "restart.target_not_clone",
            "対象のディレクトリ {target_root} は、このリポジトリ（{root}）の clone ではない（最初の commit が違う）",
            target_root = target_root.display(),
            root = root.display()
        ));
    }
    let role_file = role_rel(TARGET_ROLE, &target_root);
    if !target_root.join(&role_file).is_file() {
        return Err(msg!(
            "restart.target_no_role_file",
            "対象のディレクトリに役割プロンプトが無い: {path}",
            path = target_root.join(&role_file).display()
        ));
    }
    Ok((target_root, role_file))
}

/// Finds the target: the pane, the one agent in it, and its location, each checked in the order the stops are listed at the top of the parent module.
/// `given` is the `--role` that applies to the target.
pub(super) fn find_target(
    target: &str,
    given: Option<&str>,
    caller: &Caller,
    root: &Path,
) -> Result<TargetPane, String> {
    let target_ref = target_pane_ref(target, caller)?;
    let (pid, agent) = target_agent(target)?;
    let env = proc_environ(pid as u32);
    check_target_role(target, given, &env)?;
    check_target_tmux_pane(target, agent, pid, &env)?;
    let (target_root, role_file) = target_location(agent, pid, root)?;
    Ok(TargetPane {
        pane: target.to_string(),
        pane_ref: target_ref,
        agent,
        pid,
        root: target_root,
        role_file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn worker_pane(number: u32, pane: &str, agent: Option<(i64, &'static str)>) -> WorkerPane {
        WorkerPane {
            number,
            pane: pane.to_string(),
            window_id: "@1".to_string(),
            window_name: "workers".to_string(),
            agent,
            clone: PathBuf::from(format!("/home/me/Code/repo{number}")),
        }
    }

    #[test]
    fn worker_n_is_the_one_pane_that_workers_counts_for_n_and_whose_agent_works_in_the_clone() {
        let clone = Path::new("/home/me/Code/repo2");
        // Where the agent with each pid works.
        let place_of = |pid: i64| match pid {
            10 => Some(PathBuf::from("/home/me/Code/repo2/src")),
            11 => Some(PathBuf::from("/home/me/Code/repo")),
            12 => Some(PathBuf::from("/tmp")),
            _ => None,
        };
        let pick = |panes: &[WorkerPane]| pick_worker_pane(2, clone, panes, &place_of);
        // Passing examples: one pane whose agent works in the clone, and a marked pane whose agent ended (`find_target` refuses it, saying no agent runs).
        assert_eq!(
            pick(&[worker_pane(2, "%5", Some((10, "claude")))]),
            Ok("%5".to_string())
        );
        assert_eq!(pick(&[worker_pane(2, "%5", None)]), Ok("%5".to_string()));
        // The panes of other numbers are not looked at.
        assert_eq!(
            pick(&[worker_pane(3, "%6", None), worker_pane(2, "%5", Some((10, "claude")))]),
            Ok("%5".to_string())
        );
        // Failing examples: no pane; two panes (named in the reason); a marked pane whose agent works in the Organizer's clone, in `/tmp`, or where it cannot be read.
        assert!(pick(&[worker_pane(3, "%6", None)]).unwrap_err().contains(" 0 個"));
        let several = pick(&[worker_pane(2, "%5", None), worker_pane(2, "%7", Some((10, "claude")))]).unwrap_err();
        assert!(several.contains("%5") && several.contains("%7"), "{several}");
        for pid in [11, 12, 13] {
            let elsewhere = pick(&[worker_pane(2, "%5", Some((pid, "claude")))]).unwrap_err();
            assert!(
                elsewhere.contains("%5") && elsewhere.contains("--pane"),
                "{pid}: {elsewhere}"
            );
        }
        let place = pick(&[worker_pane(2, "%5", Some((12, "claude")))]).unwrap_err();
        assert!(place.contains("/tmp"), "{place}");
    }

    #[test]
    fn target_role_passes_for_worker() {
        assert!(check_target_role("%3", Some("worker"), &env_of(&[])).is_ok());
        assert!(check_target_role("%3", None, &env_of(&[("AGENT_ROLE", "worker")])).is_ok());
        assert!(check_target_role("%3", Some("worker"), &env_of(&[])).is_ok());
    }

    #[test]
    fn target_role_stops_for_other_or_unknown_roles() {
        let organizer = check_target_role("%3", None, &env_of(&[("AGENT_ROLE", "organizer")]));
        assert!(organizer.unwrap_err().contains("%3"));
        assert!(check_target_role("%3", None, &env_of(&[])).is_err());
        assert!(check_target_role("%3", Some("worker"), &env_of(&[("AGENT_ROLE", "organizer")])).is_err());
    }

    #[test]
    fn tmux_pane_passes_only_when_it_is_the_target() {
        assert!(check_target_tmux_pane("%3", "claude", 10, &env_of(&[("TMUX_PANE", "%3")])).is_ok());
        let other = check_target_tmux_pane("%3", "claude", 10, &env_of(&[("TMUX_PANE", "%4")]));
        assert!(other.unwrap_err().contains("%4"));
        assert!(check_target_tmux_pane("%3", "claude", 10, &env_of(&[])).is_err());
    }
}
