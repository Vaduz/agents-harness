//! Finding the live Codex sessions through the files their processes hold open.
//!
//! Codex has no equivalent of the per-pid json Claude writes. All there is is an appended rollout (`~/.codex/sessions/<YYYY>/<MM>/<DD>/rollout-*.jsonl`), and it contains no pid. So the direction is reversed: find the live
//! `codex` processes with `ps`, then read the rollouts their `/proc/<pid>/fd` has open. A process holding the file open is the definition of the session being alive, so none of the pid-checking the Claude reader needs
//! appears here. **Linux only**: elsewhere `/proc` cannot be read, so this returns nothing, and the screen carries on. One process can hold several rollouts open at once (the interactive thread plus subagents); which one has
//! a person at it is `core::sessions::codex`. This is called every second: what cannot change (the first line, the first prompt) is remembered per path, the tail is re-read only when the file has grown, and a configuration
//! only when it has been rewritten.
//!
//! **A row is a terminal's `codex`, and the rollout is usually held by another process.** With codex-cli 0.162.1 the terminal holds no rollout: the `codex app-server` daemon does, one daemon per Codex home, shared by every
//! terminal of that home and outliving the terminal that started it. So the terminal is connected to its daemon (the peer of a unix socket, from `ss -x` and the descriptors of the processes; the parent-child tree where `ss` is not there), and the thread is
//! chosen among the daemon's by `core::sessions::codex_terminals`. The daemon is never a row: stopping it would stop every terminal, and a thread whose terminal has ended has no one to stop or restart. The row's pid is the terminal's.

mod version;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use super::Look;
use super::activity::ActivityBars;
use crate::watch::core::ps::{ProcInfo, process_tree};
use crate::watch::core::sessions::activity::record::Cli;
use crate::watch::core::sessions::codex::{
    invocation::{
        codex_config_model, codex_invocation, codex_resume_id, is_codex_app_server_command, is_codex_terminal_command,
    },
    rollout::{CodexSessionMeta, is_interactive_codex_session, is_rollout_path, parse_codex_session_meta},
    row::{CodexRowExtra, to_codex_session_row},
    tip::{CodexHeadFacts, CodexTip, codex_head_facts, codex_transcript_tip},
};
use crate::watch::core::sessions::codex_terminals::{
    HeldThread, TerminalHolds, TerminalThread, assign_threads, terminal_of_daemon as terminal_of,
};
use crate::watch::core::tmux_panes::placement;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::core::unix_sockets::UnixPeers;
use crate::watch::io::file_window::{file_mtime_ms, file_size, read_head, read_tail};
use crate::watch::io::processes::{agent_role, proc_cwd, unix_peers};
use version::Versions;

/// How far in the first prompt is. Measured at 96 KB: the preamble is fat.
const HEAD_BYTES: u64 = 512 * 1024;
/// How much of the tail to read. The last turn's boundary and its token count fit easily.
const TAIL_BYTES: u64 = 256 * 1024;
/// How much to read to be sure of getting the whole first line (measured at 18.6 KB: the base instructions are fat). The larger window is only tried when that was not enough.
const FIRST_LINE_BYTES: u64 = 256 * 1024;
const FIRST_LINE_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The rollouts `/proc/<pid>/fd` has open, or none where that cannot be read. A descriptor can be closed between the listing and the readlink, which is skipped.
fn open_rollouts(pid: u32) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return Vec::new();
    };
    let found: BTreeSet<PathBuf> = entries
        .flatten()
        .filter_map(|entry| fs::read_link(entry.path()).ok())
        .filter(|target| target.to_str().is_some_and(is_rollout_path))
        .collect();
    found.into_iter().collect()
}

/// The first line, only if it was read whole, and None otherwise. There are two reasons it may not be, and the caller treats them differently: the newline is not written yet (a session that has just started), or the
/// line is bigger than the window.
fn first_line(file: &Path) -> Option<String> {
    for bytes in [FIRST_LINE_BYTES, FIRST_LINE_MAX_BYTES] {
        let chunk = read_head(file, bytes);
        if let Some(newline) = chunk.find('\n') {
            return Some(chunk[..newline].to_string());
        }
        if (chunk.len() as u64) < bytes {
            return None;
        }
    }
    None
}

