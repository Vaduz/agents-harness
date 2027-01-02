//! Finding the live Claude Code sessions on the filesystem.
//!
//! Two sources, both written by the CLI itself: `~/.claude/sessions/<pid>.json` (pid, cwd, name, state) and `~/.claude/projects/<slug>/<sessionId>.jsonl` (the conversation; only its **tail** is read, for the
//! model and how much context the last reply carried). A json file existing does not mean the session is alive: the files of sessions that died stay behind, and over the months a watch runs their pids come
//! round again, so three things have to agree before a row is drawn (`is_live_session` weighs them; this gathers the evidence). The row never reads the transcript whole: one of them passes 1.7 MB and this runs every
//! second (the activity bar does read it, once and then only what was appended: `crates/agents-harness/src/watch/io/sessions/activity.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::Look;
use super::activity::ActivityBars;
use crate::stamp::Stamp;
use crate::watch::core::ps::ProcInfo;
use crate::watch::core::sessions::activity::record::Cli;
use crate::watch::core::sessions::claude::{
    AgentSessionRecord, PidEvidence, RowExtra, TranscriptTip, claude_resume_command, is_interactive_session,
    is_live_session, parse_agent_session, to_session_row, transcript_slugs, transcript_tip,
};
use crate::watch::core::sessions::unrecorded::{
    TextVerdict, Unrecorded, is_interactive_claude_argv, is_interactive_claude_command, judge_claude_command_text,
    unrecorded_session_row,
};
use crate::watch::core::tmux_panes::placement;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::file_window::{file_size, read_tail};
use crate::watch::io::processes::{agent_role, is_signalable, proc_cmdline, proc_cwd, proc_start_ticks, uptime_by_pid};

/// How much of the transcript's tail to read. One recent reply is all this needs.
const TRANSCRIPT_TAIL_BYTES: u64 = 256 * 1024;

/// Reads `~/.claude/sessions/*.json`. Anything unreadable or malformed is skipped in silence. The same directory also holds `<pid>.<hex>.key`, so the extension decides.
pub fn read_session_records(dir: &Path) -> Vec<AgentSessionRecord> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .filter_map(|raw| parse_agent_session(&raw))
        .collect()
}

/// The session records, each kept with the `Stamp` of the file it was read from and when, so that a look reads and parses only the files that changed (or were too new to trust, `stamp`). A file that is gone is
/// dropped; one that was read and is not a record is remembered as that; one that could not be read is not remembered, so the next look reads it again. The list is what `read_session_records` gives for the same directory
/// (the same files, in the same order). Only the watch uses this: the other readers of the sessions read the files each time.
#[derive(Default)]
pub struct RecordCache {
    files: HashMap<PathBuf, (Stamp, SystemTime, Option<AgentSessionRecord>)>,
    /// How many files were read, for the tests.
    #[cfg(test)]
    pub reads: usize,
}

impl RecordCache {
    pub fn read(&mut self, dir: &Path) -> Vec<AgentSessionRecord> {
        let Ok(entries) = fs::read_dir(dir) else {
            self.files.clear();
            return Vec::new();
        };
        let mut found: Vec<(PathBuf, Stamp)> = entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|entry| Some((entry.path(), Stamp::of(&entry.metadata().ok()?))))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let mut records = Vec::new();
        let mut kept = HashMap::new();
        for (path, stamp) in found {
            let record = match self.files.remove(&path) {
                Some((known, read_at, record)) if known.unchanged(read_at, &stamp) => Some((known, read_at, record)),
                _ => {
                    #[cfg(test)]
                    {
                        self.reads += 1;
                    }
                    let read_at = SystemTime::now();
                    fs::read_to_string(&path)
                        .ok()
                        .map(|raw| (stamp, read_at, parse_agent_session(&raw)))
                }
            };
            if let Some((stamp, read_at, record)) = record {
                records.extend(record.clone());
                kept.insert(path, (stamp, read_at, record));
            }
        }
        self.files = kept;
        records
    }
}

