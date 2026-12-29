//! The panes of the session that `harness stop` closes, and the reasons the state of their agents and clones holds the stop back (→ docs/decisions/restart.md#harness-stop-はエージェントを穏やかに終わらせてから-tmux-のセッションを閉じる).
//!
//! The judgement is the one `harness workers remove` takes (`unsaved_work::state_hold`, `clone_hold`): an agent that is `busy` or `waiting` (a Claude agent whose state cannot be read too), and a clone with changes that are not committed
//! or commits that are on no remote. It is taken for every pane of the session: the Worker panes (with their clones, found as `workers` finds them), the Organizer's clone, and any other pane with an agent. The pane that ran the command is
//! busy because it is running it, so its state is not looked at; its clone is.

use std::path::{Path, PathBuf};

use crate::agent_process::{pane_agents, process_table};
use crate::message::io::peers::Sessions;
use crate::msg;
use crate::process::tmux::Tmux;
use crate::session_status::Status;
use crate::unsaved_work::{Held, Unsaved, clone_hold, clone_state, state_hold};
use crate::worker_panes::{WorkerPane, list_panes, workers_in};

/// The state of a clone as `clone_state` reads it, or why git cannot be read.
type CloneState = Result<(String, usize), String>;

/// One pane of the session: the pane, its window, the agent below its shell (pid and name, if one runs), the pid of the shell, and the clone its agent works in (a Worker's clone, or the Organizer's).
#[derive(Debug, Clone)]
pub struct Member {
    pub pane: String,
    pub window: String,
    pub shell: i64,
    pub agent: Option<(i64, &'static str)>,
    pub clone: Option<PathBuf>,
    pub own: bool,
}

/// The panes of the session `session` (a name or id), in the order tmux lists them. `root` is the Organizer's clone, `parent` and `name` are where it is and its directory name (for the Worker clones), and `own` is the pane that ran the command, if
/// it is in the session.
pub fn read(
    tmux: &Tmux,
    session: &str,
    root: &Path,
    parent: &Path,
    name: &str,
    own: Option<&str>,
) -> Result<Vec<Member>, String> {
    let rows = list_panes(tmux, session)?;
    let table = process_table();
    let workers: Vec<WorkerPane> = workers_in(&rows, parent, name, &table);
    let mut out = Vec::new();
    for row in &rows {
        let Some(shell) = row.shell else {
            continue;
        };
        let (pane, window) = (row.pane.as_str(), row.window_name.as_str());
        let agent = pane_agents(shell, &table).into_iter().next();
        let worker = workers.iter().find(|worker| worker.pane == pane);
        let clone = match (worker, agent) {
            (Some(worker), _) => Some(worker.clone.clone()),
            (None, Some((pid, _))) => organizer_clone(pid, root),
            (None, None) => None,
        };
        out.push(Member {
            pane: pane.to_string(),
            window: window.to_string(),
            shell,
            agent,
            clone,
            own: own == Some(pane),
        });
    }
    Ok(out)
}

/// `root` if the agent `pid` works in the Organizer's clone (its working directory is `root` or below), otherwise None.
fn organizer_clone(pid: i64, root: &Path) -> Option<PathBuf> {
    let cwd = u32::try_from(pid)
        .ok()
        .and_then(crate::watch::io::processes::proc_cwd)?;
    let cwd = std::fs::canonicalize(&cwd).unwrap_or(cwd);
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    crate::worker_clone::inside(&cwd, &root).then_some(root)
}

/// A reason the stop is held back, with the pane it concerns (None for the Organizer's clone when no pane works in it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    pub pane: String,
    pub text: String,
}

/// The reasons the stop is held back. `status_of` gives the state `harness sessions` reads for the agent with a pid (by pid, not by pane: the pane of a session is looked up on the default tmux server, and this one may be selected by `-L` / `-S`), `clone_of` the state of a clone (`clone_state`), and `root` is the Organizer's clone, which is looked at even when no pane
/// works in it. A clone is looked at once, for the first pane that works in it. The pane that ran the command is not looked at for its state.
pub fn reasons(
    members: &[Member],
    root: &Path,
    status_of: &dyn Fn(i64) -> Option<Status>,
    clone_of: &dyn Fn(&Path) -> CloneState,
) -> Vec<Reason> {
    let mut out = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    for member in members {
        if let Some((pid, agent)) = member.agent
            && !member.own
            && let Some(held) = state_hold(Some(agent), status_of(pid).as_ref())
        {
            out.push(Reason {
                pane: member.pane.clone(),
                text: held_text(&member.pane, agent, &held),
            });
        }
        if let Some(clone) = &member.clone
            && !seen.contains(clone)
        {
            seen.push(clone.clone());
            out.extend(clone_reason(&member.pane, clone, clone_of));
        }
    }
    let own_pane = members
        .iter()
        .find(|member| member.own)
        .map(|member| member.pane.as_str());
    if !seen.iter().any(|clone| clone == root) {
        out.extend(clone_reason(own_pane.unwrap_or("-"), root, clone_of));
    }
    out
}

/// The reason the clone `clone` holds the stop back, if it does (the git state cannot be read counts too).
fn clone_reason(pane: &str, clone: &Path, clone_of: &dyn Fn(&Path) -> CloneState) -> Option<Reason> {
    let text = match clone_of(clone) {
        Err(problem) => problem,
        Ok((changes, unpushed)) => match clone_hold(&changes, unpushed)? {
            Unsaved::Changes => msg!(
                "stop.clone_dirty",
                "clone {clone} に commit していない変更がある（ペイン {pane}）。commit して push してから実行し直す",
                clone = clone.display(),
                pane = pane
            ),
            Unsaved::Unpushed(count) => msg!(
                "stop.clone_unpushed",
                "clone {clone} に、どの remote にも無い commit が {count} 件ある（ペイン {pane}）。push してから実行し直す",
                clone = clone.display(),
                count = count,
                pane = pane
            ),
        },
    };
    Some(Reason {
        pane: pane.to_string(),
        text,
    })
}

/// The sentence for an agent whose state holds the stop back.
fn held_text(pane: &str, agent: &str, held: &Held) -> String {
    match held {
        Held::Active(status) => msg!(
            "stop.agent_busy",
            "ペイン {pane} の {agent} の状態が {status} で、作業中か入力待ち。idle になってから実行し直す",
            pane = pane,
            agent = agent,
            status = status
        ),
        Held::Unreadable(status) => msg!(
            "stop.agent_unknown",
            "ペイン {pane} の {agent} の状態を読めない（{status}）ので、idle と確認できない。画面を確認し、終了させてよければ --force を付ける",
            pane = pane,
            agent = agent,
            status = status.as_ref().map_or("-", |status| status.as_str())
        ),
    }
}

/// `reasons` with the state read from this machine: the sessions that `harness sessions` reads and the git of each clone.
pub fn reasons_now(members: &[Member], root: &Path) -> Vec<Reason> {
    let status_of = Sessions::new().status_reader();
    reasons(members, root, &status_of, &clone_state)
}

#[cfg(test)]
mod tests;
