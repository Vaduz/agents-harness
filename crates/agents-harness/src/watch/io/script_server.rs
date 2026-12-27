//! One npm script server held open, with its output on disk.
//!
//! Spawn a command, keep the handle, say whether it is still there, and stop it without leaving anything behind. It knows nothing about npm: what to run arrives as a program and arguments, which
//! is also what lets the test drive it with a line of `sh` instead of a framework.
//!
//! **Stopping means the whole tree.** `npm run dev` is the parent of the process that holds the port: signalling only the pid that was spawned leaves the grandchild listening, and the next start fails on an
//! address already in use. **Output is written as cleaned lines, not as raw chunks**: the access pane parses the log file, and a progress display redrawn with `\r` or wrapped in ANSI escapes does not parse.

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::msg;
use crate::process::background::Line;
use crate::process::{self};
use crate::watch::core::script_server::{ServerAddress, clean_output_line, parse_server_address};
use crate::watch::core::types::{
    clone::{ServerState, WatchServerRow},
    event::{Mark, Tone},
};
use crate::watch::io::mise_env;
use crate::watch::io::processes::PsReader;
use crate::watch::io::server::{Server, report_not_started};
use crate::watch::io::stop_tree::{report_not_running, signal_tree, stop_and_report};
use crate::watch::io::stream_command::Emit;

/// A command line: the program and its arguments.
pub type CommandLine = std::sync::Arc<dyn Fn() -> (String, Vec<String>) + Send + Sync>;

/// How long `start` waits for the child to announce an address before reporting it up anyway. A server that prints nothing is still a running server, and a dev server that has not finished compiling is not a failure either.
pub const READY_TIMEOUT: Duration = Duration::from_secs(20);

/// What a child server is made of.
#[derive(Clone)]
pub struct ChildSpec {
    /// The pane name and the target key.
    pub id: String,
    /// The command line to run, asked **each time it starts**: a pull that swaps one lockfile for another changes the package manager, and a start remembered from before would run the one the repository has just left.
    pub command: CommandLine,
    pub cwd: PathBuf,
    /// Where stdout and stderr are appended, absolute. The access pane reads this same file, so nothing about that pane has to know a child was spawned rather than found.
    pub log_file: PathBuf,
    /// What the panel's `mode` column shows.
    pub mode: Option<String>,
    /// Overridden only by the test, which must not wait twenty seconds to learn nothing.
    pub ready_timeout: Duration,
}

#[derive(Default)]
struct Inner {
    /// The pid of the child, while it is there.
    pid: Option<u32>,
    address: Option<ServerAddress>,
    started: Option<Instant>,
    /// Set while `stop` is running, so a close that we asked for is not reported as a crash.
    stopping: bool,
    /// Which start this is: a late end of an earlier child must not be taken for the end of the current one.
    generation: u64,
}

pub struct ChildServer {
    spec: ChildSpec,
    inner: Arc<Mutex<Inner>>,
    ps: Mutex<PsReader>,
}

fn locked(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ChildServer {
    pub fn new(spec: ChildSpec) -> ChildServer {
        ChildServer {
            spec,
            inner: Arc::new(Mutex::new(Inner::default())),
            ps: Mutex::new(PsReader::new()),
        }
    }

    fn alive(&self) -> bool {
        locked(&self.inner).pid.is_some()
    }

    /// Waits for the pump thread to clear the state, and clears it by hand if it never does.
    fn wait_released(&self) {
        // The pump thread is what reaps the child and clears the state, a moment after the child is gone (it drains the last lines first). Wait for it, so that a start right after this
        // sees a server that is down and not one that "is already running". If it never ends, let go of the child by hand: a late end of that generation is then ignored.
        let until = Instant::now() + Duration::from_secs(3);
        while self.alive() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
        {
            let mut state = locked(&self.inner);
            if state.pid.is_some() {
                state.generation += 1;
                state.pid = None;
                state.address = None;
                state.started = None;
            }
            state.stopping = false;
        }
    }

    fn ps(&self) -> MutexGuard<'_, PsReader> {
        self.ps.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A log that cannot be opened costs the pane its rows. It does not cost the server its start: the whole point of the flag is that the server runs.
    fn open_log(&self, emit: &Emit) -> Option<File> {
        let opened = (|| {
            if let Some(parent) = self.spec.log_file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.spec.log_file)
        })();
        match opened {
            Ok(file) => Some(file),
            Err(error) => {
                emit(
                    Mark::Warn,
                    msg!(
                        "watch.server.log_not_opened",
                        "{id}: {file} を開けなかった: {error}",
                        id = self.spec.id,
                        file = self.spec.log_file.display(),
                        error = error
                    ),
                    None,
                );
                None
            }
        }
    }
}

