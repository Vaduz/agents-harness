//! Looking at and signalling OS processes: a thin layer over `ps`, `/proc`, and `kill`. The decisions are in `watch::core::ps` and `watch::core::sessions`; this only asks the OS.
//!
//! **Which processes may be stopped is the caller's decision.** This only sends the signal. A failure to read `ps` is returned as a value rather than logged: only the parent-child walk is lost, and
//! anything done by pid alone still works. `/proc` exists only on Linux, so what reads it returns None elsewhere and the caller falls back on whatever else it has.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::process::{self, Failure};
use crate::procstat::{self, parse_proc_name_and_parent, parse_proc_start_ticks};
use crate::watch::core::ps::{PS_FORMATS, ProcInfo, parse_etime_table, parse_proc_cmdline, parse_ps_table};
use crate::watch::core::unix_sockets::{SocketHolders, UnixPeers, parse_ss_links, peer_pids, socket_inode};

/// How long `ps` may take before it is cut off.
const PS_TIMEOUT_SECONDS: u64 = 5;

/// Sends `signal` to `pid` and returns the result of `kill`: 0 on success, or the errno (a plain number, since `errno` has no portable name).
fn kill(pid: u32, signal: i32) -> i32 {
    let Ok(pid) = i32::try_from(pid) else {
        return libc::EINVAL;
    };
    if pid <= 0 {
        return libc::EINVAL;
    }
    // SAFETY: kill only sends a signal (or checks existence with signal 0) to the process of the given number and does not touch memory.
    if unsafe { libc::kill(pid, signal) } == 0 {
        0
    } else {
        std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EINVAL)
    }
}

/// Whether a pid is alive. Signal 0 checks for existence and sends nothing. **EPERM means alive**: the process is there, and only the permission to signal it is missing.
/// Treating that as dead would report another user's process as gone and miss one still holding a port.
pub fn is_alive(pid: u32) -> bool {
    matches!(kill(pid, 0), 0 | libc::EPERM)
}

/// Whether a pid exists **and belongs to this user**: the stricter twin of `is_alive`. **EPERM is dead here**, which is the whole difference. `is_alive` is asked whether something is still holding a port,
/// where another user's process counts. This is asked whether a pid is one of ours (a CLI session, a server this watch started), and there the answer for a process we may not signal is no.
pub fn is_signalable(pid: u32) -> bool {
    kill(pid, 0) == 0
}

/// Sends a signal. A process that is already gone is the ordinary case: if what you wanted stopped is not there, the goal is met. Returns whether the signal was delivered.
pub fn send_signal(pid: u32, signal: i32) -> bool {
    kill(pid, signal) == 0
}

/// The `starttime` a pid was recorded with, or None where it cannot be read.
///
/// **Linux only**: there is no `/proc/<pid>/stat` elsewhere, and None there means the caller falls back on whatever else it has for telling a reused pid from the original. It is readable for a thread id too,
/// and threads do not appear in `ps -A`: that is what makes this worth reading, because a dead session's pid reused by a thread of a root daemon answers `/proc` but with a different `starttime`.
pub fn proc_start_ticks(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    parse_proc_start_ticks(&procstat::read(pid)?)
}

/// The name (`comm`) and the parent pid of a process, from `/proc/<pid>/stat`. None where it cannot be read (the process is gone, or not Linux).
pub fn proc_name_and_parent(pid: u32) -> Option<(String, u32)> {
    Some(parse_proc_name_and_parent(&procstat::read(pid)?))
}

/// The argv of a process (`/proc/<pid>/cmdline`). Empty where it cannot be read.
pub fn proc_cmdline(pid: u32) -> Vec<String> {
    fs::read(format!("/proc/{pid}/cmdline")).map_or_else(|_| Vec::new(), |raw| parse_proc_cmdline(&raw))
}

/// Every process in `/proc` as pid → (name, parent pid). Empty where `/proc` cannot be listed. This is the table `restart` walks to find the agent under a pane's shell: it reads the name of the process itself
/// (`comm`), which `ps` does not give, so an agent started as a script is told apart by the name the kernel gave it.
pub fn proc_table() -> BTreeMap<u32, (String, u32)> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter_map(|pid| proc_name_and_parent(pid).map(|found| (pid, found)))
        .collect()
}

/// Where a process is running, from `/proc`. Linux only; None everywhere else.
pub fn proc_cwd(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

/// The environment of a process (`/proc/<pid>/environ`). Empty where it cannot be read (not Linux, or another user's process).
pub fn proc_environ(pid: u32) -> BTreeMap<String, String> {
    let Ok(raw) = fs::read(format!("/proc/{pid}/environ")) else {
        return BTreeMap::new();
    };
    raw.split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let text = String::from_utf8_lossy(part);
            match text.split_once('=') {
                Some((key, value)) => (key.to_string(), value.to_string()),
                None => (text.into_owned(), String::new()),
            }
        })
        .collect()
}

