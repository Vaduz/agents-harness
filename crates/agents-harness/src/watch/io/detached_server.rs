//! A server that outlives the watch.
//!
//! The ordinary child (`crates/agents-harness/src/watch/io/script_server.rs`) is stopped when the watcher exits, which is right for a dev server nobody wants left behind. A production server is the other case: closing the dashboard should not take the site
//! down. So this one is spawned into **its own session** with its output going straight to a file rather than through a pipe (a pipe dies with the parent), by the runner's "detach" form.
//!
//! What replaces the child handle is a note on disk (`crates/agents-harness/src/watch/io/pid_file.rs`). The next watch reads it and **adopts** the process it names, rather than starting a second one onto a port that is already taken.
//!
//! **Adoption has to be sure, not hopeful.** A pid alone proves nothing: pids are reused, and signalling the wrong one means killing a stranger's process. See `is_ours` for what is checked.
//!
//! **A process the watch did not start is shown, never adopted.** When the note names nothing of ours but the port this server printed into its own log is held, by a process of this user whose working directory is this repository, the row says
//! `up` with the owner marked as outside the watch (`unmanaged`). That is a reading for the display only: such a process is never signalled, stopped or written into the note, because nothing proves it is the process a stop would mean.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::clock::now_ms;
use crate::msg;
use crate::process;
use crate::watch::core::script_server::{ServerAddress, parse_server_address, split_output_lines};
use crate::watch::core::types::{
    clone::{ServerState, WatchServerRow},
    event::{Mark, Tone},
};
use crate::watch::io::file_window::read_tail;
use crate::watch::io::listeners::{listening_socket_inodes, pids_holding, still_holds};
use crate::watch::io::mise_env;
use crate::watch::io::pid_file::{self, PidFile};
use crate::watch::io::processes::{PsReader, is_signalable, proc_cwd, proc_start_ticks};
use crate::watch::io::server::{Server, report_not_started};
use crate::watch::io::stop_tree::{report_not_running, stop_and_report};
use crate::watch::io::stream_command::Emit;

/// A command line: the program and its arguments.
pub type CommandLine = std::sync::Arc<dyn Fn() -> (String, Vec<String>) + Send + Sync>;

/// How much of the log is read looking for the address the server printed. A startup banner is at the top of a log that grows all day, so this reads the **tail** and accepts that a server which has since printed 64 KiB of requests
/// shows no URL: better than reading a log whole once a second.
const ADDRESS_TAIL_BYTES: u64 = 64 * 1024;
/// How long `start` waits before believing a detached server is up. Long enough for the common failure, a port already in use, to have happened, short enough not to be felt.
pub const SETTLE: Duration = Duration::from_millis(1_500);

#[derive(Clone)]
pub struct DetachedSpec {
    pub id: String,
    /// The command line to run, asked **each time it starts**: a pull that swaps one lockfile for another changes the package manager, and a start remembered from before would run the one the repository has just left.
    pub command: CommandLine,
    pub cwd: PathBuf,
    /// Where stdout and stderr are appended, absolute.
    pub log_file: PathBuf,
    /// Where the pid files live, absolute. Normally the log directory.
    pub log_dir: PathBuf,
    /// The npm script name, recorded in the pid file and matched against the command line.
    pub script: String,
    pub mode: Option<String>,
    /// Overridden only by the test.
    pub settle: Duration,
}

pub struct DetachedServer {
    spec: DetachedSpec,
    note: PathBuf,
    ps: Mutex<PsReader>,
    seen: Mutex<SeenAddress>,
}

/// How much of the log is read, once, when the tail shows no address: a server started outside the watch printed its banner long ago.
const WIDE_ADDRESS_BYTES: u64 = 4 * 1024 * 1024;
/// How often the wide read is repeated while it finds nothing.
const WIDE_RETRY: Duration = Duration::from_secs(30);