/// What the pump thread owns: the child and the lines it prints, where they are written, and how to report back to the server that started it.
struct Pump {
    id: String,
    streaming: process::background::Streaming,
    lines: Receiver<Line>,
    log: Option<File>,
    emit: Emit,
    inner: Arc<Mutex<Inner>>,
    generation: u64,
    ready: mpsc::Sender<bool>,
}

impl Pump {
    /// Writes one line to the log, and reports the **first** address found in the lines of this generation.
    fn take(&mut self, line: &Line) {
        let cleaned = clean_output_line(&line.text);
        if cleaned.trim().is_empty() {
            return;
        }
        if let Some(file) = self.log.as_mut() {
            let _ = writeln!(file, "{cleaned}");
        }
        // Only the **first** address is kept. A dev server reprints its banner on every recompile, and the event log would then repeat a line saying nothing new.
        let mut state = locked(&self.inner);
        if state.generation != self.generation || state.address.is_some() {
            return;
        }
        if let Some(found) = parse_server_address(&cleaned) {
            state.address = Some(found.clone());
            drop(state);
            (self.emit)(
                Mark::Step,
                msg!(
                    "watch.server.listening",
                    "{id} は {url} で待ち受けている",
                    id = self.id,
                    url = found.url
                ),
                None,
            );
            let _ = self.ready.send(true);
        }
    }

    /// Reads the child's lines until it ends: onto disk for the pane, and once for the address. Runs on a thread of its own, which is also what reaps the child.
    fn run(mut self) {
        let code = loop {
            if let Ok(line) = self.lines.recv_timeout(Duration::from_millis(50)) {
                self.take(&line);
            }
            if let Some(code) = self.streaming.try_wait() {
                // The reader threads are finished (try_wait waits for them): take what they sent last.
                while let Ok(line) = self.lines.try_recv() {
                    self.take(&line);
                }
                break code;
            }
        };
        // The child went away. **Said out loud when we did not ask for it**: a server that died on its own is exactly what a watcher exists to notice, and silence there is the failure. A close that belongs to a child
        // this object has already let go of is ignored.
        let mut state = locked(&self.inner);
        if state.generation == self.generation {
            let asked = state.stopping;
            state.stopping = false;
            state.pid = None;
            state.address = None;
            state.started = None;
            drop(state);
            if !asked {
                let id = &self.id;
                let why = match code {
                    Some(code) => msg!("watch.server.exited", "{id} が {code} で終わった", id = id, code = code),
                    None => msg!("watch.server.killed", "{id} が signal で終わった", id = id),
                };
                (self.emit)(Mark::Error, why, None);
            }
        }
        let _ = self.ready.send(false);
    }
}

impl Server for ChildServer {
    fn row(&self) -> WatchServerRow {
        let state = locked(&self.inner);
        let up = state.pid.is_some();
        WatchServerRow {
            server: self.spec.id.clone(),
            state: if up { ServerState::Up } else { ServerState::Down },
            url: state.address.as_ref().map(|address| address.url.clone()),
            mode: self.spec.mode.clone(),
            owner: state.pid.filter(|_| up).map(|pid| format!("pid {pid}")),
            uptime_seconds: state.started.filter(|_| up).map(|started| started.elapsed().as_secs()),
            // **Kept when the server is down**, unlike an adapter that discovers its logs from a running process: the tail of the log is where the reason it is down is written.
            log_files: vec![self.spec.log_file.display().to_string()],
        }
    }

