//! A server the harness does not spawn: three command lines (start, stop, probe) that something else answers to (systemd, pm2, a Makefile target).
//!
//! `start` and `stop` run to completion with their output as events,
//! and `probe` exits 0 when the server is up. The probe is a process, so the row **caches** it for `PROBE_TTL`: the panel asks every second.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::msg;
use crate::process;
use crate::watch::core::types::{
    clone::{ServerState, WatchServerRow},
    event::{Mark, Tone},
};
use crate::watch::io::server::Server;
use crate::watch::io::stop_tree::report_stopped;
use crate::watch::io::stream_command::{Emit, StepRunner};

/// How long a probe's answer is kept.
const PROBE_TTL: Duration = Duration::from_secs(5);
/// How long a probe may take before it counts as "not up".
const PROBE_TIMEOUT_SECONDS: u64 = 10;

/// The three commands (argv lists) that run a server the harness does not spawn: start and stop run to completion, and `probe` exits 0 when the server is up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSet {
    pub start: Vec<String>,
    pub stop: Vec<String>,
    pub probe: Vec<String>,
}

pub struct CommandServer {
    id: String,
    commands: CommandSet,
    cwd: PathBuf,
    steps: Arc<dyn StepRunner>,
    seen: Mutex<Option<(Instant, ServerState)>>,
}

impl CommandServer {
    pub fn new(id: &str, commands: CommandSet, cwd: &Path, steps: Arc<dyn StepRunner>) -> CommandServer {
        CommandServer {
            id: id.to_string(),
            commands,
            cwd: cwd.to_path_buf(),
            steps,
            seen: Mutex::new(None),
        }
    }

    fn forget(&self) {
        *self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// Asks the probe now, whatever the cache says.
    fn ask(&self) -> ServerState {
        let Some((program, args)) = self.commands.probe.split_first() else {
            return ServerState::Down;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let state = match process::timed::run_grouped(Path::new(program), &args, &self.cwd, PROBE_TIMEOUT_SECONDS).ok()
        {
            Some(done) if done.success() => ServerState::Up,
            _ => ServerState::Down,
        };
        *self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((Instant::now(), state));
        state
    }

    fn state(&self) -> ServerState {
        let kept = *self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match kept {
            Some((at, state)) if at.elapsed() < PROBE_TTL => state,
            _ => self.ask(),
        }
    }

    fn run(&self, line: &[String], emit: &Emit) -> bool {
        let Some((program, args)) = line.split_first() else {
            return false;
        };
        emit(
            Mark::Step,
            msg!(
                "watch.server.command",
                "{id}: {line}",
                id = self.id,
                line = line.join(" ")
            ),
            None,
        );
        let done = self.steps.run(program, args, &self.cwd, emit);
        if !done.ok {
            emit(
                Mark::Error,
                msg!(
                    "watch.server.command_failed",
                    "{id}: {program} が失敗した（{detail}）",
                    id = self.id,
                    program = program,
                    detail = done.detail.unwrap_or_default()
                ),
                None,
            );
        }
        done.ok
    }
}

impl Server for CommandServer {
    fn row(&self) -> WatchServerRow {
        WatchServerRow {
            server: self.id.clone(),
            state: self.state(),
            url: None,
            mode: Some("command".to_string()),
            owner: None,
            uptime_seconds: None,
            log_files: Vec::new(),
        }
    }

    fn start(&self, emit: &Emit) -> bool {
        if self.state() == ServerState::Up {
            emit(
                Mark::Info,
                msg!("watch.server.already_up", "{id} はすでに動いている", id = self.id),
                Some(Tone::Dim),
            );
            return true;
        }
        let ran = self.run(&self.commands.start, emit);
        self.forget();
        if !ran {
            return false;
        }
        let up = self.ask() == ServerState::Up;
        if up {
            emit(
                Mark::Step,
                msg!("watch.server.started", "{id} が起動した", id = self.id),
                Some(Tone::Ok),
            );
        } else {
            emit(
                Mark::Warn,
                msg!(
                    "watch.server.not_up_after_start",
                    "{id}: 起動のコマンドは成功したが、probe は動いていないと答えた",
                    id = self.id
                ),
                None,
            );
        }
        up
    }

    fn stop(&self, emit: &Emit) -> bool {
        let ran = self.run(&self.commands.stop, emit);
        self.forget();
        if ran {
            report_stopped(&self.id, emit);
        }
        ran
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::io::stream_command::StreamSteps;
    use crate::watch::io::stream_command::testing::collecting;
    use std::fs;

    fn sh(script: &str) -> Vec<String> {
        vec!["sh".to_string(), "-c".to_string(), script.to_string()]
    }

    /// A server whose "up" is the existence of a marker file: start creates it, stop removes it.
    fn marker_server(dir: &Path) -> CommandServer {
        let marker = dir.join("up");
        let marker = marker.display();
        CommandServer::new(
            "api",
            CommandSet {
                start: sh(&format!("touch {marker}")),
                stop: sh(&format!("rm -f {marker}")),
                probe: sh(&format!("test -e {marker}")),
            },
            dir,
            Arc::new(StreamSteps),
        )
    }

    #[test]
    fn start_and_stop_run_the_commands_and_the_probe_decides_the_state() {
        let dir = TempDir::new("watch-command-server-").expect("tempdir");
        let server = marker_server(&dir.path);
        let (emit, seen) = collecting();
        assert_eq!(server.row().state, ServerState::Down);
        assert!(server.start(&emit));
        assert!(dir.path.join("up").exists());
        assert_eq!(
            server.row().state,
            ServerState::Up,
            "the cache was dropped by the start"
        );
        // Starting a server that is up runs nothing.
        let before = seen.lock().unwrap().len();
        assert!(server.start(&emit));
        assert!(
            seen.lock().unwrap()[before..]
                .iter()
                .all(|(mark, _)| *mark == Mark::Info)
        );
        assert!(server.stop(&emit));
        assert!(!dir.path.join("up").exists());
        assert_eq!(server.row().state, ServerState::Down);
    }

    #[test]
    fn a_start_that_works_but_a_probe_that_says_down_is_a_warning_and_a_false() {
        let dir = TempDir::new("watch-command-server-").expect("tempdir");
        let server = CommandServer::new(
            "api",
            CommandSet {
                start: sh("true"),
                stop: sh("true"),
                probe: sh("false"),
            },
            &dir.path,
            Arc::new(StreamSteps),
        );
        let (emit, seen) = collecting();
        assert!(!server.start(&emit));
        assert!(seen.lock().unwrap().iter().any(|(mark, _)| *mark == Mark::Warn));
        // Failing examples: a start that fails, a stop that fails.
        let broken = CommandServer::new(
            "api",
            CommandSet {
                start: sh("exit 4"),
                stop: sh("exit 5"),
                probe: sh("false"),
            },
            &dir.path,
            Arc::new(StreamSteps),
        );
        assert!(!broken.start(&emit));
        assert!(!broken.stop(&emit));
        assert!(seen.lock().unwrap().iter().any(|(mark, _)| *mark == Mark::Error));
        let _ = fs::remove_dir_all(&dir.path);
    }

    #[test]
    fn the_probe_answer_is_kept_for_a_few_seconds() {
        let dir = TempDir::new("watch-command-server-").expect("tempdir");
        let server = marker_server(&dir.path);
        assert_eq!(server.row().state, ServerState::Down);
        fs::write(dir.path.join("up"), "").unwrap();
        assert_eq!(server.row().state, ServerState::Down, "cached: no second process");
        server.forget();
        assert_eq!(server.row().state, ServerState::Up);
    }
}