/// What is remembered between readings, so that the once-a-second row costs next to nothing: the address read from the log, when the wide read was last tried, and who held the port.
#[derive(Default)]
struct SeenAddress {
    address: Option<ServerAddress>,
    wide_read_at: Option<Instant>,
    holder: Option<Holder>,
}

/// The answer of the last walk of `/proc` for the listening sockets it was asked about. Same sockets, same answer: the walk is repeated only when the sockets change or the process found stops holding them.
struct Holder {
    inodes: Vec<u64>,
    pid: Option<u32>,
}

/// The process outside the watch that holds this server's port.
struct Unmanaged {
    pid: u32,
    url: Option<String>,
}

/// Whether the process a note names is **the one that note was written about**. Every check that is available has to agree:
///
/// - it is alive **and ours**: `is_signalable`, not `is_alive`. A process we may not signal is not one we started, whatever it is;
/// - on Linux its `starttime` is the one recorded. That field changes when a pid is reused, so this is the check that closes the hole outright. Off Linux it cannot be read at all;
/// - its command line still names the script. On Linux the start time has settled the question and `ps` is not asked (a spawn a second, for nothing). Off it, this is the only opinion there is, which is why it is a plain
///   substring rather than an exact shape: `bun run dev` and `npm run dev` and a path ending in the script's own name all have to pass.
fn is_ours(note: &PidFile, ps: &mut PsReader) -> bool {
    if !is_signalable(note.pid) {
        return false;
    }
    if let Some(ticks) = &note.start_ticks {
        return proc_start_ticks(note.pid).as_ref() == Some(ticks);
    }
    let snapshot = ps.snapshot();
    // An unreadable `ps` leaves the liveness check standing rather than rejecting everything: on a machine where `ps` fails, no detached server could ever be adopted again.
    match snapshot.procs.iter().find(|proc| proc.pid == note.pid) {
        None => true,
        Some(proc) => proc.command.contains(&note.script),
    }
}

impl DetachedServer {
    pub fn new(spec: DetachedSpec) -> DetachedServer {
        let note = pid_file::path_for(&spec.log_dir, &spec.id);
        DetachedServer {
            spec,
            note,
            ps: Mutex::new(PsReader::new()),
            seen: Mutex::new(SeenAddress::default()),
        }
    }

    fn ps(&self) -> MutexGuard<'_, PsReader> {
        self.ps.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The note on disk, but **only if the process it names is still ours**. A note that has gone stale is removed as it is read: leaving it would make every later probe do this work again and report a server that is not there.
    fn live(&self) -> Option<PidFile> {
        let note = pid_file::read(&self.note)?;
        if is_ours(&note, &mut self.ps()) {
            Some(note)
        } else {
            pid_file::remove(&self.note);
            None
        }
    }

    /// The address the server printed into its own log, or None. Read from the **file**, not from a stream: there is no stream. The process may have been started by a watch that ended days ago, and the log is the only thing that remembers.
    fn address(&self) -> Option<ServerAddress> {
        split_output_lines(&read_tail(Path::new(&self.spec.log_file), ADDRESS_TAIL_BYTES))
            .iter()
            .rev()
            .find_map(|line| parse_server_address(line))
    }
}

impl DetachedServer {
    /// The address this server printed: the tail of the log first, and where that shows none, a wider read at most once per `WIDE_RETRY`. What is read is remembered.
    fn known_address(&self) -> Option<ServerAddress> {
        if let Some(address) = self.address() {
            self.seen.lock().unwrap_or_else(PoisonError::into_inner).address = Some(address.clone());
            return Some(address);
        }
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.address.is_none() && seen.wide_read_at.is_none_or(|at| at.elapsed() >= WIDE_RETRY) {
            seen.wide_read_at = Some(Instant::now());
            seen.address = split_output_lines(&read_tail(Path::new(&self.spec.log_file), WIDE_ADDRESS_BYTES))
                .iter()
                .rev()
                .find_map(|line| parse_server_address(line));
        }
        seen.address.clone()
    }