/// The reader of the Codex sessions, with its caches.
pub struct CodexReader {
    home: Option<PathBuf>,
    /// The first line of a rollout never changes, so it is read once per path. What could not be read whole is not remembered: a line still being written will be there on the next look, and caching the None
    /// would hide that session for good.
    metas: HashMap<PathBuf, Option<CodexSessionMeta>>,
    /// The name and a fallback model, remembered only once a name has appeared (a session not yet spoken to has none).
    heads: HashMap<PathBuf, CodexHeadFacts>,
    /// The tail, keyed by the file's size. The model is carried over from the last read that had one: it is written at the head of a turn, so during a long turn it falls off the end of the window.
    tips: HashMap<PathBuf, (u64, CodexTip)>,
    /// The config files, re-read only when they change. The key is the path and the modification time; an unreadable file is remembered as None so a machine with no config does not stat twice a look forever.
    configs: HashMap<PathBuf, (Option<u128>, Option<String>)>,
    /// The version each live terminal `codex` runs, asked once per process (`version::Versions`). The row's `version` is this, not the one in the rollout that created the thread.
    versions: Versions,
}

impl CodexReader {
    pub fn new(home: Option<PathBuf>) -> CodexReader {
        CodexReader {
            home,
            metas: HashMap::new(),
            heads: HashMap::new(),
            tips: HashMap::new(),
            configs: HashMap::new(),
            versions: Versions::new(),
        }
    }

    fn cached_meta(&mut self, file: &Path) -> Option<CodexSessionMeta> {
        if let Some(known) = self.metas.get(file) {
            return known.clone();
        }
        let Some(line) = first_line(file) else {
            // Only a first line larger than the window is given up on, so 4 MB is not re-read every second.
            if file_size(file).unwrap_or(0) > FIRST_LINE_MAX_BYTES {
                self.metas.insert(file.to_path_buf(), None);
            }
            return None;
        };
        let meta = parse_codex_session_meta(&line);
        self.metas.insert(file.to_path_buf(), meta.clone());
        meta
    }

    fn cached_head(&mut self, file: &Path) -> CodexHeadFacts {
        if let Some(known) = self.heads.get(file) {
            return known.clone();
        }
        let facts = codex_head_facts(&read_head(file, HEAD_BYTES));
        if facts.name.is_some() {
            self.heads.insert(file.to_path_buf(), facts.clone());
        }
        facts
    }

    fn cached_tip(&mut self, file: &Path) -> CodexTip {
        let cached = self.tips.get(file).cloned();
        let Some(size) = file_size(file) else {
            return cached.map_or_else(CodexTip::unknown, |(_, tip)| tip);
        };
        if let Some((cached_size, tip)) = &cached
            && *cached_size == size
        {
            return tip.clone();
        }
        let mut tip = codex_transcript_tip(&read_tail(file, TAIL_BYTES));
        if tip.model.is_none() {
            tip.model = cached.and_then(|(_, old)| old.model);
        }
        self.tips.insert(file.to_path_buf(), (size, tip.clone()));
        tip
    }

    /// The threads with a person at them that this pid holds open. One process can have several open (starting a new thread can leave the previous descriptor behind, and a daemon holds one per terminal), so
    /// which of them is whose is for `assign_threads`.
    fn held_threads(&mut self, pid: u32) -> Vec<HeldThread> {
        let mut found = Vec::new();
        for file in open_rollouts(pid) {
            if let Some(meta) = self.cached_meta(&file)
                && is_interactive_codex_session(&meta)
            {
                found.push(HeldThread {
                    written_at_ms: i64::try_from(file_mtime_ms(&file).unwrap_or(0)).unwrap_or(0),
                    place: place_of(Path::new(&meta.cwd)),
                    file,
                    meta,
                });
            }
        }
        found
    }

