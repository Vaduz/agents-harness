//! Servers that run an older build than HEAD, however HEAD got there.
//!
//! A pull by the watch is judged from the paths it brings in (`plan_from_incoming`). HEAD also moves when someone pulls by hand and when a commit is made in the clone, and then the next
//! fetch finds the clone level with the remote and nothing is judged at all: the server goes on serving a build that lacks the change. So the question is asked another way, once per
//! server: **what differs between the commit this server's build came from and HEAD now, and does its restart rule call for a restart?** The commit is a note on disk
//! (`crates/agents-harness/src/watch/io/built_mark.rs`), written whenever the watch builds (`lifecycle::restart`), so it does not matter which route moved HEAD, and a detached server adopted by
//! the next watch brings its note with it.
//!
//! The baseline moves in two cases only: a build succeeded at HEAD, or the rule says what changed does not matter (then the build is as good as new). It never moves because the watch merged:
//! a pull by hand followed by the watch's own merge must still be seen, and the plan of the merge covers only what the merge brought.
//!
//! The decision and what was rejected are in docs/decisions/architecture.md#watch-はサーバの-build-に入っていない変更をbuild-の元の-commit-と-head-の差で見つけpull-の外で-head-が動いても-build-し直す).
//!
//! **Only the restart rules decide.** `pull_blocked` is about what must not arrive from the remote; a commit this clone made itself is not one of those. Nothing here knows any repository's paths.

use crate::watch::cli::tree::TreeRuntime;
use crate::watch::core::plan::{Changes, unbuilt_servers};
use crate::watch::core::types::clone::ServerState;
use crate::watch::io::built_mark;
use crate::watch::io::git::{self, Since};

/// A server whose build is out of date, and what is known about why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stale {
    pub id: String,
    /// The commit its build came from.
    pub base: String,
    /// What changed since, or None when the commit is gone from the repository.
    pub paths: Option<Vec<String>>,
}

/// What one evaluation found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drift {
    pub head: String,
    pub stale: Vec<Stale>,
}

/// Reads HEAD and each server's note and finds the servers that are out of date. With `persist`, the notes that need writing are written: a server with no note takes HEAD as
/// its baseline (the first run, or an upgrade, must not rebuild a server nobody changed), and a server the rules say is not affected moves up to HEAD. Without it (`--once`,
/// `--dry-run`) nothing is written, because those runs promise to change nothing.
///
/// A server that is **not up** is left alone, as is one whose rebuild already failed at this HEAD: a stopped server was stopped on purpose or by a crash and is not this
/// function's to start, and a failed build run again at the same HEAD fails the same way once a minute.
pub fn evaluate(rt: &TreeRuntime, persist: bool) -> Option<Drift> {
    let (head, changes) = {
        let _gate = rt.git_gate.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let head = git::head(&rt.root).ok()?;
        (head.clone(), changes_since_builds(rt, &head, persist))
    };
    let infos: Vec<_> = changes.iter().map(|(change, _)| change.clone()).collect();
    let stale_ids = unbuilt_servers(&infos, &rt.settings.server_policies());
    if persist {
        // What the rules say does not matter is as new as HEAD.
        for (change, _) in &changes {
            if !stale_ids.contains(&change.id) {
                built_mark::write(&rt.log_dir, &change.id, &head);
            }
        }
    }
    let failed = rt.lock().failed.clone();
    let stale = changes
        .into_iter()
        .filter(|(change, _)| stale_ids.contains(&change.id))
        .filter(|(change, _)| failed.get(&change.id) != Some(&head))
        .filter(|(change, _)| {
            rt.servers
                .iter()
                .find(|managed| managed.spec.id == change.id)
                .is_some_and(|managed| managed.server.row().state == ServerState::Up)
        })
        .map(|(change, base)| Stale {
            id: change.id,
            base,
            paths: change.paths,
        })
        .collect::<Vec<_>>();
    (!stale.is_empty()).then_some(Drift { head, stale })
}

/// For each server that has a note differing from `head`: what changed since. A server with no note takes `head` (written when `persist`), and so has nothing here. A diff that
/// git could not give (not a missing commit, but a failure) leaves the server out for this round: the next one asks again.
fn changes_since_builds(rt: &TreeRuntime, head: &str, persist: bool) -> Vec<(Changes, String)> {
    let mut found = Vec::new();
    for managed in &rt.servers {
        let id = &managed.spec.id;
        let Some(base) = built_mark::read(&rt.log_dir, id) else {
            if persist {
                built_mark::write(&rt.log_dir, id, head);
            }
            continue;
        };
        if base == head {
            continue;
        }
        let paths = match git::changed_since(&rt.root, &base) {
            Since::Paths(paths) => Some(paths),
            Since::Gone => None,
            Since::Unreadable => continue,
        };
        found.push((Changes { id: id.clone(), paths }, base));
    }
    found
}

/// The ids of a drift, for a line that names them.
pub fn ids(drift: &Drift) -> Vec<&str> {
    drift.stale.iter().map(|stale| stale.id.as_str()).collect()
}
