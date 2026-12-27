//! The acting half of a pass: refuse when an agent works in the clone, and otherwise merge, install, restart, and run the afterPull commands; or, when the observer found a server running
//! an older build than HEAD, rebuild it.
//!
//! **A rebuild of an out-of-date server goes through the gates of a pull that concern the working tree** (the setting is on, the checkout is on the watched branch at that moment, no agent works in the clone; not the check for a git operation in progress, because it writes nothing of git's), because it builds from the working tree
//! an agent may be editing. It does not install and does not run the afterPull commands: those answer to what a merge brought in, and nothing has arrived. A pull that is waiting goes first; the observer asks again afterwards, and a
//! server the pull restarted is then up to date.
//!
//! It is called by the screen loop once per tick, the same way as `AutoUpdate` (`pass(panel, now_ms, busy) -> bool`, and `is_running`), and **does not wait**: a merge and
//! a build take tens of seconds, so the work is a thread of its own that reports through the channel and sets a flag when it ends. One thread at a time, and none while a
//! typed verb runs (`busy`).
//!
//! **The two halves of the work fail differently, on purpose.** `apply_plan` stops when the install fails, because restarting servers onto a clone whose dependencies did not land is
//! worse than leaving the old ones up. `run_after_pull` stops for nothing: the merge has already happened and cannot be taken back, so a command that fails leaves a red row
//! and the next one still runs.
//!
//! `harness watch --once` never builds one of these: the observer only observes.

use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};

use crate::clock::now_ms;
use crate::msg;
use crate::watch::cli::tree::report::{self, Said, failure, step, step_ok};
use crate::watch::cli::tree::settings::server::{ServerKind, ServerSpec};
use crate::watch::cli::tree::{Pending, TreeRuntime, drift, drift_report, gate, lifecycle, merge_report};
use crate::watch::core::package_manager::install_command;
use crate::watch::core::plan::{describe_plan, hooks_to_run};
use crate::watch::core::script_server::{split_output_lines, tail_output_lines};
use crate::watch::core::section::Update;
use crate::watch::core::tree_state::{Occupancy, SaidOnce, occupancy};
use crate::watch::core::types::{
    clone::LastPull,
    event::{Mark, Tone},
    panel::WatchPanel,
    session::AgentSessionRow,
};
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::git;
use crate::watch::io::package_manager::package_manager_at;
use crate::watch::io::stream_command::{Emit, emit_to};

/// How many rows of a failed merge's output are shown. **The end**, because that is where the cause is.
const MAX_TAIL_LINES: usize = 40;

/// The work a pass can start.
enum Work {
    /// Start the servers the watch owns (once, at startup).
    Autostart,
    /// Merge what the observer found and follow it up.
    Pull(Pending),
    /// Rebuild the servers whose build is older than HEAD.
    Rebuild,
}

/// The acting state of one `harness watch`.
pub struct TreeApply {
    rt: Option<Arc<TreeRuntime>>,
    updates: Sender<Update>,
    /// The worker's thread.
    job: BackgroundJob,
    /// Whether the startup work has been decided (done, or nothing to do).
    started: bool,
    said: SaidOnce,
}

fn say(emit: &Emit, (mark, text, tone): Said) {
    emit(mark, text, tone);
}

impl TreeApply {
    pub fn new(rt: Option<Arc<TreeRuntime>>, updates: Sender<Update>) -> TreeApply {
        TreeApply {
            rt: rt.filter(|rt| rt.active()),
            updates,
            job: BackgroundJob::new(Some("watch-tree")),
            started: false,
            said: SaidOnce::new(),
        }
    }

    /// Whether the worker this struct started is still running.
    pub fn is_running(&self) -> bool {
        self.job.is_running()
    }

    fn say(&self, said: Vec<Said>) {
        let emit = emit_to(&self.updates, now_ms);
        for line in said {
            say(&emit, line);
        }
    }