/// Why one session file did not give a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// The file is missing, cannot be read, or is not a JSON object.
    Unreadable,
    /// It is an object, but it has no readable pid or no session id, so it is not a session.
    NotASession,
}

/// Reads the one file `<dir>/<pid>.json`. The path is the same one `read_session_records` lists, so the two cannot disagree about what a record is.
pub fn read_session_record(dir: &Path, pid: u32) -> Result<AgentSessionRecord, RecordError> {
    let raw = fs::read_to_string(dir.join(format!("{pid}.json"))).map_err(|_| RecordError::Unreadable)?;
    if !serde_json::from_str::<serde_json::Value>(&raw).is_ok_and(|value| value.is_object()) {
        return Err(RecordError::Unreadable);
    }
    parse_agent_session(&raw).ok_or(RecordError::NotASession)
}

/// For each record, whether its session really is still running. What counts as still running is `is_live_session`; this gathers the three pieces of evidence it reads. It answers per record, not
/// per pid, because a stale file and a live one can name the same pid (the stale one's `procStart` differs).
pub fn live_flags(records: &[AgentSessionRecord], procs: &[ProcInfo], ps_failed: bool) -> Vec<bool> {
    let commands: BTreeMap<u32, &str> = procs.iter().map(|proc| (proc.pid, proc.command.as_str())).collect();
    records
        .iter()
        .map(|record| {
            let signalable = is_signalable(record.pid);
            let evidence = PidEvidence {
                signalable,
                // A file read per record, and there are dozens of dead ones, so `/proc` is only opened for a pid that answered the cheaper check first.
                proc_start_ticks: if signalable { proc_start_ticks(record.pid) } else { None },
                command: commands.get(&record.pid).map(|command| (*command).to_string()),
                ps_failed,
            };
            is_live_session(record, &evidence)
        })
        .collect()
}

/// The pids whose session really is still running (`live_flags`, folded to pids).
fn live_pids(records: &[AgentSessionRecord], procs: &[ProcInfo], ps_failed: bool) -> BTreeSet<u32> {
    records
        .iter()
        .zip(live_flags(records, procs, ps_failed))
        .filter(|(_, live)| *live)
        .map(|(record, _)| record.pid)
        .collect()
}

/// Where the transcript of `session_id` is under the project directory of `cwd`. `claude_home` is `~/.claude` (the directory that holds `projects` and `sessions`). None if the file is not there.
/// The conversation is looked for under that cwd only, so a clone's conversation is never found through another clone's directory.
pub fn transcript_file(claude_home: &Path, cwd: &str, session_id: &str) -> Option<PathBuf> {
    let projects = claude_home.join("projects");
    transcript_slugs(cwd)
        .into_iter()
        .map(|slug| projects.join(slug).join(format!("{session_id}.jsonl")))
        .find(|path| file_size(path).is_some())
}

/// The transcripts of the project directory of `cwd`: the file stem (the conversation id as the file is named) and the time it was last written, in milliseconds. Only `<name>.jsonl` files of more than zero bytes are listed
/// (the directories beside them hold the files of subagents and are not conversations). Nothing if the directory is not there.
pub fn transcripts_of(claude_home: &Path, cwd: &str) -> Vec<(String, i64)> {
    let projects = claude_home.join("projects");
    let Some(dir) = transcript_slugs(cwd)
        .into_iter()
        .map(|slug| projects.join(slug))
        .find(|dir| dir.is_dir())
    else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let stem = path.file_stem()?.to_str()?.to_string();
            let meta = entry.metadata().ok()?;
            let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
            (path.extension().is_some_and(|ext| ext == "jsonl") && meta.is_file() && meta.len() > 0)
                .then(|| (stem, i64::try_from(modified.as_millis()).unwrap_or(0)))
        })
        .collect()
}