    /// Spawns, and returns once there is an answer: an address printed, an exit, or the timeout. It resolves on the **address** rather than on the spawn, because a caller restarting a server wants the next event
    /// to be true. It never panics: a command that is not installed is an ordinary mistake and belongs in the event log, not in a stack trace.
    fn start(&self, emit: &Emit) -> bool {
        if self.alive() {
            emit(
                Mark::Info,
                msg!(
                    "watch.server.already_running",
                    "{id} はすでに動いている",
                    id = self.spec.id
                ),
                Some(Tone::Dim),
            );
            return true;
        }
        let log = self.open_log(emit);
        let (program, args) = (self.spec.command)();
        emit(
            Mark::Step,
            msg!(
                "watch.server.spawn",
                "{id}: {program} {args}",
                id = self.spec.id,
                program = program,
                args = args.join(" ")
            ),
            None,
        );
        let (sender, lines) = mpsc::channel::<Line>();
        let mut command = Command::new(&program);
        command.args(&args).current_dir(&self.spec.cwd);
        mise_env::apply(&mut command, &self.spec.cwd, emit);
        let streaming = match process::background::stream(&mut command, sender) {
            Ok(streaming) => streaming,
            Err(error) => {
                report_not_started(&self.spec.id, error, emit);
                return false;
            }
        };
        let (ready_sender, ready) = mpsc::channel::<bool>();
        let generation = {
            let mut state = locked(&self.inner);
            state.generation += 1;
            state.pid = Some(streaming.pid());
            state.address = None;
            state.started = Some(Instant::now());
            state.stopping = false;
            state.generation
        };
        let (id, emit_for_pump, inner) = (self.spec.id.clone(), Arc::clone(emit), Arc::clone(&self.inner));
        let spawned = thread::Builder::new()
            .name(format!("watch-server-{}", self.spec.id))
            .spawn(move || {
                Pump {
                    id,
                    streaming,
                    lines,
                    log,
                    emit: emit_for_pump,
                    inner,
                    generation,
                    ready: ready_sender,
                }
                .run();
            });
        if spawned.is_err() {
            return false;
        }
        match ready.recv_timeout(self.spec.ready_timeout) {
            Ok(up) => up,
            Err(_) => self.alive(),
        }
    }

    /// Stops the child **and everything under it**, and says whether the port was actually given up. A process left behind is named, because it goes on holding what it holds.
    fn stop(&self, emit: &Emit) -> bool {
        let pid = {
            let mut state = locked(&self.inner);
            if let Some(pid) = state.pid {
                state.stopping = true;
                pid
            } else {
                drop(state);
                report_not_running(&self.spec.id, emit);
                return true;
            }
        };
        stop_and_report(&self.spec.id, pid, emit, &mut self.ps(), || self.wait_released())
    }