    /// The process outside the watch that serves this repository on this server's port, or None. **All of these have to hold**:
    ///
    /// - the port is one this server printed into its own log (the log is the only record of where it listens);
    /// - a process of this user holds that port for listening (another user's process cannot be matched and is not found);
    /// - its working directory is this repository's, so a stranger's server on the same port number is not taken for ours.
    ///
    /// Read for the display only: it is not a note and is not signalled (see the top of this file). The row is read once a second, so the walk of `/proc` is not repeated while the listening sockets are the same
    /// and the process found still holds them; only the two small tables of sockets are read each time.
    fn unmanaged(&self) -> Option<Unmanaged> {
        let address = self.known_address()?;
        let port = address.port?;
        let inodes = listening_socket_inodes(port);
        let root = fs_canonical(&self.spec.cwd);
        let ours = |pid: u32| is_signalable(pid) && proc_cwd(pid).is_some_and(|cwd| fs_canonical(&cwd) == root);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let pid = match seen.holder.as_ref().filter(|holder| holder.inodes == inodes) {
            Some(Holder { pid: None, .. }) => None,
            Some(Holder { pid: Some(pid), .. }) if ours(*pid) && still_holds(*pid, &inodes) => Some(*pid),
            _ => {
                let pid = pids_holding(&inodes).into_iter().find(|pid| ours(*pid));
                seen.holder = Some(Holder { inodes, pid });
                pid
            }
        };
        Some(Unmanaged {
            pid: pid?,
            url: Some(address.url),
        })
    }
}

fn fs_canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

impl Server for DetachedServer {
    fn row(&self) -> WatchServerRow {
        let note = self.live();
        let outside = if note.is_none() { self.unmanaged() } else { None };
        WatchServerRow {
            server: self.spec.id.clone(),
            state: if note.is_some() || outside.is_some() {
                ServerState::Up
            } else {
                ServerState::Down
            },
            url: match (&note, &outside) {
                (Some(_), _) => self.address().map(|address| address.url),
                (None, Some(outside)) => outside.url.clone(),
                (None, None) => None,
            },
            mode: self.spec.mode.clone(),
            owner: note.as_ref().map(|note| format!("pid {}", note.pid)).or_else(|| {
                outside.as_ref().map(|outside| {
                    msg!(
                        "watch.server.owner_unmanaged",
                        "pid {pid}（watch の管理外）",
                        pid = outside.pid
                    )
                })
            }),
            uptime_seconds: note
                .as_ref()
                .filter(|note| note.started_at_ms != 0)
                .map(|note| u64::try_from((now_ms() - note.started_at_ms) / 1_000).unwrap_or(0)),
            // Kept when the server is down: the tail of the log is where the reason it is down is.
            log_files: vec![self.spec.log_file.display().to_string()],
        }
    }