/// The reader of the Claude sessions, with the transcript cache. The key is the file's size: a conversation that has not grown gives the same answer.
pub struct ClaudeReader {
    home: Option<PathBuf>,
    tips: HashMap<PathBuf, (u64, TranscriptTip)>,
    /// Some for the watch only (`with_record_cache`).
    records: Option<RecordCache>,
}

impl ClaudeReader {
    pub fn new(home: Option<PathBuf>) -> ClaudeReader {
        ClaudeReader {
            home,
            tips: HashMap::new(),
            records: None,
        }
    }

    /// The session records in `dir`: through the cache when the reader has one (the watch), else read from the files each time.
    fn records_in(&mut self, dir: &Path) -> Vec<AgentSessionRecord> {
        match self.records.as_mut() {
            Some(cache) => cache.read(dir),
            None => read_session_records(dir),
        }
    }

    /// How many files the cache has read, or None when the reader has no cache.
    #[cfg(test)]
    fn cache_reads(&self) -> Option<usize> {
        self.records.as_ref().map(|cache| cache.reads)
    }

    /// Makes the reads of the session records go through a `RecordCache`. The watch asks for it; the readers of `harness message` and the hooks do not.
    pub fn with_record_cache(mut self) -> ClaudeReader {
        self.records = Some(RecordCache::default());
        self
    }

    /// Where the transcript is. The project directory is the cwd with its separators replaced, and which replacement Claude Code used is told by which directory exists.
    fn transcript_path(&self, cwd: &str, session_id: &str) -> Option<PathBuf> {
        transcript_file(self.home.as_deref()?, cwd, session_id)
    }

    /// The model and the context size, re-read only when the file has grown.
    fn cached_tip(&mut self, file: &Path) -> TranscriptTip {
        let Some(size) = file_size(file) else {
            return TranscriptTip::default();
        };
        if let Some((cached_size, tip)) = self.tips.get(file)
            && *cached_size == size
        {
            return tip.clone();
        }
        let tip = transcript_tip(&read_tail(file, TRANSCRIPT_TAIL_BYTES));
        self.tips.insert(file.to_path_buf(), (size, tip.clone()));
        tip
    }

    /// The live interactive sessions as rows, with the watcher's own marked. With `bars` given, the transcript of each is also read for its activity bar (None for `harness sessions`, which has no bars).
    pub fn read(&mut self, look: &Look, mut bars: Option<&mut ActivityBars>) -> Vec<AgentSessionRow> {
        let Some(home) = self.home.clone() else {
            return Vec::new();
        };
        let all_records = self.records_in(&home.join("sessions"));
        let alive = live_pids(&all_records, look.procs, look.ps_failed);
        let mut rows = Vec::new();
        let mut files = BTreeSet::new();
        for record in all_records
            .iter()
            .filter(|record| alive.contains(&record.pid) && is_interactive_session(record))
        {
            let transcript = self.transcript_path(&record.cwd, &record.session_id);
            let tip = match &transcript {
                Some(file) => {
                    files.insert(file.clone());
                    if let Some(bars) = bars.as_deref_mut() {
                        bars.record(Cli::Claude, record.pid, file, look.now_ms);
                    }
                    self.cached_tip(file)
                }
                None => TranscriptTip::default(),
            };
            let place = placement(look.panes, look.procs, record.pid);
            rows.push(to_session_row(
                record,
                look.now_ms,
                RowExtra {
                    tip,
                    is_self: look.own.contains(&record.pid),
                    pane: place.pane,
                    restartable: place.restartable,
                    // `--resume` is what reads that file, so offering to restart a session without one leaves nothing behind in the pane but a CLI error.
                    resume: transcript
                        .as_deref()
                        .is_some_and(|file| file_size(file).unwrap_or(0) > 0)
                        .then(|| claude_resume_command(&record.session_id)),
                    role: agent_role(record.pid),
                },
            ));
        }
        self.tips.retain(|file, _| files.contains(file));
        if let Some(bars) = bars {
            bars.retain_records(Cli::Claude, &files);
        }
        // A process that has a live record of any kind (the programmatic `sdk-cli` ones included) is not "a session with no record".
        rows.extend(unrecorded_claude_sessions(look, &alive));
        rows
    }
}

