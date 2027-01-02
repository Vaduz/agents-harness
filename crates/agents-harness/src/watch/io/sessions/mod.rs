//! Every live agent session on this machine, as one list.
//!
//! The two CLIs are found differently (Claude writes a json per session, Codex holds a rollout open), so the finding lives in a file each. This file prepares what both need, once per look, and folds
//! the results into one list: `ps -A` once (it is called every second, and its output is not small), the pids of this process's ancestors once (to mark the session the watcher runs under), and the
//! tmux panes once (which pane a session is in decides whether it can be restarted).
//!
//! The reader owns its caches (the tail of a transcript is re-read only when the file has grown), so one `SessionsReader` lives as long as the reader thread and `harness sessions` makes a fresh one.
//! **`read` only observes**: `ps`, `tmux list-panes`, `ss -x` (only when a Codex terminal and a Codex daemon both run), and reads of `/proc` and of files under the user's home. It sends nothing and writes nothing.

pub mod activity;
pub mod claude;
pub mod codex;
pub mod in_clone;
pub mod resources;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use self::activity::ActivityBars;
use self::resources::ResourceReader;
use crate::process::tmux::{Tmux, Unanswered};
use crate::watch::core::home::HomeVerdict;
use crate::watch::core::ps::{ProcInfo, ancestor_chain};
use crate::watch::core::sessions::activity::ticks::SessionActivity;
use crate::watch::core::sessions::claude::sort_session_rows;
use crate::watch::core::sessions::resources::ResourceSnapshot;
use crate::watch::core::tmux_panes::TmuxPane;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::core::unix_sockets::UnixPeers;
use crate::watch::io::processes::{PsReader, home_verdict, unix_peers};
use crate::watch::io::tmux::TmuxReader;

/// What one look found out that both CLIs' readers use.
pub struct Look<'a> {
    pub now_ms: i64,
    pub procs: &'a [ProcInfo],
    /// Whether `ps` failed as a whole, which is the difference between a pid being dead and being unknown.
    pub ps_failed: bool,
    /// The pids of this process's ancestors.
    pub own: &'a BTreeSet<u32>,
    pub panes: &'a [TmuxPane],
    /// For each pid, the pids at the other end of its unix sockets (empty when there is nothing to find, or `ss` is not there). Codex's terminals are connected to their daemon this way.
    pub peers: &'a UnixPeers,
}

/// The reader of the live sessions, with its caches.
pub struct SessionsReader {
    ps: PsReader,
    tmux: TmuxReader,
    claude: claude::ClaudeReader,
    codex: codex::CodexReader,
    /// The activity bars when they are on, and None while they are off (`harness sessions` never turns them on, so it never reads a transcript whole).
    activity: Option<ActivityBars>,
    /// The CPU and memory of the sessions when they are on, and None while they are off (`harness sessions` never turns them on, so it reads no `/proc/<pid>/stat` of a session's descendants).
    resources: Option<ResourceReader>,
    /// What the last look at the resources found.
    last_resources: Option<ResourceSnapshot>,
    /// Whether `ps` failed as a whole at the last read.
    ps_failed: bool,
    /// The processes found by scanning (a `claude` with no record, a Codex) that the last read left out because their `HOME` differs: (pid, directory).
    other_home: Vec<(u32, String)>,
    /// The `HOME` of this reader, which the processes found by scanning are compared with (→ `left_out_by_home`). None when it has none: then nothing can be told and nothing is left out.
    own_home: Option<String>,
}

/// Whether a row was found by scanning processes (a Claude without a record file, any Codex), and not from the reader's own record files. Only such a row can belong to another environment.
fn found_by_scan(row: &AgentSessionRow) -> bool {
    row.unrecorded || row.agent == "codex"
}

/// Whether a row is left out of the list: found by scanning, and the process has a `HOME` other than the reader's or has ended while the list was being read. What cannot be told of a living process (no
/// `/proc`, an environment that cannot be read, no `HOME` on either side) stays listed, because under-counting is the worse failure here (→ `core::home`). `verdict` is the comparison for a pid.
fn left_out_by_home(row: &AgentSessionRow, verdict: impl FnOnce(u32) -> HomeVerdict) -> bool {
    found_by_scan(row) && matches!(verdict(row.pid), HomeVerdict::Different | HomeVerdict::Ended)
}

impl SessionsReader {
    /// A reader for the given homes (the Claude home and the Codex home). Either may be None, and then that CLI's rows are left out.
    pub fn new(claude_home: Option<PathBuf>, codex_home: Option<PathBuf>) -> SessionsReader {
        SessionsReader {
            ps: PsReader::new(),
            tmux: TmuxReader::new(),
            claude: claude::ClaudeReader::new(claude_home),
            codex: codex::CodexReader::new(codex_home),
            activity: None,
            resources: None,
            last_resources: None,
            ps_failed: false,
            other_home: Vec::new(),
            own_home: std::env::var("HOME").ok(),
        }
    }