    /// Signals the tree without waiting for it. Without this a piped dev server outlives the watcher and goes on holding its port, and the next run cannot start the server it was asked to start.
    fn leave(&self) {
        let pid = locked(&self.inner).pid;
        if let Some(pid) = pid {
            signal_tree(&self.spec.id, pid, libc::SIGTERM, &mut self.ps());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::io::stream_command::testing::collecting;

    fn shell(script: &str) -> CommandLine {
        let script = script.to_string();
        Arc::new(move || ("sh".to_string(), vec!["-c".to_string(), script.clone()]))
    }

    fn spec(dir: &TempDir, script: &str, ready: Duration) -> ChildSpec {
        ChildSpec {
            id: "dev".to_string(),
            command: shell(script),
            cwd: dir.path.clone(),
            log_file: dir.path.join("log/dev.txt"),
            mode: Some("npm".to_string()),
            ready_timeout: ready,
        }
    }

    #[test]
    fn a_server_that_prints_its_address_is_up_and_its_log_holds_cleaned_lines() {
        let dir = TempDir::new("watch-script-server-").expect("tempdir");
        let server = ChildServer::new(spec(
            &dir,
            "printf '\\033[32m- Local:   http://localhost:4321\\033[0m\\n'; printf ' GET /a 200 in 5ms\\n'; sleep 600",
            Duration::from_secs(10),
        ));
        let (emit, seen) = collecting();
        assert_eq!(server.row().state, ServerState::Down);
        assert!(server.start(&emit));
        let row = server.row();
        assert_eq!(row.state, ServerState::Up);
        assert_eq!(row.url.as_deref(), Some("http://localhost:4321"));
        assert!(row.owner.as_deref().unwrap_or("").starts_with("pid "));
        assert_eq!(row.log_files, [dir.path.join("log/dev.txt").display().to_string()]);
        assert!(
            seen.lock()
                .unwrap()
                .iter()
                .any(|(_, text)| text.contains("http://localhost:4321"))
        );
        // Starting a server that is up only says so.
        assert!(server.start(&emit));
        assert!(server.stop(&emit));
        assert_eq!(server.row().state, ServerState::Down);
        // The log keeps the lines cleaned (no escape), and the row still names the log of a server that is down.
        let log = fs::read_to_string(dir.path.join("log/dev.txt")).unwrap();
        assert!(
            log.contains("- Local:   http://localhost:4321\n") && log.contains(" GET /a 200 in 5ms\n"),
            "{log:?}"
        );
        assert!(!log.contains('\x1b'));
        assert_eq!(server.row().log_files.len(), 1);
    }

    #[test]
    fn a_server_starts_in_the_environment_mise_resolves_when_there_is_a_mise() {
        let dir = TempDir::new("watch-script-server-").expect("tempdir");
        let mise = crate::mise_env::fake_mise(&dir.path);
        let script = "echo \"var=[$MISE_TEST_VAR]\"; sleep 600";
        let read_log = |server: &ChildServer| {
            let until = Instant::now() + crate::test_support::EVENT_LIMIT;
            let mut log = String::new();
            while !log.contains("var=") && Instant::now() < until {
                thread::sleep(Duration::from_millis(20));
                log = fs::read_to_string(dir.path.join("log/dev.txt")).unwrap_or_default();
            }
            let (emit, _seen) = collecting();
            server.stop(&emit);
            log
        };
        // Failing example: without a mise the variable is not there.
        let server = ChildServer::new(spec(&dir, script, Duration::from_millis(300)));
        let (emit, _seen) = collecting();
        server.start(&emit);
        assert!(read_log(&server).contains("var=[]"));
        // Passing example: with a mise on PATH, the restarted server has what it resolved.
        let server = ChildServer::new(spec(&dir, script, Duration::from_millis(300)));
        crate::mise_env::with_mise(&mise, || server.start(&emit));
        assert!(read_log(&server).contains("var=[resolved-by-mise]"));
    }

    #[test]
    fn a_server_that_exits_by_itself_is_said_and_a_stop_we_asked_for_is_not_a_crash() {
        let dir = TempDir::new("watch-script-server-").expect("tempdir");
        let server = ChildServer::new(spec(
            &dir,
            "echo 'address already in use' >&2; exit 3",
            Duration::from_secs(10),
        ));
        let (emit, seen) = collecting();
        assert!(!server.start(&emit), "it ended before any address");
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        while server.alive() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(server.row().state, ServerState::Down);
        let errors: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(mark, _)| *mark == Mark::Error)
            .map(|(_, text)| text.clone())
            .collect();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains('3'), "{errors:?}");
        // Passing example: the stop we ask for ends the child with no error row.
        let (emit, seen) = collecting();
        let quiet = ChildServer::new(spec(&dir, "sleep 600", Duration::from_millis(200)));
        assert!(
            quiet.start(&emit),
            "no address in the time limit still counts as running"
        );
        assert!(quiet.stop(&emit));
        thread::sleep(Duration::from_millis(100));
        assert!(!seen.lock().unwrap().iter().any(|(mark, _)| *mark == Mark::Error));
    }

    #[test]
    fn stopping_takes_the_whole_tree_and_a_missing_command_is_a_row_not_a_panic() {
        let dir = TempDir::new("watch-script-server-").expect("tempdir");
        let marker = dir.path.join("grandchild.pid");
        // The shell starts a grandchild (a sleep in a subshell) and records its pid: both must be gone after the stop.
        let script = format!("(sleep 600 & echo $! > {}; wait) & wait", marker.display());
        let server = ChildServer::new(spec(&dir, &script, Duration::from_millis(500)));
        let (emit, _seen) = collecting();
        assert!(server.start(&emit));
        // The shell creates the file before it writes the pid into it, so the file existing does not mean the pid is there: wait until its content parses as a pid.
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        let grandchild: u32 = loop {
            let read = fs::read_to_string(&marker).unwrap_or_default();
            if let Ok(pid) = read.trim().parse() {
                break pid;
            }
            assert!(
                Instant::now() < until,
                "the shell did not write a pid to {marker:?}: {read:?}"
            );
            thread::sleep(Duration::from_millis(20));
        };
        assert!(crate::watch::io::processes::is_alive(grandchild));
        assert!(server.stop(&emit));
        assert!(
            !crate::watch::io::processes::is_alive(grandchild),
            "the grandchild kept the port"
        );
        let missing = ChildServer::new(ChildSpec {
            command: Arc::new(|| ("no-such-program-here".to_string(), Vec::new())),
            ..spec(&dir, "", Duration::from_secs(1))
        });
        let (emit, seen) = collecting();
        assert!(!missing.start(&emit));
        assert!(seen.lock().unwrap().iter().any(|(mark, _)| *mark == Mark::Error));
    }
}
