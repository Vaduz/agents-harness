//! Restarting a session that runs an older version of its CLI than the installed one, by itself: the pass the screen loop calls once per tick (→ docs/decisions/restart.md#watch-は-idle-で遅れたセッションを会話を続けて再起動する).
//!
//! It goes through **the restart the dashboard's `restart` verb runs** (`session_actions::restart_session_by`), not a second mechanism: the sequence is handed to tmux with a record on the pane. What is added is
//! the choice of sessions (`core::sessions::auto_restart`) and the checks that need reading (the repository, the input box, the argv), all of them before anything is stopped. The reading and the restart run on a
//! thread of their own, because they start `git`, `ps` and `tmux`; **one thread at a time**, and none while a typed verb or another automatic action runs (`busy`).
//!
//! `harness watch --once` never builds one of these: the readers only observe.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use crate::clock::now_ms;
use crate::msg;
use crate::process::git::{first_commits, is_same_repository, toplevel};
use crate::process::tmux::Unanswered;
use crate::watch::core::section::Update;
use crate::watch::core::sessions::auto_restart::{
    Candidate, MIN_IDLE_SECONDS, candidates,
    draft::width_note,
    gates::{Hold, check},
    settle_key,
};
use crate::watch::core::types::{
    event::{Mark, Tone},
    machine::ToolVersionRow,
    panel::WatchPanel,
};
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::stream_command::{Emit, emit_to};

mod outside;
mod shared;
mod text;

use outside::Outside;
use shared::Shared;
use text::{hold_text, pending_messages};

/// How long a session that was held (a draft in its input box) is left before it is looked at again. The reading is a few processes, so it is not done every tick.
const RETRY_AFTER_MS: i64 = 60_000;

/// The automatic restart state of one `harness watch`.
pub struct AutoRestart {
    enabled: bool,
    root: PathBuf,
    updates: Sender<Update>,
    shared: Arc<Mutex<Shared>>,
    /// What is read or done outside the process (the real ones, except in a test).
    outside: Outside,
    /// The thread that looks and restarts.
    job: BackgroundJob,
}

impl AutoRestart {
    pub fn new(enabled: bool, root: &Path, updates: Sender<Update>) -> AutoRestart {
        AutoRestart {
            enabled,
            root: root.to_path_buf(),
            updates,
            shared: Arc::new(Mutex::new(Shared::default())),
            outside: Outside::real(),
            job: BackgroundJob::new(Some("watch-restart")),
        }
    }

    #[cfg(test)]
    fn with_outside(mut self, outside: Outside) -> AutoRestart {
        self.outside = outside;
        self
    }

    /// Whether the thread this struct started is still running.
    pub fn is_running(&self) -> bool {
        self.job.is_running()
    }

    /// One pass: starts the thread that looks at the sessions due and restarts those that pass every check, and returns whether it started one. Nothing when off, when `busy`, when the thread runs, when the
    /// sessions or the installed versions are not read yet, or when no session qualifies.
    pub fn pass(&mut self, panel: &WatchPanel, now_ms: i64, busy: bool) -> bool {
        if !self.enabled || busy || self.is_running() {
            return false;
        }
        let Some(rows) = panel.sessions.as_deref() else {
            return false;
        };
        let due: Vec<Candidate> = {
            let shared = self.shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            candidates(rows, &panel.versions, &shared.settled)
                .into_iter()
                .filter(|candidate| {
                    let key = key_of(candidate);
                    shared.retry_at.get(&key).is_none_or(|at| *at <= now_ms)
                })
                .collect()
        };
        if due.is_empty() {
            return false;
        }
        let versions = panel.versions.clone();
        let (root, shared, emit, outside) = (
            self.root.clone(),
            Arc::clone(&self.shared),
            emit_to(&self.updates, crate::clock::now_ms),
            self.outside,
        );
        let started = self.job.start(move || {
            let work = Work {
                root,
                shared,
                emit,
                versions,
                outside,
            };
            for candidate in due {
                work.one(&candidate);
            }
        });
        started.is_ok()
    }
}

fn key_of(candidate: &Candidate) -> String {
    settle_key(
        &candidate.row.agent,
        candidate.row.session_id.as_deref().unwrap_or_default(),
        &candidate.installed,
    )
}

/// What the thread works with.
struct Work {
    root: PathBuf,
    shared: Arc<Mutex<Shared>>,
    emit: Emit,
    versions: Vec<ToolVersionRow>,
    outside: Outside,
}

