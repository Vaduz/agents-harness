//! Reading a conversation record for its activity, once whole and then only what was appended.
//!
//! The first look at a record reads it from the start (the largest on this machine is 47 MB for Claude and 90 MB for Codex), because the bar reaches back hours and the lines that say when the session worked
//! are all over the file. Every look after that reads from where the last one stopped: the key is the size, as with the tails the readers already cache, so a record that has not grown costs one `stat`. Only whole
//! lines are taken in; a line still being written is left for the next look. A record that got shorter (replaced, or rewritten) is read again from the start. **It only reads**: nothing is written, and a record
//! is read only for a session that is alive.
//!
//! `ActivityBars` is the one holder of the readers of both CLIs and of the table of bars by pid, so the Claude and Codex readers do not each keep a copy of it; they only say which record is which pid's. The length of a
//! tick is worked out once, in `ActivityReader`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::watch::core::sessions::activity::{
    record::{Cli, Tally, read_claude_line, read_codex_line},
    ticks::{SessionActivity, tick_ms_of},
};
use crate::watch::io::file_window::file_size;

/// What is known of one record: how far it has been read, and what the lines read said.
#[derive(Default)]
struct Followed {
    read_bytes: u64,
    tally: Tally,
}

impl Followed {
    /// Takes in the whole lines appended since the last look. A line that cannot be read says nothing and is passed over.
    fn advance(&mut self, file: &Path, cli: Cli) {
        let Some(size) = file_size(file) else { return };
        if size < self.read_bytes {
            *self = Followed::default();
        }
        if size == self.read_bytes {
            return;
        }
        let Ok(mut handle) = File::open(file) else { return };
        if handle.seek(SeekFrom::Start(self.read_bytes)).is_err() {
            return;
        }
        let mut lines = BufReader::new(handle.take(size - self.read_bytes));
        let mut line = Vec::new();
        loop {
            line.clear();
            match lines.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return,
                Ok(length) => {
                    // The last line has no newline yet: it is still being written.
                    if line.last() != Some(&b'\n') {
                        return;
                    }
                    self.read_bytes += length as u64;
                    let seen = match cli {
                        Cli::Claude => read_claude_line(&line),
                        Cli::Codex => read_codex_line(&line),
                    };
                    if let Some(seen) = seen {
                        self.tally.take(seen);
                    }
                }
            }
        }
    }
}

/// The reader of the records of one CLI's live sessions, with what it has read of each.
struct ActivityReader {
    cli: Cli,
    tick_ms: i64,
    files: HashMap<PathBuf, Followed>,
}

impl ActivityReader {
    /// A reader whose ticks are `tick_minutes` long (`tick_ms_of` says what a value that makes no sense becomes).
    pub fn new(cli: Cli, tick_minutes: u64) -> ActivityReader {
        ActivityReader {
            cli,
            tick_ms: tick_ms_of(tick_minutes),
            files: HashMap::new(),
        }
    }

    /// The seconds in one tick.
    pub fn tick_seconds(&self) -> u64 {
        u64::try_from(self.tick_ms / 1000).unwrap_or(0)
    }

    /// The ticks of the record at `file` as of `now_ms`, after reading what was appended.
    pub fn activity(&mut self, file: &Path, now_ms: i64) -> SessionActivity {
        let tick_seconds = self.tick_seconds();
        let followed = self.files.entry(file.to_path_buf()).or_default();
        followed.advance(file, self.cli);
        SessionActivity {
            tick_seconds,
            ticks: followed.tally.ticks(now_ms, self.tick_ms),
            cut_ms: Some(now_ms),
        }
    }

    /// Forgets the records of sessions that are gone, so a watcher that runs for days does not keep every one it ever saw.
    pub fn retain(&mut self, alive: &BTreeSet<PathBuf>) {
        self.files.retain(|file, _| alive.contains(file));
    }
}

/// The activity bars of every live session, by pid: the two CLIs' record readers and the table of the last look, in one place. The CLI readers (`ClaudeReader` and `CodexReader`) only say which record belongs to which
/// pid; what is read of it, what is forgotten and what a session with no record gets is decided here, once. The rows do not carry the bars (`apply_section` compares rows for its events, and a bar that
/// changes every tick would flood them).
pub struct ActivityBars {
    claude: ActivityReader,
    codex: ActivityReader,
    bars: BTreeMap<u32, SessionActivity>,
}

impl ActivityBars {
    /// Bars whose ticks are `tick_minutes` long (`[watch] session_tick_minutes`).
    pub fn new(tick_minutes: u64) -> ActivityBars {
        ActivityBars {
            claude: ActivityReader::new(Cli::Claude, tick_minutes),
            codex: ActivityReader::new(Cli::Codex, tick_minutes),
            bars: BTreeMap::new(),
        }
    }

    fn reader(&mut self, cli: Cli) -> &mut ActivityReader {
        match cli {
            Cli::Claude => &mut self.claude,
            Cli::Codex => &mut self.codex,
        }
    }

