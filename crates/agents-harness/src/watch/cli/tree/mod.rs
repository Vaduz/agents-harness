//! The clone group of `harness watch`: fetching and merging origin, and restarting the dev servers.
//!
//! The clone group is **off by default** and, even when on, refuses to pull into a clone an agent session of this machine works in (→ docs/watch-design.md#clone-グループ).
//! The work is split along the line the reader contract draws:
//!
//! - **`observer`** (a `ReaderSpec`, so `harness watch --once` runs it too): fetches, reads HEAD and how far behind it is, decides the plan and the refusals, reads the servers' rows and
//!   the access logs, and returns the whole `TreeSnapshot`. A fetch is an observation; nothing here merges, installs, or starts anything. `--once` ends with the dry-run
//!   report ("N commit(s) would come in → <plan>").
//! - **`apply`** (`TreeApply`, called by the screen loop once per tick like `AutoUpdate`): refuses when an agent works in the clone, and otherwise merges what the observer found,
//!   installs, restarts the servers the plan names, runs the afterPull commands, and starts the servers the watch owns at startup. One worker thread at a time; it
//!   does not wait. It also rebuilds a server whose build is older than HEAD when HEAD moved by a route other than the watch's own pull (`drift`).

pub mod apply;
pub mod drift;
pub mod drift_report;
mod factory;
pub mod gate;
pub mod lifecycle;
pub mod merge_report;
pub mod observer;
pub mod report;
pub mod settings;
#[cfg(test)]
pub mod testing;
pub mod tick;
pub mod verbs;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::watch::core::git_output::Incoming;
use crate::watch::core::plan::Plan;
use crate::watch::core::tree_state::SaidOnce;
use crate::watch::core::types::clone::{IncomingView, LastPull};
use crate::watch::io::server::Server;
use crate::watch::io::stream_command::{StepRunner, StreamSteps};

use crate::config::value::Value;
use crate::msg;
use settings::server::{ServerSpec, server_for_start};
use settings::{TreeSettings, log_dir_of, settings_of};

/// The flags of one run that decide what the clone group does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeFlags {
    /// Report what a pull would do, and do nothing (`--dry-run`).
    pub dry_run: bool,
    /// Restart the servers and run the afterPull commands after a pull. `--no-restart` turns it off: the merge still happens, and an install does not, because an install
    /// belongs to the same step as the restart it feeds.
    pub restart: bool,
    /// Also say when the clone is level with the remote (`--verbose`).
    pub verbose: bool,
    /// How often git is checked, in seconds (`--interval`).
    pub interval_seconds: u64,
    /// The npm scripts to run as servers of this watch (`--start`, repeatable).
    pub start: Vec<String>,
    /// The script that has to pass before a `--start` server is stopped for a restart (`--build`).
    pub build: Option<String>,
}

/// How often git is checked when `--interval` is not given.
const DEFAULT_INTERVAL_SECONDS: u64 = 60;

impl Default for TreeFlags {
    fn default() -> TreeFlags {
        TreeFlags {
            dry_run: false,
            restart: true,
            verbose: false,
            interval_seconds: DEFAULT_INTERVAL_SECONDS,
            start: Vec::new(),
            build: None,
        }
    }
}

/// A server and what it was described as.
pub struct Managed {
    pub spec: ServerSpec,
    pub server: Arc<dyn Server>,
}

/// What the observer found that the apply side may act on: the incoming change and the plan for it, with no refusal in the way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub incoming: Incoming,
    pub plan: Plan,
}

/// The state the observer and the apply side share. Locks are held briefly, never across a fetch, a merge, or a wait.
#[derive(Debug, Default)]
pub struct TreeState {
    /// Why the pull and the rebuild are stopped just now (the checkout is not on the watched branch), or None. The observer sets and clears it at every read.
    pub off_branch: Option<String>,
    /// Git is to be checked at the next read without waiting for `next_fetch_at_ms`: the branch came back, or the apply side found that what was observed no longer holds.
    pub recheck: bool,
    pub head: Option<String>,
    pub behind: u32,
    pub last_pull: Option<LastPull>,
    pub incoming: Option<IncomingView>,
    pub pending: Option<Pending>,
    /// The HEAD at which the observer found a server running an older build than HEAD (`drift`), for the apply side to act on. The apply side asks again before it acts.
    pub drift: Option<String>,
    /// For each server, the HEAD at which a build or a preparation for it failed. It is not tried again until HEAD moves.
    pub failed: std::collections::BTreeMap<String, String>,
    /// What was last said about a drift, so a dry run says it once.
    pub drift_said: SaidOnce,
    /// When git is next checked (epoch ms). 0 means at once.
    pub next_fetch_at_ms: i64,
    pub said: SaidOnce,
}