    /// Makes the reads of the Claude session records go through the cache of the watch (`claude::RecordCache`).
    pub fn with_record_cache(mut self) -> SessionsReader {
        self.claude = self.claude.with_record_cache();
        self
    }

    /// Turns on the reading of the CPU and the memory of the sessions and the machine (`[watch] resources`).
    pub fn with_resources(mut self) -> SessionsReader {
        self.resources = Some(ResourceReader::new());
        self
    }

    /// The resources the last `read` found, or None while they are off or where there is no `/proc`.
    pub fn resources(&self) -> Option<&ResourceSnapshot> {
        self.last_resources.as_ref()
    }

    /// The length of one tick of the activity bar, in minutes (`[watch] session_tick_minutes`).
    pub fn with_tick_minutes(mut self, minutes: u64) -> SessionsReader {
        self.activity = Some(ActivityBars::new(minutes));
        self
    }

    /// The activity bars of the sessions the last `read` returned, by pid. Every row has one while the bars are on, and the table is empty while they are off.
    pub fn bars(&self) -> &BTreeMap<u32, SessionActivity> {
        static OFF: BTreeMap<u32, SessionActivity> = BTreeMap::new();
        self.activity.as_ref().map_or(&OFF, ActivityBars::table)
    }

    /// A reader for the homes of this user, as `host_homes` answers them (`CODEX_HOME` and `CLAUDE_CONFIG_DIR` are the CLIs' own overrides, so a machine that moved a home is followed rather than guessed at).
    pub fn from_env() -> SessionsReader {
        let homes = crate::host_homes::from_env();
        SessionsReader::new(homes.claude, homes.codex)
    }

    /// Reads the panes from the given tmux server instead of the user's default one (a decision table uses a throwaway server).
    #[cfg(test)]
    pub fn with_tmux(mut self, tmux: Tmux) -> SessionsReader {
        self.tmux = TmuxReader::of(tmux);
        self
    }

    /// Reads the panes from `tmux`, and asks it again each time when it did not answer: for a command, which waits longer and has nothing else to do.
    pub fn asking_each_time(mut self, tmux: Tmux) -> SessionsReader {
        self.tmux = TmuxReader::of(tmux).asking_each_time();
        self
    }

    /// Why tmux did not say which panes there are at the last read, None when it did.
    pub fn unanswered(&self) -> Option<Unanswered> {
        self.tmux.unanswered()
    }

    /// Whether `ps` failed at the last read: then a session with no readable record is not seen at all.
    pub fn ps_failed(&self) -> bool {
        self.ps_failed
    }

    /// The agent processes that the last read left out for their other `HOME`. For who must know that something runs which it cannot see.
    pub fn other_home(&self) -> &[(u32, String)] {
        &self.other_home
    }