    /// Starts a look: the bars of the last one are dropped.
    pub fn begin(&mut self) {
        self.bars.clear();
    }

    /// Reads what was appended to `file`, the record of the `cli` session `pid`, and keeps its bar for this look.
    pub fn record(&mut self, cli: Cli, pid: u32, file: &Path, now_ms: i64) {
        let bar = self.reader(cli).activity(file, now_ms);
        self.bars.insert(pid, bar);
    }

    /// Forgets the records of the `cli` sessions that are gone: only the `alive` files are kept.
    pub fn retain_records(&mut self, cli: Cli, alive: &BTreeSet<PathBuf>) {
        self.reader(cli).retain(alive);
    }

    /// Ends a look: the bars of pids that have no row are dropped, and a row with no bar (no record to build one from) gets a bar whose ticks say so.
    pub fn end(&mut self, pids: &BTreeSet<u32>) {
        let tick_seconds = self.claude.tick_seconds();
        self.bars.retain(|pid, _| pids.contains(pid));
        for pid in pids {
            self.bars
                .entry(*pid)
                .or_insert_with(|| SessionActivity::none(tick_seconds));
        }
    }

    /// The bars of the last look, by pid.
    pub fn table(&self) -> &BTreeMap<u32, SessionActivity> {
        &self.bars
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::core::sessions::activity::ticks::{MAX_TICKS, Tick};
    use std::io::Write;

    /// 2026-10-16T09:00:00Z, a multiple of 20 minutes.
    const T0: i64 = 1_792_141_200_000;

    fn line(kind: &str, minute: i64) -> String {
        let at = T0 + minute * 60_000;
        let seconds = at / 1000;
        let (hour, min) = ((seconds / 3600) % 24, (seconds / 60) % 60);
        format!(r#"{{"type":"{kind}","timestamp":"2026-10-16T{hour:02}:{min:02}:00.000Z"}}"#)
    }

    fn append(file: &Path, text: &str) {
        let mut handle = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
            .unwrap();
        handle.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn what_is_appended_is_read_and_what_has_not_grown_is_not_read_again() {
        // Passing example: a line appended after the first look changes the tick it falls in, and the bytes read are exactly the file's. Failing example: a look with nothing
        // appended reads nothing, which shows as the same offset.
        let dir = TempDir::new("activity-follow").expect("a directory");
        let file = dir.path.join("a.jsonl");
        append(&file, &format!("{}\n", line("user", 0)));
        let mut reader = ActivityReader::new(Cli::Claude, 20);
        let first = reader.activity(&file, T0 + 50 * 60_000);
        assert_eq!(first.tick_seconds, 1200);
        assert_eq!(first.ticks[MAX_TICKS - 3], Tick::Busy, "09:00–09:20");
        assert_eq!(first.ticks[MAX_TICKS - 2], Tick::Idle, "09:20–09:40");
        let size = std::fs::metadata(&file).unwrap().len();
        assert_eq!(reader.files[&file].read_bytes, size);
        reader.activity(&file, T0 + 50 * 60_000);
        assert_eq!(reader.files[&file].read_bytes, size);
        append(&file, &format!("{}\n", line("assistant", 30)));
        let second = reader.activity(&file, T0 + 50 * 60_000);
        assert_eq!(
            second.ticks[MAX_TICKS - 2],
            Tick::Busy,
            "09:20–09:40 holds the appended line"
        );
        assert_eq!(reader.files[&file].read_bytes, std::fs::metadata(&file).unwrap().len());
    }

    #[test]
    fn a_line_still_being_written_is_left_for_the_next_look() {
        let dir = TempDir::new("activity-partial").expect("a directory");
        let file = dir.path.join("a.jsonl");
        let whole = format!("{}\n", line("user", 0));
        let cut = line("assistant", 30);
        append(&file, &format!("{whole}{}", &cut[..cut.len() - 10]));
        let mut reader = ActivityReader::new(Cli::Claude, 20);
        let ticks = reader.activity(&file, T0 + 50 * 60_000).ticks;
        assert_eq!(
            reader.files[&file].read_bytes,
            whole.len() as u64,
            "only the whole line is taken in"
        );
        assert_eq!(ticks[MAX_TICKS - 2], Tick::Idle);
        append(&file, &format!("{}\n", &cut[cut.len() - 10..]));
        let ticks = reader.activity(&file, T0 + 50 * 60_000).ticks;
        assert_eq!(
            ticks[MAX_TICKS - 2],
            Tick::Busy,
            "the finished line is read at the next look"
        );
    }

    #[test]
    fn a_record_that_got_shorter_is_read_again_from_the_start() {
        let dir = TempDir::new("activity-shrink").expect("a directory");
        let file = dir.path.join("a.jsonl");
        append(&file, &format!("{}\n{}\n", line("user", 0), line("user", 30)));
        let mut reader = ActivityReader::new(Cli::Claude, 20);
        reader.activity(&file, T0 + 50 * 60_000);
        std::fs::write(&file, format!("{}\n", line("user", 30))).unwrap();
        let ticks = reader.activity(&file, T0 + 50 * 60_000).ticks;
        assert_eq!(
            ticks[MAX_TICKS - 3],
            Tick::NoRecord,
            "09:00–09:20 is before the first line of what is there now"
        );
        assert_eq!(ticks[MAX_TICKS - 2], Tick::Busy);
    }

    #[test]
    fn a_record_that_is_not_there_has_no_ticks_and_a_tick_length_that_makes_no_sense_is_the_default() {
        // Failing examples: a file that does not exist, and the lengths 0 and a week.
        let dir = TempDir::new("activity-none").expect("a directory");
        let mut reader = ActivityReader::new(Cli::Claude, 0);
        assert_eq!(reader.tick_seconds(), 1200);
        assert_eq!(ActivityReader::new(Cli::Claude, 7 * 24 * 60).tick_seconds(), 1200);
        assert_eq!(ActivityReader::new(Cli::Claude, 5).tick_seconds(), 300);
        let activity = reader.activity(&dir.path.join("none.jsonl"), T0);
        assert!(activity.ticks.iter().all(|tick| *tick == Tick::NoRecord));
    }

    #[test]
    fn the_bars_of_a_look_are_kept_for_the_rows_that_it_has_and_a_row_with_no_record_gets_a_bar_that_says_so() {
        // Passing example: pid 1 has a record and keeps its bar, pid 2 has a row and no record and gets the NoRecord ticks. Failing example: pid 3 had a bar but has no row in this look, so it is dropped,
        // and `begin` drops what the last look held.
        let dir = TempDir::new("activity-bars").expect("a directory");
        let file = dir.path.join("a.jsonl");
        append(&file, &format!("{}\n", line("user", 0)));
        let mut bars = ActivityBars::new(20);
        bars.begin();
        bars.record(Cli::Claude, 1, &file, T0 + 50 * 60_000);
        bars.record(Cli::Claude, 3, &file, T0 + 50 * 60_000);
        bars.end(&BTreeSet::from([1, 2]));
        let table = bars.table();
        assert_eq!(table.keys().copied().collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(table[&1].tick_seconds, 1200);
        assert_eq!(table[&1].ticks[MAX_TICKS - 3], Tick::Busy);
        assert_eq!(table[&2], SessionActivity::none(1200));
        bars.begin();
        assert!(bars.table().is_empty());
    }

    #[test]
    fn the_records_of_each_cli_are_forgotten_on_their_own() {
        // Failing example: forgetting the Claude records that are gone must not drop the Codex reader's, which are kept by their own file names.
        let dir = TempDir::new("activity-forget").expect("a directory");
        let claude = dir.path.join("c.jsonl");
        let codex = dir.path.join("rollout-c.jsonl");
        append(&claude, &format!("{}\n", line("user", 0)));
        append(&codex, "");
        let mut bars = ActivityBars::new(20);
        bars.record(Cli::Claude, 1, &claude, T0);
        bars.record(Cli::Codex, 2, &codex, T0);
        bars.retain_records(Cli::Claude, &BTreeSet::new());
        assert!(bars.claude.files.is_empty());
        assert_eq!(bars.codex.files.len(), 1);
    }

    #[test]
    fn a_codex_turn_that_has_not_ended_runs_until_now() {
        let dir = TempDir::new("activity-codex").expect("a directory");
        let file = dir.path.join("rollout-a.jsonl");
        let at = |minute: i64, kind: &str| {
            let seconds = (T0 + minute * 60_000) / 1000;
            let (hour, min) = ((seconds / 3600) % 24, (seconds / 60) % 60);
            format!(
                r#"{{"timestamp":"2026-10-16T{hour:02}:{min:02}:00.000Z","type":"event_msg","payload":{{"type":"{kind}"}}}}"#
            )
        };
        append(
            &file,
            &format!(
                "{}\n{}\n{}\n",
                at(0, "task_started"),
                at(10, "task_complete"),
                at(30, "task_started")
            ),
        );
        let mut reader = ActivityReader::new(Cli::Codex, 20);
        let ticks = reader.activity(&file, T0 + 50 * 60_000).ticks;
        assert_eq!(
            ticks[MAX_TICKS - 1],
            Tick::Busy,
            "09:40–10:00 is inside the turn that began at 09:30"
        );
        assert_eq!(ticks[MAX_TICKS - 3], Tick::Busy, "09:00–09:20 holds the first turn");
        // Failing example: with that turn ended at 09:35 the last tick no longer has it.
        append(&file, &format!("{}\n", at(35, "task_complete")));
        let ticks = reader.activity(&file, T0 + 50 * 60_000).ticks;
        assert_eq!(ticks[MAX_TICKS - 1], Tick::Idle);
    }
}