/// Whether the process has the same `HOME` as the reader whose `HOME` is `own_home` (`core::home::judge`, with the environment read from `/proc`).
pub fn home_verdict(own_home: Option<&str>, pid: u32) -> crate::watch::core::home::HomeVerdict {
    let own_readable = !proc_environ(std::process::id()).is_empty();
    crate::watch::core::home::judge(own_home, own_readable, &proc_environ(pid), || process_ended(pid))
}

/// Whether the process has ended or is ending: its `stat` says so (`procstat::parse_proc_ending`), or there is no such process any more. A process that is there and whose `stat` cannot be read is not
/// called ended, and where there is no `/proc` at all (not Linux) nothing is.
fn process_ended(pid: u32) -> bool {
    match procstat::read(pid) {
        Some(stat) => procstat::parse_proc_ending(&stat),
        None => Path::new("/proc/self").exists() && !Path::new(&format!("/proc/{pid}")).exists(),
    }
}

/// `AGENT_ROLE` of a process: whether the launcher started it, and as what. None when it is not set or cannot be read.
pub fn agent_role(pid: u32) -> Option<String> {
    proc_environ(pid)
        .remove(crate::role::ENV)
        .filter(|role| !role.is_empty())
}

/// What `ps` answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PsSnapshot {
    pub procs: Vec<ProcInfo>,
    /// The reason `ps` could not be read, or None when it was.
    pub error: Option<String>,
}

/// Runs `ps` with the formats of `PS_FORMATS`, widest first, and **remembers which one this host answered to**: a `ps` that refuses `sid` would otherwise be asked, and refuse, every
/// second for the life of the watch. Only a format that worked is remembered; a `ps` that failed for some passing reason leaves the pointer where it was.
#[derive(Debug, Default)]
pub struct PsReader {
    format: usize,
}

impl PsReader {
    pub fn new() -> PsReader {
        PsReader::default()
    }

    /// Every process (pid, ppid, command, and the group and session where `ps` prints them), plus the reason when it could not be read. Failing here is not fatal, so it comes back as a value.
    pub fn snapshot(&mut self) -> PsSnapshot {
        let mut last = "ps: no format accepted".to_string();
        for (at, (argument, extra)) in PS_FORMATS.iter().enumerate() {
            if at < self.format {
                continue;
            }
            match process::timed::run(
                Path::new("ps"),
                &["-A", "-o", argument],
                Path::new("."),
                PS_TIMEOUT_SECONDS,
            ) {
                Ok(done) if done.success() => {
                    self.format = at;
                    return PsSnapshot {
                        procs: parse_ps_table(&done.stdout, *extra),
                        error: None,
                    };
                }
                Ok(done) => last = format!("ps: exit {:?}: {}", done.code, done.stderr.trim()),
                Err(Failure::Spawn(err)) => last = format!("ps: {err}"),
                Err(Failure::Timeout) => last = "ps: timed out".to_string(),
            }
        }
        PsSnapshot {
            procs: Vec::new(),
            error: Some(last),
        }
    }
}

/// pid → seconds since it started. Empty when unreadable: an uptime is one column of a table, and the rest still reads without it.
pub fn uptime_by_pid(pids: &[u32]) -> BTreeMap<u32, u64> {
    if pids.is_empty() {
        return BTreeMap::new();
    }
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    match process::timed::run(
        Path::new("ps"),
        &["-o", "pid=,etime=", "-p", &list],
        Path::new("."),
        PS_TIMEOUT_SECONDS,
    ) {
        Ok(done) => parse_etime_table(&done.stdout),
        Err(_) => BTreeMap::new(),
    }
}

/// How long `ss -x` may take before it is cut off. It answers at once (0.00 s with 276 sockets, measured 2026-11-13), so this only bounds a machine where it hangs. `ss -xp` took 0.9 s on the same machine
/// (0.8 s of it in the kernel, counting the descriptors of every process), 1.2 to 2.0 s with 32 busy loops running, and 1.3 to 7.2 s (median 4.2 s) with 8 of them side by side, which went over the 3 seconds
/// that were enough when it was measured at 6 ms (160 sockets, 2026-10-16); that is why `-p` is no longer used.
const SS_TIMEOUT_SECONDS: u64 = 3;

/// The sockets each of `pids` holds, from `/proc/<pid>/fd` (`socket:[inode]`). A pid whose descriptors cannot be read (it ended, or it is another user's) is skipped, not an error. None where there is no `/proc`.
fn socket_holders(pids: &[u32]) -> Option<SocketHolders> {
    if !Path::new("/proc/self/fd").is_dir() {
        return None;
    }
    let mut holders = SocketHolders::new();
    for pid in pids {
        let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Some(inode) = std::fs::read_link(entry.path())
                .ok()
                .and_then(|target| socket_inode(&target.to_string_lossy()))
            {
                holders.entry(inode).or_default().insert(*pid);
            }
        }
    }
    Some(holders)
}

/// For each of `pids`, the pids among them at the other end of its unix sockets: the connections from `ss -x` and the holders from `/proc/<pid>/fd` of `pids` only. None where `ss` cannot be run or failed, or there is
/// no `/proc` (not Linux, or iproute2 is not installed), which is different from an empty answer: the caller then falls back on the parent-child tree.
pub fn unix_peers(pids: &[u32]) -> Option<UnixPeers> {
    let done = process::timed::run(Path::new("ss"), &["-x"], Path::new("."), SS_TIMEOUT_SECONDS).ok()?;
    if !done.success() {
        return None;
    }
    let holders = socket_holders(pids)?;
    Some(peer_pids(&parse_ss_links(&done.stdout), &holders))
}