    /// One pass: starts the work that is due and returns whether it started any. Nothing when there is no clone group, when `busy`, or when its own worker is running. A pull also waits when the
    /// checkout is off the watched branch, when an agent works in the clone (said once), or when the list of sessions is not read yet.
    pub fn pass(&mut self, panel: &mut WatchPanel, _now_ms: i64, busy: bool) -> bool {
        let Some(rt) = self.rt.clone() else {
            return false;
        };
        if busy || self.is_running() {
            return false;
        }
        // Looking after the dev servers is not tied to pulling: a server in the settings (or `--start`) is probed, started at startup, and given its verbs whatever `pull` says, and
        // whoever works in the clone. The dashboard restarting a dev server is the shape meant for a clone an agent edits; only the merge writes the working tree.
        let mut work = None;
        if !self.started {
            self.started = true;
            if rt.servers.iter().any(|managed| autostarts(&managed.spec)) {
                work = Some(Work::Autostart);
            }
        }
        if work.is_none() {
            if !rt.settings.pull || rt.lock().off_branch.is_some() {
                return false;
            }
            // A pull is refused while an agent works in the clone: the merge would change the files the agent is editing.
            let sessions = panel.sessions.as_deref().map(real_cwds);
            match occupancy(
                sessions.as_deref(),
                &rt.root.to_string_lossy(),
                &rt.settings.allow_roles,
            ) {
                Occupancy::Unread => {
                    if self.said.fresh("sessions") {
                        self.say(vec![report::waiting_for_sessions()]);
                    }
                    return false;
                }
                Occupancy::Occupied(occupants) => {
                    let key = format!("occupied:{occupants:?}");
                    if self.said.fresh(&key) {
                        self.say(report::refused_occupied(&occupants, &rt.settings.allow_roles));
                    }
                    return false;
                }
                Occupancy::Clear => self.said.clear(),
            }
            // A pull that is waiting goes first, and the finding about out-of-date servers is kept for the pass after it.
            let mut state = rt.lock();
            work = match state.pending.take() {
                Some(pending) => {
                    panel.incoming = None;
                    Some(Work::Pull(pending))
                }
                None => state.drift.take().map(|_| Work::Rebuild),
            };
            drop(state);
        }
        let Some(work) = work else {
            return false;
        };
        let emit = emit_to(&self.updates, now_ms);
        let started = self.job.start(move || match work {
            Work::Autostart => autostart(&rt, &emit),
            Work::Pull(pending) => pull(&rt, &pending, &emit),
            Work::Rebuild => rebuild(&rt, &emit),
        });
        started.is_ok()
    }
}

/// The sessions with each working directory resolved to its real path. A record holds the directory as the CLI wrote it, and a path through a link would otherwise not
/// be seen as inside the clone (whose root is resolved the same way); a directory that cannot be resolved is kept as written.
fn real_cwds(rows: &[AgentSessionRow]) -> Vec<AgentSessionRow> {
    rows.iter()
        .map(|row| AgentSessionRow {
            cwd: std::fs::canonicalize(&row.cwd).map_or_else(|_| row.cwd.clone(), |real| real.display().to_string()),
            ..row.clone()
        })
        .collect()
}

impl Drop for TreeApply {
    /// The watch is ending: what it spawned must not outlive it (a detached server is left running; that is what it is for).
    fn drop(&mut self) {
        if let Some(rt) = &self.rt {
            for managed in &rt.servers {
                managed.server.leave();
            }
        }
    }
}

/// Whether the watch starts this server by itself at startup: an npm script it spawns does (it is the only thing that could); a server run by commands does not, because whether
/// it is already running (under systemd, since last week) is the repository's business and not something to decide on its behalf.
fn autostarts(spec: &ServerSpec) -> bool {
    matches!(spec.kind, ServerKind::Script { .. })
}

