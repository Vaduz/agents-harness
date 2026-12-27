//! The observing half of one pass: look at the remote, decide whether it may be pulled, and say what the decision is.
//!
//! The order has reasons behind it:
//!
//! 1. The fetch cannot raise an authentication prompt (`git::fetch_incoming`).
//! 2. A git operation someone has in progress in the clone stops the pull before anything else is judged (`git_merge::operation_in_progress`).
//! 3. Anything the policy blocks stops the pull entirely.
//! 4. A pull that would overwrite uncommitted changes is refused up front, so the reason can be stated.
//!
//! A second question is asked first, independent of the fetch: **does a running server have a build older than HEAD?** (`drift`). It is the only way to see a change that
//! reached HEAD by a route other than the watch's own pull. The pull above is judged from what it brings; this is judged from what the clone already holds.
//!
//! What this decides is only **whether and what**; the merge, the install and the restarts belong to `apply`. What it finds that may be acted on is left in the shared state as
//! `Pending`. A run that is `--once` or `--dry-run` reports what would come in, and leaves nothing pending.

use crate::git_status;
use crate::msg;
use crate::watch::cli::tree::report::{self, Said};
use crate::watch::cli::tree::{Pending, TreeRuntime};
use crate::watch::cli::tree::{drift, drift_report, merge_report};
use crate::watch::core::git_output::{Incoming, parse_porcelain};
use crate::watch::core::plan::{Plan, conflicting_dirty_paths, describe_plan, hooks_to_run, plan_from_incoming};
use crate::watch::io::git;
use crate::watch::io::git_merge;
use crate::watch::io::package_manager::package_manager_at;

/// Why a pull is refused, as the events to say, with the key that keeps the same refusal from being said again: once per incoming commit, except a git operation in
/// progress, which is said once while it lasts however many commits arrive.
fn refusal(rt: &TreeRuntime, incoming: &Incoming, plan: &Plan) -> Option<(String, Vec<Said>)> {
    if let Some(operation) = git_merge::operation_in_progress(&rt.root) {
        let said = merge_report::refused_operation(incoming, &rt.settings.remote, operation);
        return Some((format!("operation:{operation:?}"), said));
    }
    let key = format!("refuse:{}", incoming.sha);
    if !plan.blockers.is_empty() {
        return Some((key, report::refused_blocked(incoming, &rt.settings.remote, plan)));
    }
    // Every untracked file is listed, so that one in a new directory matches the incoming path; `-z` so that no name is quoted.
    let status = [&git_status::STATUS_ALL[..], &["-z"]].concat();
    let dirty = git::run_git(&rt.root, &status).map_or_default(|out| parse_porcelain(&out));
    let conflicts = conflicting_dirty_paths(&dirty, &incoming.paths);
    if conflicts.is_empty() {
        None
    } else {
        Some((key, report::refused_dirty(incoming, &rt.settings.remote, &conflicts)))
    }
}

/// Whether a server runs a build older than HEAD, found before the fetch so that a fetch that fails (no network) does not hide it. The finding is left in the shared state for the
/// apply side; a run that only says it (`--once`, `--dry-run`) says what would be rebuilt, once, and leaves nothing. `--no-restart` leaves nothing either: it is the promise that
/// nothing is rebuilt.
fn observe_drift(rt: &TreeRuntime, report_only: bool) -> Vec<Said> {
    let only_says = report_only || rt.flags.dry_run;
    let found = drift::evaluate(rt, !only_says);
    let mut state = rt.lock();
    let Some(found) = found else {
        state.drift = None;
        state.drift_said.clear();
        return Vec::new();
    };
    if only_says {
        state.drift = None;
        let key = format!("{}:{:?}", found.head, drift::ids(&found));
        return if state.drift_said.fresh(&key) {
            drift_report::drifted(&found, rt.flags.dry_run)
        } else {
            Vec::new()
        };
    }
    state.drift = rt.flags.restart.then_some(found.head);
    Vec::new()
}

/// One observing pass: fetches, updates the shared state (HEAD, how far behind, the incoming view, what is pending), and returns the events to say. `report_only` is
/// true for `--once` (and for a pass that is not allowed to act): the dry-run report is the whole outcome.
pub fn tick(rt: &TreeRuntime, now_ms: i64, report_only: bool) -> Vec<Said> {
    let mut said = Vec::new();
    said.extend(observe_drift(rt, report_only));
    let fetched = {
        let _gate = rt.git_gate.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        git::fetch_incoming(&rt.root, &rt.settings.remote)
    };
    let incoming = match fetched {
        Ok(incoming) => incoming,
        Err(detail) => {
            if rt.lock().said.fresh(&format!("fetch:{detail}")) {
                said.push(report::fetch_failed(&detail));
            }
            return said;
        }
    };
    let mut state = rt.lock();
    state.head = Some(incoming.from_sha.clone());
    state.behind = incoming.behind;
    if incoming.behind == 0 {
        if rt.flags.verbose {
            said.push(report::in_sync(&rt.settings.remote, &incoming.sha));
        }
        state.said.clear();
        state.incoming = None;
        state.pending = None;
        return said;
    }
    let choice = package_manager_at(&rt.root);
    let policy = rt.settings.policy(choice.lockfile);
    let plan = plan_from_incoming(&incoming.paths, &policy, &rt.settings.server_policies());
    // The state is released while git is asked about the working tree.
    drop(state);
    let why = refusal(rt, &incoming, &plan);
    let mut state = rt.lock();
    let plan_text = if why.is_some() {
        msg!("watch.tree.plan_refused", "pull を見送る")
    } else {
        describe_plan(&plan, choice.manager)
    };
    state.incoming = Some(report::incoming_view(&incoming, &plan_text, now_ms));
    if let Some((key, lines)) = why {
        state.pending = None;
        if state.said.fresh(&key) {
            said.extend(lines);
        }
        return said;
    }
    let pending = Pending { incoming, plan };
    if report_only || rt.flags.dry_run {
        state.pending = None;
        if state.said.fresh(&format!("dry:{}", pending.incoming.sha)) {
            let hooks = hooks_to_run(&rt.settings.after_pull, &pending.incoming.paths);
            said.extend(report::dry_run(
                &pending,
                choice.manager,
                &hooks,
                &rt.settings.servers,
                rt.flags.dry_run,
            ));
        }
        return said;
    }
    // Something may be pulled: leave it for the apply side. A new thing to say again if it is refused later.
    state.said.clear();
    state.pending = Some(pending);
    said
}
