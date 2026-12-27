//! Which kind of server a described `[[watch.servers]]` entry becomes.

use std::path::Path;
use std::sync::Arc;

use crate::watch::cli::tree::settings::server::{ServerKind, ServerSpec};
use crate::watch::core::package_manager::run_command;
use crate::watch::io::command_server::CommandServer;
use crate::watch::io::detached_server::{DetachedServer, DetachedSpec, SETTLE};
use crate::watch::io::package_manager::package_manager_at;
use crate::watch::io::script_server::{ChildServer, ChildSpec, CommandLine, READY_TIMEOUT};
use crate::watch::io::server::Server;
use crate::watch::io::stream_command::StepRunner;

/// The server for `spec`, whose files (`<log_dir>/<id>.txt`, `servers/<id>.pid`) are under `log_dir` and which runs in `root`.
pub fn make(spec: &ServerSpec, root: &Path, log_dir: &Path, steps: &Arc<dyn StepRunner>) -> Arc<dyn Server> {
    match &spec.kind {
        ServerKind::Commands(commands) => {
            Arc::new(CommandServer::new(&spec.id, commands.clone(), root, Arc::clone(steps)))
        }
        ServerKind::Script { script, detached, .. } => {
            // The package manager is read each time the server starts: a pull may have moved the repository from one to another.
            let command: CommandLine = {
                let (root, script) = (root.to_path_buf(), script.clone());
                Arc::new(move || run_command(package_manager_at(&root).manager, &script))
            };
            let manager = package_manager_at(root).manager;
            let log_file = log_dir.join(format!("{}.txt", spec.id));
            if *detached {
                Arc::new(DetachedServer::new(DetachedSpec {
                    id: spec.id.clone(),
                    command,
                    cwd: root.to_path_buf(),
                    log_file,
                    log_dir: log_dir.to_path_buf(),
                    script: script.clone(),
                    mode: Some(format!("{manager} detached")),
                    settle: SETTLE,
                }))
            } else {
                Arc::new(ChildServer::new(ChildSpec {
                    id: spec.id.clone(),
                    command,
                    cwd: root.to_path_buf(),
                    log_file,
                    mode: Some(manager.to_string()),
                    ready_timeout: READY_TIMEOUT,
                }))
            }
        }
    }
}
