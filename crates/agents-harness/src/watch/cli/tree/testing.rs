//! Fakes for the tests of the clone group: a server that records what it was asked, and a runner that records the commands and answers from a script.

use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::watch::cli::tree::settings::TreeSettings;
use crate::watch::cli::tree::settings::server::ServerSpec;
use crate::watch::cli::tree::{Managed, TreeFlags, TreeRuntime};
use crate::watch::core::types::{
    clone::{ServerState, WatchServerRow},
    event::{Mark, Tone},
};
use crate::watch::io::server::Server;
use crate::watch::io::stream_command::{Emit, StepResult, StepRunner};

/// A server that is up or down, and keeps the calls made on it in a log shared with the test.
pub struct FakeServer {
    id: String,
    up: Mutex<bool>,
    pub calls: Arc<Mutex<Vec<String>>>,
    /// Whether a start works.
    pub start_works: bool,
    /// The owner the row shows: set to a process outside the watch by a test of that case.
    pub owner: Option<String>,
}

impl FakeServer {
    pub fn new(id: &str, up: bool, calls: &Arc<Mutex<Vec<String>>>) -> FakeServer {
        FakeServer {
            id: id.to_string(),
            up: Mutex::new(up),
            calls: Arc::clone(calls),
            start_works: true,
            owner: None,
        }
    }
}

impl Server for FakeServer {
    fn row(&self) -> WatchServerRow {
        let up = *self.up.lock().unwrap();
        let mut row = crate::test_support::server_row();
        row.server = self.id.clone();
        row.state = if up { ServerState::Up } else { ServerState::Down };
        row.owner.clone_from(&self.owner);
        row
    }

    fn start(&self, _emit: &Emit) -> bool {
        self.calls.lock().unwrap().push(format!("start {}", self.id));
        if self.start_works {
            *self.up.lock().unwrap() = true;
        }
        self.start_works
    }

    fn stop(&self, _emit: &Emit) -> bool {
        self.calls.lock().unwrap().push(format!("stop {}", self.id));
        *self.up.lock().unwrap() = false;
        true
    }

    fn leave(&self) {
        self.calls.lock().unwrap().push(format!("leave {}", self.id));
    }
}

/// A runner that records `program args` and answers failure for the lines in `failing` (matched as a prefix of the recorded line), success for the rest.
pub struct FakeSteps {
    pub calls: Arc<Mutex<Vec<String>>>,
    pub failing: Vec<String>,
}

impl StepRunner for FakeSteps {
    fn run(&self, program: &str, args: &[String], _cwd: &Path, emit: &Emit) -> StepResult {
        let line = if args.is_empty() {
            program.to_string()
        } else {
            format!("{program} {}", args.join(" "))
        };
        self.calls.lock().unwrap().push(line.clone());
        emit(Mark::Info, format!("  ran {line}"), Some(Tone::Dim));
        if self.failing.iter().any(|prefix| line.starts_with(prefix.as_str())) {
            StepResult {
                ok: false,
                detail: Some("exit 1".to_string()),
            }
        } else {
            StepResult { ok: true, detail: None }
        }
    }
}

/// A runtime over `root` with fake servers (id, up) and a fake runner, sharing one call log with the test.
pub fn runtime(
    root: &Path,
    settings: TreeSettings,
    flags: TreeFlags,
    servers: &[(&str, bool)],
    failing: &[&str],
) -> (Arc<TreeRuntime>, Arc<Mutex<Vec<String>>>) {
    runtime_owned(root, settings, flags, servers, failing, None)
}

/// [`runtime`] whose servers all show `owner` as the owner of their row.
pub fn runtime_owned(
    root: &Path,
    settings: TreeSettings,
    flags: TreeFlags,
    servers: &[(&str, bool)],
    failing: &[&str],
    owner: Option<&str>,
) -> (Arc<TreeRuntime>, Arc<Mutex<Vec<String>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let managed = servers
        .iter()
        .map(|(id, up)| {
            let spec: ServerSpec = settings
                .servers
                .iter()
                .find(|spec| spec.id == *id)
                .cloned()
                .unwrap_or_else(|| crate::watch::cli::tree::settings::server::server_for_start(id, None));
            Managed {
                spec,
                server: Arc::new({
                    let mut server = FakeServer::new(id, *up, &calls);
                    server.owner = owner.map(str::to_string);
                    server
                }),
            }
        })
        .collect();
    let steps = Arc::new(FakeSteps {
        calls: Arc::clone(&calls),
        failing: failing.iter().map(|line| (*line).to_string()).collect(),
    });
    let rt = TreeRuntime::new(root.to_path_buf(), root.join("log"), settings, flags, managed, steps);
    (Arc::new(rt), calls)
}