impl Work {
    fn shared(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn settle(&self, key: &str) {
        self.shared().settled.insert(key.to_string());
    }

    /// Says `text` unless `reason` was said for this session already.
    fn say_once(&self, key: &str, reason: &str, mark: Mark, text: String) {
        if self.shared().said.insert(format!("{key}|{reason}")) {
            (self.emit)(mark, text, Some(Tone::Dim));
        }
    }

    /// Whether the session works in this watch's repository: the clone of the watch itself, or a sibling Worker clone (`<name><number>`), of the same repository (told apart by the first commits of git).
    /// A session of another repository on the same machine is not this watch's to restart (that repository's Organizer handles its own).
    fn in_repository(&self, cwd: &str) -> bool {
        let Some(top) = toplevel(Path::new(cwd)) else {
            return false;
        };
        let top = crate::config::repo_root::resolve(&top).unwrap_or(top);
        let root = crate::config::repo_root::resolve(&self.root).unwrap_or_else(|| self.root.clone());
        let named = top == root
            || crate::worker_clone::clone_number(
                &top,
                crate::worker_clone::clones_parent(&root),
                &crate::worker_clone::repo_name(&root),
            )
            .is_some();
        named && is_same_repository(&first_commits(&top), &first_commits(&root))
    }

    /// One session: the scope, a fresh look at its row, the checks that need reading, then the restart. The row is read again here because the panel's is up to a few seconds old, and a session that has gone
    /// busy in between must not be stopped.
    fn one(&self, candidate: &Candidate) {
        let key = key_of(candidate);
        if !self.in_repository(&candidate.row.cwd) {
            self.settle(&key);
            return;
        }
        let hold = |reason: &str, text: String| {
            self.say_once(&key, reason, Mark::Warn, text);
            self.shared().retry_at.insert(key.clone(), now_ms() + RETRY_AFTER_MS);
        };
        // Without tmux's answer it is not known where the session is or what its pane runs: held, and looked at again later.
        let unanswered = |why: Unanswered| {
            hold(
                "tmux_unanswered",
                msg!(
                    "watch.restart.tmux_unanswered",
                    "{agent}（pid {pid}）は、tmux の状態が分からないので再起動しない（{reason}）",
                    agent = candidate.row.agent,
                    pid = candidate.row.pid,
                    reason = why
                ),
            );
        };
        let fresh = match (self.outside.read)() {
            Ok(fresh) => fresh,
            Err(why) => return unanswered(why),
        };
        let settled = self.shared().settled.clone();
        let Some(current) = candidates(&fresh, &self.versions, &settled)
            .into_iter()
            .find(|found| found.row.pid == candidate.row.pid)
        else {
            return;
        };
        let row = &current.row;
        let (from, installed) = (row.version.clone().unwrap_or_default(), current.installed.clone());
        let Some(pane) = row.restart_pane() else {
            hold(
                "no_pane",
                msg!(
                    "watch.restart.no_pane",
                    "{agent}（pid {pid}、{from}）は、インストール済みの {installed} より古いが、再起動できる tmux のペインで動いていないので再起動しない",
                    agent = row.agent,
                    pid = row.pid,
                    from = from,
                    installed = installed
                ),
            );
            return;
        };
        let screen = (self.outside.screen)(pane);
        let argv = (self.outside.argv)(row.pid);
        let pending = pending_messages(row, &mut self.shared().pending);
        let start_command = match (self.outside.start_command)(pane) {
            Ok(start_command) => start_command,
            Err(why) => return unanswered(why),
        };
        if let Err(held) = check(
            &row.agent,
            row.role.is_some(),
            &argv,
            screen.as_deref(),
            pending,
            start_command.as_deref(),
        ) {
            let (reason, mut text) = hold_text(&held, row, &from, &installed);
            if held == Hold::DraftUnreadable {
                text.push_str(&width_note((self.outside.width)(pane)));
            }
            hold(reason, text);
            return;
        }
        (self.emit)(
            Mark::Version,
            msg!(
                "watch.restart.auto",
                "{agent}（pid {pid}）を再起動する: {from} で起動していて、インストール済みは {installed}。{seconds} 秒以上 idle",
                agent = row.agent,
                pid = row.pid,
                from = from,
                installed = installed,
                seconds = MIN_IDLE_SECONDS
            ),
            None,
        );
        // Settled whatever the outcome: a restart that failed, or one after which the session still reads the old version, is not tried again for this installed version.
        self.settle(&key);
        let outcome = (self.outside.restart)(row);
        for step in outcome.steps {
            (self.emit)(step.mark, step.text, None);
        }
    }
}

#[cfg(test)]
mod tests;