/// Everything the clone group of one `harness watch` is made of.
pub struct TreeRuntime {
    pub root: PathBuf,
    pub log_dir: PathBuf,
    pub settings: TreeSettings,
    pub flags: TreeFlags,
    pub servers: Vec<Managed>,
    pub steps: Arc<dyn StepRunner>,
    pub state: Mutex<TreeState>,
    /// Held while git runs a fetch or a merge, so the two never overlap in one repository.
    pub git_gate: Mutex<()>,
}

impl TreeRuntime {
    /// A runtime from its parts. The six arguments are the struct's own independent public fields (nothing in them is passed on together elsewhere), so they are not grouped.
    pub fn new(
        root: PathBuf,
        log_dir: PathBuf,
        settings: TreeSettings,
        flags: TreeFlags,
        servers: Vec<Managed>,
        steps: Arc<dyn StepRunner>,
    ) -> TreeRuntime {
        TreeRuntime {
            root,
            log_dir,
            settings,
            flags,
            servers,
            steps,
            state: Mutex::new(TreeState::default()),
            git_gate: Mutex::new(()),
        }
    }

    /// The runtime of this run, from `[watch]` (`values`, with the defaults filled in) and the flags. The servers are the settings' servers (whether or not the clone pulls: `pull` switches taking in
    /// origin, not looking after the dev servers) followed by the `--start` ones; a `--start` whose id a described server already has is left out with one line saying so.
    pub fn build(
        root: &Path,
        values: &[(String, Value)],
        flags: TreeFlags,
        make: &dyn Fn(&ServerSpec, &Path, &Path) -> Arc<dyn Server>,
        steps: Arc<dyn StepRunner>,
    ) -> TreeRuntime {
        let mut settings = settings_of(values);
        let log_dir = log_dir_of(root, values);
        for script in &flags.start {
            if settings.servers.iter().any(|server| &server.id == script) {
                settings.problems.push(msg!(
                    "watch.tree.start_clash",
                    "--start {id} は除いた: 同じ id のサーバが設定に在る",
                    id = script
                ));
            } else {
                settings.servers.push(server_for_start(script, flags.build.as_deref()));
            }
        }
        let servers = settings
            .servers
            .iter()
            .map(|spec| Managed {
                spec: spec.clone(),
                server: make(spec, root, &log_dir),
            })
            .collect();
        TreeRuntime::new(root.to_path_buf(), log_dir, settings, flags, servers, steps)
    }

    /// Whether the clone group has anything to do: a pull (the setting), or servers to run (`--start`, or `[[watch.servers]]`, whether or not the clone pulls).
    pub fn active(&self) -> bool {
        self.settings.pull || !self.servers.is_empty()
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, TreeState> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// One line for every entry of the clone group that was left out. For a run in which the group has nothing to do, so its reader does not start: nothing else
/// of the group is shown or started.
pub fn left_out(values: &[(String, Value)]) -> Vec<String> {
    settings_of(values).problems
}

/// The clone group of this run, or None when it has nothing to do (the default: `pull` is off and no `--start` was given). Built once per process, from `[watch]` and the
/// flags, so the reader, the acting side, and the typed verbs reach the same servers and state.
pub fn runtime_for(options: &super::args::Options) -> Option<Arc<TreeRuntime>> {
    if let Some(rt) = apply::runtime() {
        return Some(rt);
    }
    let values = crate::config::section::values("watch", &crate::config::defaults::defaults("watch"));
    // The root as agent sessions report their working directories: absolute, with links resolved.
    let root = std::fs::canonicalize(crate::config::repo_root::root())
        .unwrap_or_else(|_| crate::config::repo_root::root().to_path_buf());
    let steps: Arc<dyn StepRunner> = Arc::new(StreamSteps);
    let make_steps = Arc::clone(&steps);
    let rt = TreeRuntime::build(
        &root,
        &values,
        options.tree.clone(),
        &move |spec, root, log_dir| factory::make(spec, root, log_dir, &make_steps),
        steps,
    );
    apply::install_runtime(rt.active().then(|| Arc::new(rt)))
}

#[cfg(test)]
mod tests;