    /// The thread chosen for every terminal `codex` in `procs`. `peers` says which daemon each terminal is connected to; where it is empty (no `ss`), a daemon started below the terminal is used instead.
    fn threads_by_terminal(&mut self, procs: &[ProcInfo], peers: &UnixPeers) -> BTreeMap<u32, TerminalThread> {
        let servers: BTreeSet<u32> = procs
            .iter()
            .filter(|proc| is_codex_app_server_command(&proc.command))
            .map(|proc| proc.pid)
            .collect();
        let mut held: HashMap<u32, Vec<HeldThread>> = HashMap::new();
        let mut terminals = Vec::new();
        for proc in procs.iter().filter(|proc| is_codex_terminal_command(&proc.command)) {
            let mut linked: BTreeSet<u32> = peers
                .get(&proc.pid)
                .into_iter()
                .flatten()
                .copied()
                .filter(|pid| servers.contains(pid))
                .collect();
            linked.extend(
                process_tree(procs, proc.pid)
                    .into_iter()
                    .filter(|pid| servers.contains(pid)),
            );
            let mut served = Vec::new();
            for server in linked {
                let threads = held.entry(server).or_insert_with(|| self.held_threads(server)).clone();
                served.extend(threads);
            }
            terminals.push(TerminalHolds {
                pid: proc.pid,
                place: proc_cwd(proc.pid).map(|cwd| place_of(&cwd)),
                resumed: codex_resume_id(&proc.command),
                own: self.held_threads(proc.pid),
                served,
            });
        }
        assign_threads(&terminals)
    }

    /// The thread chosen for the terminal `pid`, asking `ss` for the daemon it is connected to. This is what `restart` reads to continue a Codex conversation from another pane, where the thread id is not in any
    /// variable it can reach (it is passed to children only). Nothing when `pid` is not a terminal `codex` in `procs`.
    pub fn terminal_thread(&mut self, procs: &[ProcInfo], pid: u32) -> TerminalThread {
        let peers = if needs_peers(procs) {
            unix_peers(&peer_candidates(procs)).unwrap_or_default()
        } else {
            UnixPeers::new()
        };
        self.threads_by_terminal(procs, &peers)
            .remove(&pid)
            .unwrap_or(TerminalThread::Nothing)
    }

    /// The model of a config file, re-read only when its modification time changed.
    fn config_model(&mut self, file: &Path) -> Option<String> {
        let mtime = file_mtime_ms(file);
        if let Some((cached_mtime, model)) = self.configs.get(file)
            && *cached_mtime == mtime
        {
            return model.clone();
        }
        let model = fs::read_to_string(file).ok().and_then(|toml| codex_config_model(&toml));
        self.configs.insert(file.to_path_buf(), (mtime, model.clone()));
        model
    }

    /// The model to show when the rollout named none.
    ///
    /// The order is the strongest evidence first. The rollout says what the session is on, including a model changed with `/model` part-way through, so anything here is only reached by a session that has not taken a turn
    /// yet. Then what it was asked for on its command line, then what the configuration would have given it: the profile file when the command line named a profile (0.154.0 layers a whole file, not a table), and the base
    /// the plain config otherwise. Nothing readable leaves the column empty. The `codex app-server` session listing is deliberately not used: it is a process round trip per look, and the rollout the process already has open carries the same answer.
    fn fallback_model(&mut self, command: &str) -> Option<String> {
        let invocation = codex_invocation(command);
        if invocation.model.is_some() {
            return invocation.model;
        }
        let home = self.home.clone()?;
        let layered = invocation
            .profile
            .and_then(|profile| self.config_model(&home.join(format!("{profile}.config.toml"))));
        layered.or_else(|| self.config_model(&home.join("config.toml")))
    }

    /// The live interactive Codex sessions as rows, one per terminal `codex`. `look` carries the same ps, tmux, and socket results the other reader was given. With `bars` given, the rollout of each is also read for its activity bar.
    pub fn read(&mut self, look: &Look, mut bars: Option<&mut ActivityBars>) -> Vec<AgentSessionRow> {
        let mut rows = Vec::new();
        let mut seen = BTreeSet::new();
        let chosen = self.threads_by_terminal(look.procs, look.peers);
        for proc in look
            .procs
            .iter()
            .filter(|proc| is_codex_terminal_command(&proc.command))
        {
            let Some(HeldThread { file, meta, .. }) = chosen.get(&proc.pid).and_then(TerminalThread::for_row).cloned()
            else {
                continue;
            };
            seen.insert(file.clone());
            if let Some(bars) = bars.as_deref_mut() {
                bars.record(Cli::Codex, proc.pid, &file, look.now_ms);
            }
            let head = self.cached_head(&file);
            let mut tip = self.cached_tip(&file);
            if tip.model.is_none() {
                tip.model = head.model.clone().or_else(|| self.fallback_model(&proc.command));
            }
            let place = placement(look.panes, look.procs, proc.pid);
            rows.push(to_codex_session_row(
                &meta,
                proc.pid,
                &tip,
                look.now_ms,
                CodexRowExtra {
                    name: head.name,
                    is_self: look.own.contains(&proc.pid),
                    pane: place.pane,
                    restartable: place.restartable,
                    role: agent_role(proc.pid),
                    version: self.versions.of(proc.pid),
                },
            ));
        }
        self.versions.retain(
            &look
                .procs
                .iter()
                .filter(|proc| is_codex_terminal_command(&proc.command))
                .map(|proc| proc.pid)
                .collect(),
        );
        self.metas.retain(|file, _| seen.contains(file));
        self.heads.retain(|file, _| seen.contains(file));
        self.tips.retain(|file, _| seen.contains(file));
        if let Some(bars) = bars {
            bars.retain_records(Cli::Codex, &seen);
        }
        rows
    }
}

