//! `workers open`: opens the pane of a Worker clone that already exists, on its previous conversation or on a new one (→ docs/decisions/restart.md#全部のセッションが終わった後に担当の途中の-worker-を前の会話のまま開き直す).
//!
//! It is `workers add` for a clone that exists: the same limits, the same placement, the same launch line from the committed `[launch]` (the profile of the number applied), the same pane (`spawn::open_pane`) and
//! the same watch of the trust screen, so the pane counts in `workers list` and goes away with `workers remove`. It does not prepare a clone, and it stops when one of the panes of the session already holds the
//! number or a live session runs in the clone. One of `--resume` and `--new` is required, so the one who types it chooses which conversations continue. The task log is read, never written.

use std::path::PathBuf;

use crate::launch::{CODEX, role_rel};
use crate::launch_line::for_clone;
use crate::msg;
use crate::role::WORKER;

use super::files::read_files;
use super::limits::{Placement, check_add, place, read_limits};
use super::open_source::{known, task_of};
use super::open_view::show;
use super::pane_steps::{checked, finish, open_in, require_pin, require_role, worker_flags};
use super::previous::Candidate;
use super::{Ctx, refuse};
use crate::worker_panes::{find_workers, window_names};

/// Which conversation the pane opens on. `Resume(None)` is the newest of the conversation records in the clone's project directory, `Resume(Some(id))` the one named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Resume(Option<String>),
    New,
}

/// What `workers open` will do.
pub(super) struct Plan {
    pub(super) number: u32,
    pub(super) clone: PathBuf,
    pub(super) agent: String,
    pub(super) task: String,
    pub(super) placement: Placement,
    pub(super) source: String,
    pub(super) line: String,
    pub(super) copy: Vec<String>,
    pub(super) found: Vec<Candidate>,
    pub(super) chosen: Option<String>,
    pub(super) logged: Vec<String>,
    pub(super) candidates_read: bool,
}

/// The plan, or the reason to stop. The stages run in this order: the agent and the mode, the limits, the Workers now, the clone, the flags, the live sessions, the conversation.
fn plan(ctx: &Ctx, number: u32, agent: &str, mode: &Mode) -> Result<Plan, String> {
    if agent == CODEX && matches!(mode, Mode::Resume(_)) {
        return Err(msg!(
            "workers.open_codex_resume",
            "Codex の Worker の会話は open で続けられない（Codex の thread は読まない）。--new で開く"
        ));
    }
    let limits = read_limits()?;
    let copy = read_files()?;
    let workers = find_workers(&ctx.tmux, &ctx.session, &ctx.parent, &ctx.name)?;
    if let Some(held) = workers.iter().find(|worker| worker.number == number) {
        return Err(msg!(
            "workers.open_held",
            "番号 {number} の Worker は、ペイン {pane} にある。open はペインの無い clone だけを開く。動いている会話の再起動は harness restart --worker {number} --resume",
            number = number,
            pane = held.pane
        ));
    }
    check_add(workers.len(), limits)?;
    let clone = crate::worker_clone::clone_path(&ctx.parent, &ctx.name, number);
    if !clone.is_dir() {
        return Err(msg!(
            "workers.open_no_clone",
            "clone {clone} が無い。workers open はすでにある clone だけを開く。新しい clone は workers add で作る",
            clone = clone.display()
        ));
    }
    let role_file = role_rel(WORKER, &ctx.root);
    require_role(&clone, &role_file)?;
    require_pin(&clone)?;
    let flags = worker_flags(ctx, agent, number)?;
    let (task, logged) = task_of(&clone);
    let clone_text = clone.display().to_string();
    let sessions = known();
    sessions.stop_if_live(&clone_text)?;
    let (found, chosen, candidates_read) = match mode {
        Mode::New => (Vec::new(), None, false),
        Mode::Resume(given) => {
            let (found, chosen) = sessions.resume_choice(&clone_text, given.as_deref())?;
            (found, Some(chosen), true)
        }
    };
    // The conversation to continue (`chosen`, never empty: an id passed `is_conversation_id`) or a new one (empty); only a new one gets the first input.
    let line = for_clone(
        WORKER,
        &flags.list,
        chosen.as_deref().unwrap_or(""),
        &role_file,
        agent,
        &clone,
    );
    let placement = place(&workers, &window_names(&ctx.tmux, &ctx.session)?);
    Ok(Plan {
        number,
        clone,
        agent: agent.to_string(),
        task,
        placement,
        source: flags.source,
        line,
        copy,
        found,
        chosen,
        logged,
        candidates_read,
    })
}

/// `workers open`. `checking` is `--check`.
pub fn open(ctx: &Ctx, number: u32, agent: &str, mode: &Mode, checking: bool) -> i32 {
    let plan = match plan(ctx, number, agent, mode) {
        Ok(plan) => plan,
        Err(problem) => return refuse(&problem),
    };
    show(&plan);
    if checking {
        return checked(ctx, &plan.clone, &plan.copy, plan.number);
    }
    let opened = open_in(ctx, &plan.clone, plan.number, &plan.copy, &plan.placement, &plan.line);
    finish(ctx, &plan.agent, opened, |pane| {
        msg!(
            "workers.opened",
            "Worker {number} を開いた（ペイン {pane}）。起動した Worker は、harness sessions --json に役割 worker で表示される。",
            number = plan.number,
            pane = pane
        )
    })
}