    /// The live interactive sessions, busy ones first, with the session that `self_pid` runs under marked. Every look reads `ps` and the tmux panes once.
    pub fn read(&mut self, now_ms: i64, self_pid: u32) -> Vec<AgentSessionRow> {
        let snapshot = self.ps.snapshot();
        self.ps_failed = snapshot.error.is_some();
        let own: BTreeSet<u32> = ancestor_chain(&snapshot.procs, self_pid).into_iter().collect();
        // With no tmux this is empty, which only costs those rows their restart.
        let panes = self.tmux.panes();
        let peers = if codex::needs_peers(&snapshot.procs) {
            unix_peers(&codex::peer_candidates(&snapshot.procs)).unwrap_or_default()
        } else {
            UnixPeers::new()
        };
        let look = Look {
            now_ms,
            procs: &snapshot.procs,
            ps_failed: snapshot.error.is_some(),
            own: &own,
            panes: &panes,
            peers: &peers,
        };
        if let Some(bars) = self.activity.as_mut() {
            bars.begin();
        }
        let mut rows = self.claude.read(&look, self.activity.as_mut());
        rows.extend(self.codex.read(&look, self.activity.as_mut()));
        let own_home = self.own_home.as_deref();
        let mut other_home = Vec::new();
        rows.retain(|row| {
            let mut verdict = None;
            let out = left_out_by_home(row, |pid| *verdict.insert(home_verdict(own_home, pid)));
            if out && verdict == Some(HomeVerdict::Different) {
                other_home.push((row.pid, row.cwd.clone()));
            }
            !out
        });
        self.other_home = other_home;
        sort_session_rows(&mut rows);
        if let Some(reader) = self.resources.as_mut() {
            let roots: BTreeSet<u32> = rows.iter().map(|row| row.pid).collect();
            self.last_resources = reader.sample(&snapshot.procs, &roots);
        }
        if let Some(bars) = self.activity.as_mut() {
            bars.end(&rows.iter().map(|row| row.pid).collect());
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::home::Unknown;

    fn row(unrecorded: bool, agent: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.unrecorded = unrecorded;
        row.agent = agent.to_string();
        row
    }

    #[test]
    fn a_row_found_by_scanning_is_left_out_only_when_its_home_differs_or_its_process_ended() {
        // Failing examples (left out): an unrecorded Claude and a Codex whose process has another HOME.
        assert!(left_out_by_home(&row(true, "claude"), |_| HomeVerdict::Different));
        assert!(left_out_by_home(&row(false, "codex"), |_| HomeVerdict::Different));
        // And one whose process ended while the list was being read.
        assert!(left_out_by_home(&row(true, "claude"), |_| HomeVerdict::Ended));
        assert!(left_out_by_home(&row(false, "codex"), |_| HomeVerdict::Ended));
        // Passing examples (listed): the same HOME, and every case that cannot be told.
        assert!(!left_out_by_home(&row(true, "claude"), |_| HomeVerdict::Same));
        for why in [
            Unknown::NoProc,
            Unknown::Unreadable,
            Unknown::NoReaderHome,
            Unknown::NoProcessHome,
        ] {
            assert!(
                !left_out_by_home(&row(true, "claude"), |_| HomeVerdict::CannotTell(why)),
                "{why:?}"
            );
            assert!(
                !left_out_by_home(&row(false, "codex"), |_| HomeVerdict::CannotTell(why)),
                "{why:?}"
            );
        }
        // A row from the reader's own record files is never compared, whatever the answer would be.
        assert!(!left_out_by_home(&row(false, "claude"), |_| unreachable!(
            "a recorded row is not compared"
        )));
    }

    #[test]
    #[cfg(not(target_os = "linux"))]
    fn the_home_of_a_real_process_is_read_only_on_linux() {
        crate::not_run::case("not Linux", "the HOME of a real process");
    }

    /// Real processes: `sleep` run under another `HOME`, under the same one, and a reader that has no `HOME`.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_home_of_a_real_process_decides() {
        let spawn = |home: Option<&str>| {
            let mut command = std::process::Command::new("sleep");
            command.arg("30").env_clear().env("PATH", "/usr/bin:/bin");
            if let Some(home) = home {
                command.env("HOME", home);
            }
            command.spawn().expect("spawn sleep")
        };
        let mut other = spawn(Some("/tmp/other-home"));
        let mut same = spawn(Some("/tmp/own-home"));
        let mut bare = spawn(None);
        let at = |own: Option<&str>, pid: u32| home_verdict(own, pid);
        // `spawn` returns a little before the kernel has filled in what /proc shows of the new program.
        for child in [&other, &same, &bare] {
            crate::test_support::wait_for_environment(child.id());
        }
        assert_eq!(at(Some("/tmp/own-home"), other.id()), HomeVerdict::Different);
        assert_eq!(at(Some("/tmp/own-home"), same.id()), HomeVerdict::Same);
        assert_eq!(
            at(Some("/tmp/own-home"), bare.id()),
            HomeVerdict::CannotTell(Unknown::NoProcessHome)
        );
        assert_eq!(at(None, other.id()), HomeVerdict::CannotTell(Unknown::NoReaderHome));
        // Ended: no such pid, a child that was waited for, and a child that ended and was not (a zombie).
        assert_eq!(at(Some("/tmp/own-home"), u32::MAX - 1), HomeVerdict::Ended);
        let mut reaped = spawn(None);
        let _ = reaped.kill();
        let _ = reaped.wait();
        assert_eq!(at(Some("/tmp/own-home"), reaped.id()), HomeVerdict::Ended);
        let mut zombie = spawn(None);
        let _ = zombie.kill();
        let is_zombie = || crate::procstat::read(zombie.id()).is_some_and(|stat| stat.contains(") Z "));
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while std::time::Instant::now() < until {
            if is_zombie() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(is_zombie(), "the killed child is not a zombie");
        assert_eq!(at(Some("/tmp/own-home"), zombie.id()), HomeVerdict::Ended);
        let _ = zombie.wait();
        // Failing example (the pair): a process that is alive and has no variable at all reads as empty too, and it is one that cannot be told.
        let mut empty = std::process::Command::new("/bin/sleep")
            .arg("30")
            .env_clear()
            .spawn()
            .expect("spawn sleep");
        crate::test_support::wait_for_command_line(empty.id());
        assert_eq!(
            at(Some("/tmp/own-home"), empty.id()),
            HomeVerdict::CannotTell(Unknown::Unreadable)
        );
        for child in [&mut other, &mut same, &mut bare, &mut empty] {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    #[test]
    fn a_reader_with_no_homes_invents_no_claude_rows_and_does_not_fail() {
        // With no `~/.claude` to read, no Claude row is made (not even an unrecorded one: there are no records to be missing from). A Codex row needs no home, only a process holding a rollout open.
        let mut reader = SessionsReader::new(None, None);
        let rows = reader.read(0, std::process::id());
        assert!(rows.iter().all(|row| row.agent == "codex"), "{rows:?}");
    }
}