/// The pids whose connections to each other are asked for: every terminal `codex` and every daemon in `procs`. The table is only read for these (the terminal's daemon, and a daemon's terminals), and
/// the holders are read from their descriptors only, not from every process on the machine.
pub fn peer_candidates(procs: &[ProcInfo]) -> Vec<u32> {
    procs
        .iter()
        .filter(|proc| is_codex_terminal_command(&proc.command) || is_codex_app_server_command(&proc.command))
        .map(|proc| proc.pid)
        .collect()
}

/// Whether `ss` has anything to tell: a terminal `codex` and a daemon are both running. Without both there is no connection to find, and `ss` is not asked.
pub fn needs_peers(procs: &[ProcInfo]) -> bool {
    procs.iter().any(|proc| is_codex_terminal_command(&proc.command))
        && procs.iter().any(|proc| is_codex_app_server_command(&proc.command))
}

/// The terminal `codex` of the pane whose shell is `root` that talks to the daemon `daemon`, asking `ss` for the connections (the parent-child tree where it is not there). `restart` reads this when the `codex` it found by
/// walking up from its own command is the daemon, which is what a command run for a terminal that uses a daemon has above it. Nothing when the pane has no such terminal, or two.
pub fn terminal_of_daemon(procs: &[ProcInfo], daemon: u32, root: u32) -> Option<u32> {
    let peers = if needs_peers(procs) {
        unix_peers(&peer_candidates(procs)).unwrap_or_default()
    } else {
        UnixPeers::new()
    };
    terminal_of(procs, &peers, daemon, root)
}