    /// Starts it, unless something of ours is already running, which after a restart of the watch is the ordinary case and is why this says so rather than starting a second one.
    fn start(&self, emit: &Emit) -> bool {
        if let Some(note) = self.live() {
            emit(
                Mark::Info,
                msg!(
                    "watch.server.adopted",
                    "{id} はすでに detached で動いている（pid {pid}）。この watch が引き継いだ",
                    id = self.spec.id,
                    pid = note.pid
                ),
                None,
            );
            // An adopted server keeps the environment of the watch that started it; only a start resolves the mise settings again.
            if crate::mise_env::in_use() {
                emit(
                    Mark::Info,
                    msg!(
                        "watch.server.adopted_environment",
                        "  環境は、起動した watch のもの。restart すると、いまの mise の設定から解決し直す"
                    ),
                    Some(Tone::Dim),
                );
            }
            return true;
        }
        let (program, args) = (self.spec.command)();
        emit(
            Mark::Step,
            msg!(
                "watch.server.spawn_detached",
                "{id}: {program} {args}（detached）",
                id = self.spec.id,
                program = program,
                args = args.join(" ")
            ),
            None,
        );
        let mut command = Command::new(&program);
        command.args(&args).current_dir(&self.spec.cwd);
        mise_env::apply(&mut command, &self.spec.cwd, emit);
        // Unlike an ordinary child, the log is not optional here: it is where the address comes from, and without it an adopted server could never show a URL again.
        let pid = match process::background::spawn_detached(&mut command, &self.spec.log_file) {
            Ok(pid) => pid,
            Err(error) => {
                report_not_started(&self.spec.id, error, emit);
                return false;
            }
        };
        pid_file::write(
            &self.note,
            &PidFile {
                pid,
                script: self.spec.script.clone(),
                started_at_ms: now_ms(),
                start_ticks: proc_start_ticks(pid),
            },
        );
        emit(
            Mark::Step,
            msg!(
                "watch.server.started_detached",
                "{id} を detached で起動した（pid {pid}）。この watch より長生きする",
                id = self.spec.id,
                pid = pid
            ),
            None,
        );
        // **Wait long enough to see it fail.** Unlike an ordinary child there is no handle to hear an exit on, so without this a server that died on a taken port would be reported started, and the row would quietly turn `down` a second later with nothing said.
        thread::sleep(self.spec.settle);
        if self.live().is_some() {
            return true;
        }
        emit(
            Mark::Error,
            msg!(
                "watch.server.exited_right_away",
                "{id} は起動した直後に終わった。{file} を見ること",
                id = self.spec.id,
                file = self.spec.log_file.display()
            ),
            None,
        );
        false
    }

    /// Stops it **and everything under it**, then takes the note away.
    fn stop(&self, emit: &Emit) -> bool {
        let Some(note) = self.live() else {
            pid_file::remove(&self.note);
            match self.unmanaged() {
                // Not ours to stop: nothing proves this is the process the stop would mean, so it is said and left running.
                Some(outside) => emit(
                    Mark::Warn,
                    msg!(
                        "watch.server.stop_unmanaged",
                        "{id} は watch の管理外のプロセス（pid {pid}）が動かしている。watch は停止しない",
                        id = self.spec.id,
                        pid = outside.pid
                    ),
                    None,
                ),
                None => report_not_running(&self.spec.id, emit),
            }
            return true;
        };
        stop_and_report(&self.spec.id, note.pid, emit, &mut self.ps(), || {
            pid_file::remove(&self.note);
        })
    }

    // `leave` is the default and does nothing: stopping it when the watch exits is not what a detached server is for.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::io::stream_command::testing::collecting;
    use std::fs;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::sync::Arc;

    fn spec(dir: &TempDir, script_body: &str) -> DetachedSpec {
        DetachedSpec {
            id: "web".to_string(),
            // `$0` is the name the shell is given, which carries the npm-script-like name the note is checked against off Linux.
            command: {
                let body = script_body.to_string();
                Arc::new(move || {
                    (
                        "sh".to_string(),
                        vec!["-c".to_string(), body.clone(), "start".to_string()],
                    )
                })
            },
            cwd: dir.path.clone(),
            log_file: dir.path.join("web.txt"),
            log_dir: dir.path.clone(),
            script: "start".to_string(),
            mode: Some("npm detached".to_string()),
            settle: Duration::from_millis(300),
        }
    }

    /// Stops the stand-in a test started, with what it started, also when an assertion fails. A detached server has a session of its own, so its pid names its group, and the group is signalled even after the leader has
    /// gone: that reaches the `sleep` of a shell that was ended alone.
    struct StandIn(i32);

    impl Drop for StandIn {
        fn drop(&mut self) {
            // SAFETY: killpg takes no memory.
            unsafe { libc::killpg(self.0, libc::SIGKILL) };
        }
    }

    /// The guard of the server that `server` has just started.
    fn stand_in(server: &DetachedServer) -> StandIn {
        let owner = server.row().owner.expect("owner");
        StandIn(owner.trim_start_matches("pid ").parse().expect("pid"))
    }