/// Starts the servers the watch owns. With `--dry-run` it only says so: spawning a server changes something, and `--dry-run` is the promise that the run changes nothing.
fn autostart(rt: &TreeRuntime, emit: &Emit) {
    let mine: Vec<_> = rt.servers.iter().filter(|managed| autostarts(&managed.spec)).collect();
    if rt.flags.dry_run {
        emit(
            Mark::Info,
            msg!(
                "watch.tree.dry_run_start",
                "（dry-run）{ids} を起動する",
                ids = mine
                    .iter()
                    .map(|managed| managed.spec.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Some(Tone::Dim),
        );
        return;
    }
    for managed in mine {
        lifecycle::start(rt, managed, emit);
    }
}

/// Rebuilds and restarts the servers whose build is older than HEAD. The observer's finding is only a hint: the question is asked again here, because a pull may have rebuilt the same
/// servers in between, and saying "rebuilding" for a server that is up to date would be wrong. Each server goes through `lifecycle::restart`, so a failed build leaves the old one serving
/// and is not tried again at this HEAD.
fn rebuild(rt: &TreeRuntime, emit: &Emit) {
    if !gate::still_on_branch(rt) {
        return;
    }
    let Some(found) = drift::evaluate(rt, true) else {
        return;
    };
    for line in drift_report::drifted(&found, false) {
        say(emit, line);
    }
    for stale in &found.stale {
        if let Some(managed) = rt.servers.iter().find(|managed| managed.spec.id == stale.id) {
            lifecycle::restart(rt, managed, emit);
        }
    }
}

/// Merges what the observer found, says what arrived, and follows it up.
fn pull(rt: &TreeRuntime, pending: &Pending, emit: &Emit) {
    // The commit the observer read the plan from, not "whatever the remote is now": the plan and the merge are about the same thing.
    let Some(merged) = gate::merge_observed(rt, pending, emit) else {
        return;
    };
    if let Err(failed) = merged {
        say(emit, merge_report::merge_failed(failed.undone));
        let lines = tail_output_lines(&split_output_lines(&failed.output), MAX_TAIL_LINES, |count| {
            msg!(
                "watch.tree.earlier_lines",
                "... 前の {count} 行は出さない",
                count = count
            )
        });
        for line in lines {
            emit(Mark::Info, format!("  {line}"), Some(Tone::Dim));
        }
        return;
    }
    let now = now_ms();
    // Read after the merge: the pull may have brought the lockfile that decides it.
    let manager = package_manager_at(&rt.root).manager;
    let view = report::incoming_view(&pending.incoming, &describe_plan(&pending.plan, manager), now);
    {
        let mut state = rt.lock();
        state.last_pull = Some(LastPull {
            at_ms: now,
            commits: pending.incoming.behind,
        });
        state.incoming = None;
        // HEAD and how far behind it is, read after the pull so the panel shows the state after the merge rather than what the fetch saw.
        if let Ok((head, behind)) = git::repo_state(&rt.root, &rt.settings.remote) {
            state.head = Some(head);
            state.behind = behind;
        }
    }
    for line in report::pulled(&view) {
        say(emit, line);
    }
    if rt.flags.restart {
        // Every afterPull command is tried even when a restart failed, because whether a crontab is current has nothing to do with whether a server came back up, and the day the
        // build breaks is exactly the day a stale schedule hurts most.
        apply_plan(rt, &pending.plan, emit);
        run_after_pull(rt, &pending.incoming.paths, emit);
    }
}

/// Installs the dependencies with the manager the checkout's lockfile names, then restarts the servers the plan named. The lockfile is read here, after the merge: a pull that swaps one
/// lockfile for another is exactly the pull that moves the dependencies.
fn apply_plan(rt: &TreeRuntime, plan: &crate::watch::core::plan::Plan, emit: &Emit) {
    if plan.install && !install(rt, emit) {
        return;
    }
    for id in &plan.restart {
        if let Some(managed) = rt.servers.iter().find(|managed| &managed.spec.id == id) {
            lifecycle::restart(rt, managed, emit);
        }
    }
}

fn install(rt: &TreeRuntime, emit: &Emit) -> bool {
    let (program, args) = install_command(package_manager_at(&rt.root).manager);
    let label = format!("{program} {}", args.join(" "));
    run_step(rt, &label, &program, &args, emit)
}

/// Says a step began, runs the command to its end, and says how it ended. True when it succeeded.
fn run_step(rt: &TreeRuntime, label: &str, program: &str, args: &[String], emit: &Emit) -> bool {
    say(emit, step(msg!("watch.tree.step_begin", "{label} ...", label = label)));
    let done = rt.steps.run(program, args, &rt.root, emit);
    if done.ok {
        say(
            emit,
            step_ok(msg!("watch.tree.step_done", "{label} が終わった", label = label)),
        );
    } else {
        say(
            emit,
            failure(msg!(
                "watch.tree.step_failed",
                "{label} が失敗した: {detail}",
                label = label,
                detail = done.detail.unwrap_or_default()
            )),
        );
    }
    done.ok
}

/// Runs the repository's afterPull commands, in the order the config gave them. **Every command is tried**, including after an earlier one failed.
fn run_after_pull(rt: &TreeRuntime, paths: &[String], emit: &Emit) {
    for hook in hooks_to_run(&rt.settings.after_pull, paths) {
        run_step(rt, &hook.label, &hook.command, &hook.args, emit);
    }
}

/// The process-wide runtime, so the reader, the acting side, and the typed verbs (which are plain function pointers) all reach the same servers and state.
static RUNTIME: OnceLock<Option<Arc<TreeRuntime>>> = OnceLock::new();

/// Sets the process-wide runtime (once; a later call is ignored) and returns it.
pub fn install_runtime(rt: Option<Arc<TreeRuntime>>) -> Option<Arc<TreeRuntime>> {
    RUNTIME.get_or_init(|| rt).clone()
}

/// The process-wide runtime, or None when none was set or the clone group is off.
pub fn runtime() -> Option<Arc<TreeRuntime>> {
    RUNTIME.get().cloned().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::core::tree_state::occupancy;

    fn session(cwd: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.name = "x".to_string();
        row.tree = "x".to_string();
        row.cwd = cwd.to_string();
        row
    }

    #[test]
    fn a_working_directory_through_a_link_is_seen_as_inside_the_tree() {
        let dir = TempDir::new("watch-cwd-").expect("tempdir");
        let tree = dir.path.join("tree");
        std::fs::create_dir_all(tree.join("sub")).unwrap();
        let link = dir.path.join("link");
        std::os::unix::fs::symlink(&tree, &link).unwrap();
        let root = std::fs::canonicalize(&tree).unwrap().display().to_string();
        // Failing example: the recorded path goes through the link, so compared as written it is not under the root. Passing example: resolved first, it is.
        let through = vec![session(&link.join("sub").display().to_string())];
        assert!(matches!(
            occupancy(Some(&through), &root, &[]),
            crate::watch::core::tree_state::Occupancy::Clear
        ));
        assert!(matches!(
            occupancy(Some(&real_cwds(&through)), &root, &[]),
            crate::watch::core::tree_state::Occupancy::Occupied(_)
        ));
        // A directory that cannot be resolved is kept as written.
        assert_eq!(real_cwds(&[session("/nonexistent/where")])[0].cwd, "/nonexistent/where");
    }
}
