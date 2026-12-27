//! The reader of the clone group: one `ReaderSpec` that fetches, reads the servers and their logs, and returns the whole `TreeSnapshot` (→ `crates/agents-harness/src/watch/io/reader.rs`).
//!
//! One reader, not two: a snapshot replaces `repo`, `servers`, `access`, and `incoming` together, so two readers writing different parts would overwrite each other. The loop asks
//! it every second, which is how often the servers' rows and the access panes are read; git is asked only when `--interval` seconds have passed since the last time, so a slow fetch holds up the
//! next snapshot of this reader and no other section (each reader has a thread of its own). The one git question asked every second is which branch the checkout is on, while the
//! pull is on: a pull is allowed only on the watched one.
//!
//! **It only observes** (the contract of `ReaderSpec::read`): a fetch writes only the remote-tracking refs, and the access state file is not written on `--once`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::clock::now_ms;
use crate::msg;
use crate::watch::cli::tree::report::Said;
use crate::watch::cli::tree::{TreeRuntime, tick};
use crate::watch::core::section::{Section, TreeSnapshot, Update};
use crate::watch::core::types::{
    clone::{AccessPane, RepoView},
    event::{Mark, WatchEvent},
};
use crate::watch::io::access_rows::AccessFollower;
use crate::watch::io::git;
use crate::watch::io::reader::ReaderSpec;

/// How many access rows a pane keeps. How many are drawn follows from the terminal's height.
const ACCESS_ROWS: usize = 40;

/// How often the loop asks. A server's row and an access pane are read at this rate.
const ASK_EVERY: Duration = Duration::from_secs(1);

pub struct Observer {
    rt: Arc<TreeRuntime>,
    once: bool,
    follower: AccessFollower,
    /// Whether the settings' problems have been said.
    introduced: bool,
}

fn event(now_ms: i64, said: Said) -> Update {
    let (mark, text, tone) = said;
    Update::Event(WatchEvent {
        at_ms: now_ms,
        mark,
        text,
        tone,
    })
}

impl Observer {
    pub fn new(rt: Arc<TreeRuntime>, once: bool) -> Observer {
        let follower = AccessFollower::new(&rt.log_dir, ACCESS_ROWS);
        Observer {
            rt,
            once,
            follower,
            introduced: false,
        }
    }

    /// Said once at the start: the entries of the settings that were left out.
    fn introduce(&self, now_ms: i64) -> Vec<Update> {
        self.rt
            .settings
            .problems
            .iter()
            .map(|problem| event(now_ms, (Mark::Warn, problem.clone(), None)))
            .collect()
    }

    /// Whether the checkout is on the watched branch, asked at **every** read: it can move while the watch runs (a detached HEAD for a review, a branch for a change), and a
    /// merge would then go into that. Leaving the branch drops what was found for the apply side; coming back has git checked at once. Each change is said once.
    fn watched_branch(&self, now_ms: i64) -> (bool, Option<Update>) {
        let branch = &self.rt.settings.branch;
        let found = git::check_branch(&self.rt.root, branch);
        let mut state = self.rt.lock();
        let Err(current) = found else {
            let resumed = state.off_branch.take().map(|_| {
                state.recheck = true;
                let text = msg!(
                    "watch.tree.branch_resumed",
                    "checkout が {branch} になったので、pull と build し直しを再開する",
                    branch = branch
                );
                event(now_ms, (Mark::Info, text, None))
            });
            return (true, resumed);
        };
        let reason = if current.is_empty() {
            msg!(
                "watch.tree.branch_unreadable",
                "branch を読めないので、読めるまで pull と build し直しを止める（見張るのは {branch} だけ）",
                branch = branch
            )
        } else {
            // What `rev-parse --abbrev-ref` answers with for a detached HEAD.
            let current = if current == "HEAD" {
                "detached HEAD"
            } else {
                current.as_str()
            };
            msg!(
                "watch.tree.wrong_branch",
                "pull は {branch} の branch だけで動く（今は {current}）。{branch} になるまで pull と build し直しを止める",
                branch = branch,
                current = current
            )
        };
        let changed = state.off_branch.as_deref() != Some(reason.as_str());
        let said = changed.then(|| event(now_ms, (Mark::Warn, reason.clone(), None)));
        state.off_branch = Some(reason);
        state.head = None;
        state.incoming = None;
        state.pending = None;
        state.drift = None;
        // A refusal is said again after the return.
        state.said.clear();
        (false, said)
    }

    /// One reading.
    pub fn read(&mut self, now_ms: i64) -> Vec<Update> {
        let mut updates = Vec::new();
        if !self.introduced {
            self.introduced = true;
            updates.extend(self.introduce(now_ms));
        }
        let mut pulls = false;
        if self.rt.settings.pull {
            let (on_branch, said) = self.watched_branch(now_ms);
            pulls = on_branch;
            updates.extend(said);
        }
        if pulls {
            // Taken before the tick: a request the apply side makes while git runs is kept for the next read.
            let recheck = std::mem::take(&mut self.rt.lock().recheck);
            let due = self.once || recheck || now_ms >= self.rt.lock().next_fetch_at_ms;
            if due {
                for said in tick::tick(&self.rt, now_ms, self.once) {
                    updates.push(event(now_ms, said));
                }
                let interval = i64::try_from(self.rt.flags.interval_seconds).unwrap_or(i64::MAX) * 1_000;
                self.rt.lock().next_fetch_at_ms = now_ms.saturating_add(interval);
            }
        }
        updates.push(Update::Section(Section::Tree(Box::new(self.snapshot(now_ms, pulls)))));
        updates
    }

    fn snapshot(&mut self, now_ms: i64, pulls: bool) -> TreeSnapshot {
        let servers: Vec<_> = self.rt.servers.iter().map(|managed| managed.server.row()).collect();
        let mut access = BTreeMap::new();
        for row in &servers {
            if row.log_files.is_empty() {
                continue;
            }
            let rows = self.follower.rows(&row.log_files, now_ms, !self.once);
            access.insert(
                row.server.clone(),
                AccessPane {
                    file: row.log_files.first().cloned(),
                    rows,
                },
            );
        }
        let state = self.rt.lock();
        let repo = state.head.clone().filter(|_| pulls).map(|head| RepoView {
            root: self.rt.root.display().to_string(),
            branch: self.rt.settings.branch.clone(),
            head,
            remote: self.rt.settings.remote.clone(),
            behind: state.behind,
        });
        TreeSnapshot {
            repo,
            last_pull: state.last_pull,
            next_check_seconds: (pulls && !self.once)
                .then(|| u64::try_from((state.next_fetch_at_ms - now_ms).max(0) / 1_000).unwrap_or(0)),
            servers,
            access,
            incoming: state.incoming.clone().filter(|_| pulls),
        }
    }
}

/// The reader of the clone group, or None when the group has nothing to do (the default).
pub fn reader(rt: &Arc<TreeRuntime>, once: bool) -> Option<ReaderSpec> {
    if !rt.active() {
        return None;
    }
    let mut observer = Observer::new(Arc::clone(rt), once);
    Some(ReaderSpec {
        name: "tree",
        interval: ASK_EVERY,
        read: Box::new(move || observer.read(now_ms())),
    })
}