/// Waits up to `timeout` for `pid` to go. Returns whether it went.
pub fn wait_gone(pid: u32, timeout: Duration) -> bool {
    let until = Instant::now() + timeout;
    while is_alive(pid) && Instant::now() < until {
        thread::sleep(Duration::from_millis(100));
    }
    !is_alive(pid)
}

/// SIGTERM.
pub const SIGTERM: i32 = libc::SIGTERM;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_very_process_is_alive_and_signalable_and_a_huge_pid_is_neither() {
        // Passing: our own pid. Failing: pid 0 and a pid that cannot exist (the maximum is below 2^22 on Linux).
        let me = std::process::id();
        assert!(is_alive(me) && is_signalable(me));
        assert!(!is_alive(0) && !is_signalable(0));
        assert!(!is_alive(u32::MAX - 1) && !is_signalable(u32::MAX - 1));
    }

    #[test]
    fn the_start_ticks_of_this_process_can_be_read_where_there_is_a_proc() {
        let me = std::process::id();
        if crate::not_run::have(
            &[("/proc", Path::new("/proc/self/stat").is_file())],
            "the start ticks of this process",
        ) {
            let ticks = proc_start_ticks(me).expect("starttime");
            assert!(ticks.bytes().all(|byte| byte.is_ascii_digit()));
            assert_eq!(proc_start_ticks(me), Some(ticks));
            assert!(proc_cwd(me).is_some());
        }
        assert_eq!(proc_start_ticks(0), None);
        assert_eq!(proc_start_ticks(u32::MAX - 1), None);
    }

    #[test]
    fn the_environment_of_a_process_is_read_and_a_missing_process_has_none() {
        if crate::not_run::have(
            &[("/proc", Path::new("/proc/self/environ").is_file())],
            "the environment of this process",
        ) {
            assert!(!proc_environ(std::process::id()).is_empty());
        }
        assert!(proc_environ(u32::MAX - 1).is_empty());
        assert_eq!(agent_role(u32::MAX - 1), None);
    }

    #[test]
    fn a_child_holding_the_other_end_of_a_socket_pair_is_found_as_the_peer() {
        // Where `ss` cannot be run (not Linux, or iproute2 is not installed) there is nothing to read, and that is the answer None gives. Elsewhere the child holds the other end as its standard input,
        // so this process and the child must be each other's peer, and both directions of the table must say so. Where `ss` runs, an answer of None is a failure (it used to pass without checking anything when the
        // first call was cut off by the time limit).
        use std::os::fd::OwnedFd;
        use std::os::unix::net::UnixStream;
        use std::process::{Command, Stdio};
        if process::timed::run(Path::new("ss"), &["-V"], Path::new("."), 5).is_err() {
            crate::not_run::tool("ss", "the peers of a socket");
            return;
        }
        let (mine, theirs) = UnixStream::pair().expect("a socket pair");
        let mut child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .spawn()
            .expect("sleep");
        let (me, them) = (std::process::id(), child.id());
        let peers = unix_peers(&[me, them]);
        let _ = child.kill();
        let _ = child.wait();
        drop(mine);
        let peers = peers.expect("ss answered");
        assert!(peers.get(&me).is_some_and(|set| set.contains(&them)), "{peers:?}");
        assert!(peers.get(&them).is_some_and(|set| set.contains(&me)), "{peers:?}");
        // Passing example: a pid that is not asked about is not in the table, and one that cannot be read (a process that is gone) is skipped without making the whole answer None.
        let narrow = unix_peers(&[me, u32::MAX - 1]).expect("a pid that is gone does not fail the answer");
        assert!(
            !narrow.contains_key(&them) && narrow.values().all(|set| !set.contains(&them)),
            "{narrow:?}"
        );
    }

    #[test]
    fn a_signal_to_a_process_that_is_gone_is_not_an_error_the_caller_has_to_handle() {
        assert!(!send_signal(u32::MAX - 1, SIGTERM));
        assert!(wait_gone(u32::MAX - 1, Duration::from_secs(1)));
    }

    #[test]
    fn ps_answers_on_this_machine_when_it_is_installed() {
        if process::timed::run(Path::new("ps"), &["-A", "-o", "pid="], Path::new("."), 5).is_err() {
            crate::not_run::tool("ps", "the answer of ps");
            return;
        }
        let mut reader = PsReader::new();
        let first = reader.snapshot();
        assert_eq!(first.error, None);
        assert!(first.procs.iter().any(|proc| proc.pid == std::process::id()));
        // The remembered format keeps answering.
        assert!(
            reader
                .snapshot()
                .procs
                .iter()
                .any(|proc| proc.pid == std::process::id())
        );
        assert!(uptime_by_pid(&[std::process::id()]).contains_key(&std::process::id()));
        assert!(uptime_by_pid(&[]).is_empty());
    }
}