/// Whether a process is an interactive `claude` session. The text decides first; only where it cannot tell (a print word is in it) are the arguments of that one process read, and where they cannot be read (no `/proc`, or the process
/// ended) the text decides by the position of the print word.
fn is_interactive_session_process(proc: &ProcInfo) -> bool {
    match judge_claude_command_text(&proc.command) {
        TextVerdict::Session => true,
        TextVerdict::NotSession => false,
        TextVerdict::CannotTell => {
            let argv = proc_cmdline(proc.pid);
            if argv.is_empty() {
                is_interactive_claude_command(&proc.command)
            } else {
                is_interactive_claude_argv(&argv)
            }
        }
    }
}

/// The live `claude` processes the CLI wrote no session record for.
///
/// These are real sessions spending real quota, and without them a section that promises every live session on the machine under-reports (see `core::sessions::unrecorded` for why they have no record and why their
/// cells are empty). Anything the watcher started itself is left out: `claude -p "hi"` opens a quota window and `claude update` installs a release, and neither is somebody's session.
fn unrecorded_claude_sessions(look: &Look, recorded: &BTreeSet<u32>) -> Vec<AgentSessionRow> {
    let found: Vec<&ProcInfo> = look
        .procs
        .iter()
        .filter(|proc| !recorded.contains(&proc.pid) && is_interactive_session_process(proc))
        .collect();
    if found.is_empty() {
        return Vec::new();
    }
    let uptimes = uptime_by_pid(&found.iter().map(|proc| proc.pid).collect::<Vec<_>>());
    found
        .into_iter()
        .map(|proc| {
            unrecorded_session_row(Unrecorded {
                pid: proc.pid,
                cwd: proc_cwd(proc.pid).map(|cwd| cwd.display().to_string()),
                started_seconds_ago: uptimes.get(&proc.pid).copied(),
                is_self: look.own.contains(&proc.pid),
                role: agent_role(proc.pid),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn record_json(pid: u32, session: &str, cwd: &str, extra: &str) -> String {
        format!(
            r#"{{"pid":{pid},"sessionId":"{session}","cwd":"{cwd}","status":"idle","statusUpdatedAt":5,"entrypoint":"cli"{extra}}}"#
        )
    }

    #[test]
    fn the_records_are_the_json_files_only_and_a_broken_one_is_skipped() {
        let dir = TempDir::new("claude-sessions").expect("a directory");
        fs::write(dir.path.join("11.json"), record_json(11, "a", "/x", "")).unwrap();
        fs::write(dir.path.join("12.json"), "not json").unwrap();
        fs::write(dir.path.join("13.abcdef.key"), record_json(13, "b", "/x", "")).unwrap();
        fs::write(dir.path.join("14.json"), r#"{"pid":14}"#).unwrap();
        let records = read_session_records(&dir.path);
        assert_eq!(records.iter().map(|record| record.pid).collect::<Vec<_>>(), [11]);
        // Failing example: a directory that is not there.
        assert!(read_session_records(&dir.path.join("none")).is_empty());
    }

    /// Sets the modification time of `path` to an hour ago, so that the stamp of the file is trusted.
    fn age(path: &Path) {
        let hour_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
    }

    #[test]
    fn the_cached_records_are_the_same_list_and_only_a_changed_file_is_read() {
        let dir = TempDir::new("claude-cache").expect("a directory");
        let mut cache = RecordCache::default();
        // A directory that is not there.
        assert!(cache.read(&dir.path.join("none")).is_empty());
        for pid in 1..=200 {
            fs::write(dir.path.join(format!("{pid}.json")), record_json(pid, "a", "/x", "")).unwrap();
        }
        fs::write(dir.path.join("300.json"), "not json").unwrap();
        fs::write(dir.path.join("301.abcdef.key"), record_json(301, "b", "/x", "")).unwrap();
        // The ones that were written long ago are trusted; a file written a moment ago is read again until it is old enough.
        let old = |pid: u32| age(&dir.path.join(format!("{pid}.json")));
        (1..=200).for_each(old);
        old(300);
        assert_eq!(cache.read(&dir.path), read_session_records(&dir.path));
        let first = cache.reads;
        assert_eq!(first, 201);
        // Passing example: nothing changed, nothing is read (a record that is not one included).
        assert_eq!(cache.read(&dir.path), read_session_records(&dir.path));
        assert_eq!(cache.reads, first);
        // Failing examples: a file that changed, a new file, and a file that is gone follow on the next look.
        fs::write(dir.path.join("5.json"), record_json(5, "changed-session", "/y", "")).unwrap();
        fs::write(dir.path.join("201.json"), record_json(201, "new", "/x", "")).unwrap();
        fs::remove_file(dir.path.join("7.json")).unwrap();
        fs::write(dir.path.join("300.json"), record_json(300, "fixed", "/x", "")).unwrap();
        let after = cache.read(&dir.path);
        assert_eq!(after, read_session_records(&dir.path));
        assert_eq!(cache.reads, first + 3);
        assert!(
            after
                .iter()
                .any(|record| record.pid == 5 && record.session_id == "changed-session")
        );
        assert!(after.iter().any(|record| record.pid == 300));
        assert!(!after.iter().any(|record| record.pid == 7));
    }

    #[test]
    fn only_a_reader_that_asked_for_the_cache_remembers_the_records() {
        let dir = TempDir::new("claude-cache").expect("a directory");
        let sessions = dir.path.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        fs::write(sessions.join("11.json"), record_json(11, "a", "/x", "")).unwrap();
        age(&sessions.join("11.json"));
        // Failing example: the default reader (`harness message`, the hooks) reads the files each time and has no cache.
        let mut plain = ClaudeReader::new(Some(dir.path.clone()));
        assert_eq!(plain.records_in(&sessions).len(), 1);
        fs::write(sessions.join("11.json"), record_json(11, "b", "/x", "")).unwrap();
        age(&sessions.join("11.json"));
        assert_eq!(plain.records_in(&sessions)[0].session_id, "b");
        assert_eq!(plain.cache_reads(), None);
        // Passing example: the reader that asked for it remembers an unchanged file.
        let mut cached = ClaudeReader::new(Some(dir.path.clone())).with_record_cache();
        cached.records_in(&sessions);
        cached.records_in(&sessions);
        assert_eq!(cached.cache_reads(), Some(1));
    }

    #[test]
    fn a_rewrite_of_the_same_size_inside_one_step_of_the_clock_is_not_missed() {
        let dir = TempDir::new("claude-cache").expect("a directory");
        let path = dir.path.join("11.json");
        let status = |text: &str| record_json(11, "a", "/x", "").replace("idle", text);
        let mut cache = RecordCache::default();
        fs::write(&path, status("idle")).unwrap();
        assert_eq!(cache.read(&dir.path)[0].status.as_deref(), Some("idle"));
        // `busy` and `idle` are of one length, and the file was written a moment ago.
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        fs::write(&path, status("busy")).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(before)
            .unwrap();
        assert_eq!(cache.read(&dir.path)[0].status.as_deref(), Some("busy"));
    }

    #[test]
    fn a_file_that_could_not_be_read_is_read_again_and_one_that_is_not_a_record_is_not() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new("claude-cache").expect("a directory");
        let (good, bad) = (dir.path.join("11.json"), dir.path.join("12.json"));
        fs::write(&good, record_json(11, "a", "/x", "")).unwrap();
        fs::write(&bad, "not json").unwrap();
        age(&good);
        age(&bad);
        fs::set_permissions(&good, fs::Permissions::from_mode(0o000)).unwrap();
        let mut cache = RecordCache::default();
        if fs::read_to_string(&good).is_ok() {
            crate::not_run::case(crate::not_run::READS_ANY_MODE, "a record that cannot be read");
            return;
        }
        // Failing example: the read fails, so there is no row for now.
        assert!(cache.read(&dir.path).is_empty());
        assert_eq!(cache.reads, 2);
        // The next look reads the one that failed again, and not the one that was read and is not a record.
        fs::set_permissions(&good, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(cache.read(&dir.path).len(), 1);
        assert_eq!(cache.reads, 3);
    }

    #[test]
    fn one_record_is_read_by_pid_and_what_is_not_a_record_says_why() {
        let dir = TempDir::new("claude-one").expect("a directory");
        fs::write(
            dir.path.join("11.json"),
            record_json(11, "a", "/x", r#","tmux":"t:@1.%2""#),
        )
        .unwrap();
        fs::write(dir.path.join("12.json"), "not json").unwrap();
        fs::write(dir.path.join("13.json"), "[]").unwrap();
        fs::write(dir.path.join("14.json"), r#"{"pid":14}"#).unwrap();
        // Passing example: a whole record, with its tmux field.
        let record = read_session_record(&dir.path, 11).expect("a record");
        assert_eq!(
            (record.session_id.as_str(), record.tmux.as_deref()),
            ("a", Some("t:@1.%2"))
        );
        // Failing examples: a file that is not there, not JSON, not an object (all unreadable), and an object with no session id.
        assert_eq!(read_session_record(&dir.path, 99), Err(RecordError::Unreadable));
        assert_eq!(read_session_record(&dir.path, 12), Err(RecordError::Unreadable));
        assert_eq!(read_session_record(&dir.path, 13), Err(RecordError::Unreadable));
        assert_eq!(read_session_record(&dir.path, 14), Err(RecordError::NotASession));
    }

    #[test]
    fn liveness_is_answered_per_record_so_a_stale_file_naming_a_live_pid_is_dead() {
        // This test process stands in for the live session: its pid is signalable and its start time can be read; `ps` is given as a row for it.
        let pid = std::process::id();
        let ticks = proc_start_ticks(pid).expect("the start time of this process");
        let record_of = |proc_start: Option<&str>| {
            let mut record = parse_agent_session(&record_json(pid, "s", "/x", "")).unwrap();
            record.proc_start = proc_start.map(str::to_string);
            record
        };
        let row = |command: &str| ProcInfo {
            pid,
            ppid: 1,
            command: command.to_string(),
            pgid: None,
            sid: None,
        };
        let records = [record_of(Some(&ticks)), record_of(Some("1")), record_of(None)];
        // Passing example: the same start time as the process; a record with no start time is left to the other two checks.
        // Failing example: another start time (a file of a session that died and whose pid came round again).
        assert_eq!(
            live_flags(&records, &[row("/bin/sh /work/bin/claude")], false),
            [true, false, true]
        );
        // Failing example: the pid is now something that is not the CLI. A `ps` that failed outright waives that check; a pid with no `ps` row does not.
        assert_eq!(live_flags(&records, &[row("sleep 60")], false), [false, false, false]);
        assert_eq!(live_flags(&records, &[], false), [false, false, false]);
        assert_eq!(live_flags(&records, &[], true), [true, false, true]);
    }

    #[test]
    fn a_session_whose_pid_is_a_live_claude_is_listed_and_a_dead_pid_is_not() {
        // The live process is a real child of the test: a script named `claude` that waits, so `ps` shows a command whose last segment is `claude`.
        let dir = TempDir::new("claude-live").expect("a directory");
        let home = dir.path.join("home");
        fs::create_dir_all(home.join("sessions")).unwrap();
        let bin = dir.path.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let fake = bin.join("claude");
        crate::process::test_exec::write_exec(&fake, "#!/bin/sh\nwhile :; do sleep 1; done\n");
        let mut child = std::process::Command::new(&fake).spawn().expect("a child");
        let live = child.id();
        crate::test_support::wait_for_command_line(live);
        // A pid that cannot exist for the dead record.
        let dead = u32::MAX - 7;
        fs::write(
            home.join("sessions").join(format!("{live}.json")),
            record_json(live, "live-session", "/work/site", ""),
        )
        .unwrap();
        fs::write(
            home.join("sessions").join(format!("{dead}.json")),
            record_json(dead, "dead-session", "/work/old", ""),
        )
        .unwrap();
        let mut reader = ClaudeReader::new(Some(home));
        let procs_for = |reader: &mut ClaudeReader| {
            let mut ps = crate::watch::io::processes::PsReader::new();
            let snapshot = ps.snapshot();
            let own = BTreeSet::new();
            let look = Look {
                now_ms: 10_000,
                procs: &snapshot.procs,
                ps_failed: snapshot.error.is_some(),
                own: &own,
                panes: &[],
                peers: &crate::watch::core::unix_sockets::UnixPeers::new(),
            };
            reader.read(&look, None)
        };
        let skip_without_ps =
            crate::process::timed::run(Path::new("ps"), &["-A", "-o", "pid="], Path::new("."), 5).is_err();
        if skip_without_ps {
            let _ = child.kill();
            let _ = child.wait();
        } else {
            let rows = procs_for(&mut reader);
            let _ = child.kill();
            let _ = child.wait();
            let found: Vec<(&str, Option<&str>)> = rows
                .iter()
                .map(|row| (row.name.as_str(), row.session_id.as_deref()))
                .collect();
            assert!(
                rows.iter()
                    .any(|row| row.pid == live && row.session_id.as_deref() == Some("live-session") && !row.unrecorded),
                "{found:?}"
            );
            assert!(rows.iter().all(|row| row.pid != dead), "{found:?}");
            let row = rows.iter().find(|row| row.pid == live).unwrap();
            assert_eq!(
                (row.cwd.as_str(), row.status.as_str(), row.idle_seconds),
                ("/work/site", "idle", Some(10))
            );
            // No transcript exists, so there is nothing to resume.
            assert_eq!((row.resume.as_deref(), row.model.as_deref()), (None, None));
        }
    }

    #[test]
    fn the_transcript_tip_is_read_from_the_tail_and_cached_by_size() {
        let dir = TempDir::new("claude-tip").expect("a directory");
        let home = dir.path.join("home");
        let project = home.join("projects").join("-work-site");
        fs::create_dir_all(&project).unwrap();
        let file = project.join("abc.jsonl");
        let reply = r#"{"type":"assistant","message":{"model":"claude-opus-5","usage":{"input_tokens":1,"cache_creation_input_tokens":2,"cache_read_input_tokens":3}}}"#;
        fs::write(&file, format!("{reply}\n")).unwrap();
        let mut reader = ClaudeReader::new(Some(home));
        assert_eq!(reader.transcript_path("/work/site", "abc"), Some(file.clone()));
        assert_eq!(reader.transcript_path("/work/site", "other"), None);
        let first = reader.cached_tip(&file);
        assert_eq!(
            (first.model.as_deref(), first.context_tokens),
            (Some("claude-opus-5"), Some(6))
        );
        // A file with the same size answers from the cache even when the content differs (the key is the size), and a file that has grown is read again.
        let same_size = reply.replace("\"input_tokens\":1", "\"input_tokens\":9");
        fs::write(&file, format!("{same_size}\n")).unwrap();
        assert_eq!(reader.cached_tip(&file).context_tokens, Some(6));
        fs::write(&file, format!("{same_size}\n{same_size}\n")).unwrap();
        assert_eq!(reader.cached_tip(&file).context_tokens, Some(14));
    }
}
