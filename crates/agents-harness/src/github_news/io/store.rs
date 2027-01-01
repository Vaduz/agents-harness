//! The state of one repository on disk: `<state>/agents-harness/github-news/<host>%<owner>%<name>.json`. It belongs to the machine, so every watch of it shares one, under a lock.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::github_news::core::state::State;
use crate::message::io::dirs::Dirs;
use crate::message::io::lock::{self, Lock};
use crate::message::io::store::write_private;
use crate::private_dir::ensure_private;

pub struct Store {
    path: PathBuf,
}

impl Store {
    /// The store of the repository `host/owner/name`.
    pub fn of(dirs: &Dirs, repository: &str) -> Store {
        let name = repository.to_lowercase().replace('/', "%");
        Store {
            path: dirs.beside("github-news").join(format!("{name}.json")),
        }
    }

    /// The lock, or None while another watch reads this repository (or the state cannot be written at all).
    pub fn hold(&self) -> Option<Lock> {
        ensure_private(self.path.parent()?).ok()?;
        // A short wait: a child another thread forked holds a lock that was just let go until it execs (→ `message::io::lock`). Whoever waited finds the time of the next read ahead of it.
        lock::acquire(&self.path.with_extension("lock"), Duration::from_secs(5)).ok()
    }

    /// What is remembered, or the state of a repository never read.
    pub fn load(&self) -> State {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| State::of(&text))
            .unwrap_or_default()
    }

    pub fn save(&self, state: &State) -> Result<(), String> {
        write_private(&self.path, state.to_json().as_bytes())
    }
}