    #[test]
    fn a_detached_server_is_adopted_by_a_new_object_and_stopped_with_its_note_removed() {
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        let body = "echo '- Local: http://localhost:7777'; sleep 600";
        let first = DetachedServer::new(spec(&dir, body));
        let (emit, seen) = collecting();
        assert_eq!(first.row().state, ServerState::Down);
        assert!(first.start(&emit));
        let _stand_in = stand_in(&first);
        let row = first.row();
        assert_eq!(row.state, ServerState::Up);
        let pid: u32 = row
            .owner
            .as_deref()
            .unwrap()
            .trim_start_matches("pid ")
            .parse()
            .unwrap();
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        let mut url = first.row().url;
        while url.is_none() && std::time::Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
            url = first.row().url;
        }
        assert_eq!(
            url.as_deref(),
            Some("http://localhost:7777"),
            "the address is read from the log's tail"
        );
        // A new object (the next watch) adopts it instead of starting a second one.
        let next = DetachedServer::new(spec(&dir, body));
        assert_eq!(next.row().state, ServerState::Up);
        let (emit2, seen2) = collecting();
        assert!(next.start(&emit2));
        assert!(
            seen2.lock().unwrap().iter().all(|(mark, _)| *mark == Mark::Info),
            "adoption starts nothing"
        );
        assert_eq!(next.row().owner, row.owner);
        assert!(next.stop(&emit2));
        assert!(!crate::watch::io::processes::is_alive(pid));
        assert_eq!(next.row().state, ServerState::Down);
        assert!(!dir.path.join("servers/web.pid").exists());
        assert!(!seen.lock().unwrap().iter().any(|(mark, _)| *mark == Mark::Error));
    }

    // A port on loopback that no other test of this process can get, however many times it listens and lets go. A guard socket is bound to it and held until the test
    // ends, and never listens, so the reading of the row does not see it. `listen` binds a second socket to the same number, which is the listener the reading sees,
    // and `let_go` closes only that one. (A port that was bound and dropped is free for any other test to bind, and the kernel hands out a number just freed again;
    // a listener of another test on it reads as `Up`. Both sockets carry `SO_REUSEPORT`, which is what lets two of them share the number; a socket without it cannot.)
    struct OutsidePort {
        _guard: OwnedFd,
        port: u16,
        listener: std::cell::RefCell<Option<OwnedFd>>,
    }

    /// A TCP socket on loopback with `SO_REUSEPORT`, bound to `port` (0: any free number), and the number it got.
    fn bound_socket(port: u16) -> (OwnedFd, u16) {
        // SAFETY: socket returns a new fd that only this place owns. Close-on-exec is set so that a child process started by another test does not keep the fd past its exec; until then it holds a copy (see `let_go`).
        //
        // macOS has no `SOCK_CLOEXEC`, so there the flag is set right after.
        #[cfg(target_os = "linux")]
        let raw = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
        #[cfg(not(target_os = "linux"))]
        let raw = {
            // SAFETY: socket returns a new fd, and fcntl changes only the flags of that fd.
            let raw = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
            assert!(raw >= 0, "socket");
            assert_eq!(unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) }, 0);
            raw
        };
        assert!(raw >= 0, "socket");
        // SAFETY: raw is the fd obtained above, which nothing owns yet.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let on: libc::c_int = 1;
        // SAFETY: sockaddr_in is a C struct for which all-zero bits are valid.
        let mut addr: libc::sockaddr_in = unsafe { std::mem::zeroed() };
        addr.sin_family = libc::AF_INET as libc::sa_family_t;
        addr.sin_port = port.to_be();
        addr.sin_addr.s_addr = u32::from_ne_bytes([127, 0, 0, 1]);
        let len = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
        // SAFETY: setsockopt, bind and getsockname read and write only the on, addr and len that are passed.
        let (reuse, bound, named) = unsafe {
            let reuse = libc::setsockopt(
                raw,
                libc::SOL_SOCKET,
                libc::SO_REUSEPORT,
                (&raw const on).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
            let bound = libc::bind(raw, (&raw const addr).cast(), len);
            let mut got = len;
            let named = libc::getsockname(raw, (&raw mut addr).cast(), &raw mut got);
            (reuse, bound, named)
        };
        assert!(reuse == 0 && bound == 0 && named == 0, "bind 127.0.0.1:{port}");
        (fd, u16::from_be(addr.sin_port))
    }

    impl OutsidePort {
        /// Takes a number and does not listen: nothing answers on it, and no other test gets it.
        fn reserve() -> OutsidePort {
            let (guard, port) = bound_socket(0);
            OutsidePort {
                _guard: guard,
                port,
                listener: std::cell::RefCell::new(None),
            }
        }

        fn listen(&self) {
            let (fd, _) = bound_socket(self.port);
            // SAFETY: listen changes only the state of the fd passed to it.
            assert_eq!(unsafe { libc::listen(fd.as_raw_fd(), 16) }, 0, "listen");
            *self.listener.borrow_mut() = Some(fd);
        }

        /// Ends the listening itself and then closes. A close alone leaves the port listening as long as another descriptor of the socket is open: a child that
        /// another test thread has just forked holds a copy until its exec (close-on-exec acts there, not at the fork).
        fn let_go(&self) {
            if let Some(fd) = self.listener.borrow_mut().take() {
                // SAFETY: shutdown changes only the state of the socket of the fd passed to it. macOS may answer ENOTCONN; the close still follows.
                unsafe { libc::shutdown(fd.as_raw_fd(), libc::SHUT_RDWR) };
            }
        }
    }

    // A listener held by this very test process stands for a server started outside the watch (same user, same working directory).
    fn outside_listener() -> OutsidePort {
        let outside = OutsidePort::reserve();
        outside.listen();
        outside
    }

    fn outside_spec(dir: &TempDir, cwd: &Path) -> DetachedSpec {
        let mut outside = spec(dir, "sleep 600");
        outside.cwd = cwd.to_path_buf();
        outside
    }

    #[test]
    fn a_server_started_outside_the_watch_is_shown_up_with_its_owner_marked_and_is_never_stopped() {
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        let outside = outside_listener();
        let port = outside.port;
        fs::write(dir.path.join("web.txt"), format!("- Local: http://localhost:{port}\n")).unwrap();
        let cwd = std::env::current_dir().unwrap();
        let server = DetachedServer::new(outside_spec(&dir, &cwd));
        let row = server.row();
        assert_eq!(row.state, ServerState::Up);
        assert_eq!(row.url.as_deref(), Some(format!("http://localhost:{port}").as_str()));
        let owner = row.owner.expect("owner");
        assert!(
            owner.contains(&std::process::id().to_string()) && owner.contains("管理外"),
            "{owner}"
        );
        // Nothing is written for it, and stopping says it is not the watch's to stop.
        assert!(!dir.path.join("servers/web.pid").exists());
        let (emit, seen) = collecting();
        assert!(server.stop(&emit));
        assert!(seen.lock().unwrap().iter().any(|(mark, _)| *mark == Mark::Warn));
        assert!(crate::watch::io::processes::is_alive(std::process::id()));
    }

    #[test]
    fn the_address_of_a_server_started_outside_the_watch_is_read_past_the_tail_and_remembered() {
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        let outside = outside_listener();
        let port = outside.port;
        let log = dir.path.join("web.txt");
        // The banner is followed by more than the tail holds.
        let mut body = format!("- Local: http://localhost:{port}\n");
        body.push_str(&" GET / 200 in 1ms\n".repeat(8_000));
        fs::write(&log, body).unwrap();
        let cwd = std::env::current_dir().unwrap();
        let server = DetachedServer::new(outside_spec(&dir, &cwd));
        assert_eq!(server.row().state, ServerState::Up);
        // Remembered: the log can go and the row still says where it is.
        fs::remove_file(&log).unwrap();
        let row = server.row();
        assert_eq!(row.state, ServerState::Up);
        assert_eq!(row.url.as_deref(), Some(format!("http://localhost:{port}").as_str()));
    }

    #[test]
    fn an_outside_restart_shows_as_events_only_where_the_state_was_seen_to_change() {
        use crate::watch::core::watch_events::{LocalSnapshot, diff_local_snapshot};
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        // A port that is free now: the watch's server will print it, and the outside server takes it over later.
        let outside = OutsidePort::reserve();
        let port = outside.port;
        let cwd = std::env::current_dir().unwrap();
        let mut watched = spec(&dir, &format!("echo '- Local: http://localhost:{port}'; sleep 600"));
        watched.cwd = cwd;
        let server = DetachedServer::new(watched);
        let (emit, _seen) = collecting();
        assert!(server.start(&emit));
        let _stand_in = stand_in(&server);
        let before = server.row();
        assert_eq!(before.state, ServerState::Up);
        let owner_before = before.owner.clone().expect("owner");
        let pid: i32 = owner_before.trim_start_matches("pid ").parse().unwrap();
        // The outside restart: the watch's process goes, and another takes the port.
        crate::watch::io::processes::send_signal(pid.try_into().unwrap(), crate::watch::io::processes::SIGTERM);
        assert!(crate::watch::io::processes::wait_gone(
            pid.try_into().unwrap(),
            crate::test_support::EVENT_LIMIT
        ));
        let gap = server.row();
        assert_eq!(gap.state, ServerState::Down, "nothing holds the port in between");
        outside.listen();
        let after = server.row();
        assert_eq!(after.state, ServerState::Up);
        assert!(after.owner.as_deref().unwrap().contains("管理外"));
        let events = |prev: &WatchServerRow, next: &WatchServerRow| {
            diff_local_snapshot(
                Some(LocalSnapshot {
                    servers: std::slice::from_ref(prev),
                    sessions: &[],
                }),
                LocalSnapshot {
                    servers: std::slice::from_ref(next),
                    sessions: &[],
                },
                10,
            )
        };
        // With a reading in the gap, the log says down and then up.
        let down = events(&before, &gap);
        let up = events(&gap, &after);
        assert_eq!(
            (down.len(), down[0].mark, up.len(), up[0].mark),
            (1, Mark::Warn, 1, Mark::Session)
        );
        // Without one, both readings are `up`: nothing is said, though the owner changed. That is the intended reading: the state did not change, and the owner column shows the difference.
        assert!(events(&before, &after).is_empty());
    }

    #[test]
    fn a_server_stops_showing_as_up_when_the_outside_process_lets_go_of_the_port() {
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        let outside = outside_listener();
        let port = outside.port;
        fs::write(dir.path.join("web.txt"), format!("- Local: http://localhost:{port}\n")).unwrap();
        let server = DetachedServer::new(outside_spec(&dir, &std::env::current_dir().unwrap()));
        assert_eq!(server.row().state, ServerState::Up);
        assert_eq!(
            server.row().state,
            ServerState::Up,
            "the second reading is answered from what is remembered"
        );
        outside.let_go();
        assert_eq!(server.row().state, ServerState::Down);
    }

    #[test]
    fn something_that_is_not_this_servers_process_is_not_taken_for_it() {
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        let cwd = std::env::current_dir().unwrap();
        let outside = outside_listener();
        let port = outside.port;
        // The log names a port that nothing listens on.
        let free = OutsidePort::reserve();
        let free_port = free.port;
        fs::write(
            dir.path.join("web.txt"),
            format!("- Local: http://localhost:{free_port}\n"),
        )
        .unwrap();
        assert_eq!(
            DetachedServer::new(outside_spec(&dir, &cwd)).row().state,
            ServerState::Down
        );
        // The port is held, but by a process working somewhere else.
        fs::write(dir.path.join("web.txt"), format!("- Local: http://localhost:{port}\n")).unwrap();
        let elsewhere = TempDir::new("watch-detached-elsewhere-").expect("tempdir");
        let stranger = DetachedServer::new(outside_spec(&dir, &elsewhere.path));
        assert_eq!(stranger.row().state, ServerState::Down);
        assert_eq!(
            stranger.row().state,
            ServerState::Down,
            "and so it is on the second reading, from what is remembered"
        );
        // No log: the server never said where it listens.
        fs::remove_file(dir.path.join("web.txt")).unwrap();
        assert_eq!(
            DetachedServer::new(outside_spec(&dir, &cwd)).row().state,
            ServerState::Down
        );
        drop((outside, free));
    }

    #[test]
    fn a_detached_server_starts_in_the_environment_mise_resolves_and_an_adopted_one_is_told_to_restart() {
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        let mise = crate::mise_env::fake_mise(&dir.path);
        let body = "echo \"var=[$MISE_TEST_VAR]\"; sleep 600";
        let (emit, _seen) = collecting();
        let first = DetachedServer::new(spec(&dir, body));
        assert!(crate::mise_env::with_mise(&mise, || first.start(&emit)));
        let _stand_in = stand_in(&first);
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        let mut log = String::new();
        while !log.contains("var=") && std::time::Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
            log = fs::read_to_string(dir.path.join("web.txt")).unwrap_or_default();
        }
        assert!(log.contains("var=[resolved-by-mise]"), "{log:?}");

        // Adopting it says the environment is the one it was started with, only where there is a mise to resolve again; with none the line would point at nothing.
        let next = DetachedServer::new(spec(&dir, body));
        let (emit_without, seen_without) = collecting();
        assert!(next.start(&emit_without));
        assert!(
            !seen_without
                .lock()
                .unwrap()
                .iter()
                .any(|(_, text)| text.contains("restart"))
        );
        let (emit_with, seen_with) = collecting();
        assert!(crate::mise_env::with_mise(&mise, || next.start(&emit_with)));
        assert!(
            seen_with
                .lock()
                .unwrap()
                .iter()
                .any(|(_, text)| text.contains("restart"))
        );
        assert!(next.stop(&emit_with));
    }

    #[test]
    fn a_server_that_dies_right_away_is_an_error_and_a_stale_note_is_removed() {
        let dir = TempDir::new("watch-detached-").expect("tempdir");
        let server = DetachedServer::new(spec(&dir, "echo 'address in use' >&2; exit 1"));
        let (emit, seen) = collecting();
        assert!(!server.start(&emit));
        assert!(seen.lock().unwrap().iter().any(|(mark, _)| *mark == Mark::Error));
        assert!(
            !dir.path.join("servers/web.pid").exists(),
            "the dead server's note was removed as it was read"
        );
        // Failing examples for adoption: a note whose pid is gone, and a note whose recorded start time is not the process'.
        let gone = PidFile {
            pid: u32::MAX - 1,
            script: "start".to_string(),
            started_at_ms: 0,
            start_ticks: None,
        };
        assert!(!is_ours(&gone, &mut PsReader::new()));
        if crate::not_run::have(
            &[("/proc", fs::metadata("/proc/self/stat").is_ok())],
            "the record of this process",
        ) {
            let me = std::process::id();
            let recorded = PidFile {
                pid: me,
                script: "start".to_string(),
                started_at_ms: 0,
                start_ticks: proc_start_ticks(me),
            };
            assert!(
                is_ours(&recorded, &mut PsReader::new()),
                "passing example: the very process the ticks were read from"
            );
            let reused = PidFile {
                start_ticks: Some("1".to_string()),
                ..recorded
            };
            assert!(
                !is_ours(&reused, &mut PsReader::new()),
                "a reused pid has another start time"
            );
        }
    }
}