/// A directory as a place on disk: symlinks resolved where they can be, the path as given where they cannot (a deleted directory), so the two spellings of one directory compare equal.
fn place_of(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::test_support::proc_info;

    const META: &str = r#"{"timestamp":"2026-08-21T18:16:00.375Z","type":"session_meta","payload":{"id":"01a02588-fc7c","timestamp":"2026-08-21T18:15:29.669Z","cwd":"/home/user/site","originator":"codex-tui","cli_version":"0.149.0","thread_source":"user"}}"#;

    #[test]
    fn the_first_line_is_read_only_when_it_was_written_whole() {
        let dir = TempDir::new("codex-first").expect("a directory");
        let file = dir.path.join("rollout-a.jsonl");
        // Failing example: the newline is not written yet (a session that has just started), so nothing is read and nothing is cached.
        fs::write(&file, META).unwrap();
        let mut reader = CodexReader::new(None);
        assert_eq!(first_line(&file), None);
        assert!(reader.cached_meta(&file).is_none());
        assert!(reader.metas.is_empty());
        // Passing example: once the line is complete it is read, and then remembered.
        fs::write(&file, format!("{META}\nsecond line\n")).unwrap();
        assert_eq!(first_line(&file).as_deref(), Some(META));
        let meta = reader.cached_meta(&file).expect("a meta");
        assert_eq!(
            (meta.thread_id.as_str(), meta.cwd.as_str()),
            ("01a02588-fc7c", "/home/user/site")
        );
        assert_eq!(reader.metas.len(), 1);
    }

    #[test]
    fn the_tail_is_cached_by_size_and_the_model_is_carried_over() {
        let dir = TempDir::new("codex-tip").expect("a directory");
        let file = dir.path.join("rollout-a.jsonl");
        let turn =
            r#"{"timestamp":"2026-08-21T18:32:00.000Z","type":"turn_context","payload":{"model":"gpt-6-astra"}}"#;
        let started =
            r#"{"timestamp":"2026-08-21T18:32:01.000Z","type":"event_msg","payload":{"type":"task_started"}}"#;
        fs::write(&file, format!("{turn}\n")).unwrap();
        let mut reader = CodexReader::new(None);
        assert_eq!(reader.cached_tip(&file).model.as_deref(), Some("gpt-6-astra"));
        // A long turn pushes the model out of the window: the new read has no model, and the old one is kept.
        let filler = "x".repeat(TAIL_BYTES as usize);
        fs::write(&file, format!("{turn}\n{filler}\n{started}\n")).unwrap();
        let tip = reader.cached_tip(&file);
        assert_eq!(
            (tip.status.as_str(), tip.model.as_deref()),
            ("busy", Some("gpt-6-astra"))
        );
    }

    #[test]
    fn the_fallback_model_goes_from_the_command_line_to_the_profile_to_the_base_config() {
        let dir = TempDir::new("codex-config").expect("a directory");
        fs::write(dir.path.join("config.toml"), "model = \"base-model\"\n").unwrap();
        fs::write(dir.path.join("work.config.toml"), "model = \"work-model\"\n").unwrap();
        let mut reader = CodexReader::new(Some(dir.path.clone()));
        // The strongest evidence wins, and a profile without a model falls through to the base file.
        assert_eq!(
            reader.fallback_model("codex -m cli-model -p work").as_deref(),
            Some("cli-model")
        );
        assert_eq!(reader.fallback_model("codex -p work").as_deref(), Some("work-model"));
        assert_eq!(reader.fallback_model("codex -p missing").as_deref(), Some("base-model"));
        assert_eq!(reader.fallback_model("codex").as_deref(), Some("base-model"));
        // Failing example: no home, and no model on the command line: nothing is invented.
        assert_eq!(CodexReader::new(None).fallback_model("codex"), None);
        // A config that appears later is noticed (the cache is keyed by the modification time).
        let empty = TempDir::new("codex-empty").expect("a directory");
        let mut late = CodexReader::new(Some(empty.path.clone()));
        assert_eq!(late.fallback_model("codex"), None);
        fs::write(empty.path.join("config.toml"), "model = \"later\"\n").unwrap();
        assert_eq!(late.fallback_model("codex").as_deref(), Some("later"));
    }

    #[test]
    fn a_process_holding_a_rollout_open_is_a_session_and_a_subagent_rollout_is_not() {
        let dir = TempDir::new("codex-open").expect("a directory");
        let sessions = dir.path.join(".codex/sessions/2026/08/21");
        fs::create_dir_all(&sessions).unwrap();
        let human = sessions.join("rollout-human.jsonl");
        let sub = sessions.join("rollout-sub.jsonl");
        fs::write(&human, format!("{META}\n")).unwrap();
        fs::write(
            &sub,
            format!(
                "{}\n",
                META.replace("\"thread_source\":\"user\"", "\"thread_source\":\"subagent\"")
                    .replace("01a02588-fc7c", "sub")
            ),
        )
        .unwrap();
        // A process of its own holds both files open, and the reader looks at that pid's /proc/<pid>/fd. This test's own process is not used: the tests of this binary run in parallel, and what another one has open in
        // this process at that moment (a rollout it is writing) would be read as ours.
        if !Path::new("/proc/self/fd").is_dir() {
            crate::not_run::tool("/proc", "the threads a process holds");
            return;
        }
        let mut process = holder(&[&human, &sub]);
        let mut reader = CodexReader::new(None);
        let held = reader.held_threads(process.id());
        let _ = process.kill();
        let _ = process.wait();
        assert_eq!(
            held.iter()
                .map(|thread| (thread.file.clone(), thread.meta.thread_id.as_str()))
                .collect::<Vec<_>>(),
            [(human, "01a02588-fc7c")]
        );
        // Failing example: a pid that holds nothing open.
        assert!(reader.held_threads(u32::MAX - 1).is_empty());
    }

    /// A process of its own that holds the given files open (the daemon's part), waiting until the kernel shows them.
    fn holder(files: &[&Path]) -> std::process::Child {
        let mut command = std::process::Command::new("sh");
        let redirects: Vec<String> = (3..)
            .zip(files)
            .map(|(fd, _)| format!("{fd}>>\"${}\"", fd - 2))
            .collect();
        command
            .arg("-c")
            .arg(format!("exec {}; exec sleep 60", redirects.join(" ")))
            .arg("sh");
        command.args(files);
        let child = command.spawn().expect("sh");
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while std::time::Instant::now() < until {
            // Until the exec the child still carries copies of what the other tests of this binary have open (they close at the exec), so the descriptors are read only once it is `sh`.
            //
            // The script ends in `exec sleep` so that killing the child kills the sleep too (a sleep started by `sh` would outlive it); the descriptors stay open across that exec.
            let execed = fs::read(format!("/proc/{}/cmdline", child.id()))
                .is_ok_and(|raw| raw.starts_with(b"sh\0-c\0") || raw.starts_with(b"sleep\0"));
            if execed && open_rollouts(child.id()).len() == files.len() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        child
    }

    #[test]
    fn a_terminal_takes_its_thread_from_the_daemon_it_is_connected_to_and_the_daemon_is_not_a_row() {
        if !Path::new("/proc/self/fd").is_dir() {
            crate::not_run::tool("/proc", "the threads a process holds");
            return;
        }
        let dir = TempDir::new("codex-daemon").expect("a directory");
        let sessions = dir.path.join(".codex/sessions/2026/10/16");
        fs::create_dir_all(&sessions).unwrap();
        // A process that holds nothing plays the terminal (not this test's own process, whose descriptors the other tests of this binary also use), so the thread that is its own is the one written with its directory,
        // which is this process's. The daemon is a process of its own that holds that thread and another, whose terminal has ended.
        let here = std::env::current_dir().unwrap();
        let mine = sessions.join("rollout-2026-10-16T00-00-00-mine.jsonl");
        let gone = sessions.join("rollout-2026-10-16T00-00-00-gone.jsonl");
        for (file, id, cwd) in [
            (&mine, "mine", here.display().to_string()),
            (&gone, "gone", "/elsewhere/ended".to_string()),
        ] {
            fs::write(
                file,
                format!(
                    "{}\n",
                    META.replace("01a02588-fc7c", id).replace("/home/user/site", &cwd)
                ),
            )
            .unwrap();
        }
        let mut terminal = holder(&[]);
        let mut daemon = holder(&[&mine, &gone]);
        let (me, server) = (terminal.id(), daemon.id());
        let server_command = "/h/.codex/packages/app-server-daemon/releases/0.162.1/bin/codex app-server --listen unix:// --managed-daemon";
        let mut reader = CodexReader::new(None);
        let chosen_for = |reader: &mut CodexReader, daemon_parent: u32, peers: &UnixPeers| {
            let procs = [
                proc_info(me, 1, "codex"),
                proc_info(server, daemon_parent, server_command),
            ];
            reader.threads_by_terminal(&procs, peers)
        };
        // Passing: connected by the socket, with the daemon started by something else. The daemon is not a terminal, so it has no entry (and no row).
        let connected = UnixPeers::from([(me, std::collections::BTreeSet::from([server]))]);
        let chosen = chosen_for(&mut reader, 1, &connected);
        assert!(
            matches!(&chosen[&me], TerminalThread::Exact(found) if found.meta.thread_id == "mine"),
            "{chosen:?}"
        );
        assert_eq!(chosen.len(), 1);
        // Passing: where `ss` told nothing, a daemon the terminal started is still found. Failing: with neither link, the daemon is nobody's and the terminal has nothing.
        let child = chosen_for(&mut reader, me, &UnixPeers::new());
        assert!(
            matches!(&child[&me], TerminalThread::Exact(found) if found.meta.thread_id == "mine"),
            "{child:?}"
        );
        let unlinked = chosen_for(&mut reader, 1, &UnixPeers::new());
        assert_eq!(unlinked[&me], TerminalThread::Nothing);
        // The row's pid is the terminal's, and there is one row for the two threads the daemon holds.
        let procs = [proc_info(me, 1, "codex"), proc_info(server, 1, server_command)];
        let own = std::collections::BTreeSet::new();
        let look = Look {
            now_ms: 0,
            procs: &procs,
            ps_failed: false,
            own: &own,
            panes: &[],
            peers: &connected,
        };
        let rows = reader.read(&look, None);
        assert_eq!(
            rows.iter()
                .map(|row| (row.pid, row.session_id.as_deref().unwrap_or("")))
                .collect::<Vec<_>>(),
            [(me, "mine")]
        );
        for process in [&mut daemon, &mut terminal] {
            let _ = process.kill();
            let _ = process.wait();
        }
    }
}
