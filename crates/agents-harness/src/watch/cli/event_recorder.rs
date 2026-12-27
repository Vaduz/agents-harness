//! The watch writes the events log (→ docs/decisions/events.md#watch-は構造を持つイベントの記録を-clone-の外に月ごとのファイルで書く): each session's changes of state, the quota windows' movements, and a sign that the writer is alive.
//!
//! Only one watch on the machine writes (`events::io::store::Writer`); the others try again at each sample and take over when the holder is gone, and a watch that takes over writes the state it finds as a baseline. **What is
//! recorded is decided by the writer's settings** (whether it reads the quota at all, whether it reads the sessions at all), not by the settings of the watches that do not write.
//!
//! A session whose process has a `HOME` other than this watch's is not recorded: `ps` sees the whole machine, so the fake agents of the tests and the sessions of an isolated measurement (→ docs/development.md#実物の-claude-と-codex-をユーザの設定とは別の置き場で測る) would otherwise
//! be written as if they were the user's. Where `/proc` cannot be read (no Linux) the environment of a process cannot be told, and every session is recorded.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::events::core::record::{Body, Lifecycle, QuotaPoint, Record, State};
use crate::events::core::timeline::ALIVE_EVERY_MS;
use crate::events::core::track::{Seen, Tracker};
use crate::events::io::store::Writer;
use crate::msg;
use crate::watch::core::home::{HomeVerdict, Unknown};
use crate::watch::core::types::panel::WatchPanel;
use crate::watch::core::types::quota::QuotaCard;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::processes::home_verdict;

/// How often a taker that has no place tries for it, in milliseconds.
const TAKE_EVERY_MS: i64 = 5_000;

/// How often the files past their time to live are looked for, in milliseconds.
const PRUNE_EVERY_MS: i64 = 6 * 3_600_000;

/// The events log of one `harness watch`.
pub struct EventRecorder {
    enabled: bool,
    keep_days: u64,
    dir: Option<PathBuf>,
    own_home: Option<String>,
    writer: Option<Writer>,
    tracker: Tracker,
    homes: BTreeMap<u32, bool>,
    clones: BTreeMap<String, Option<String>>,
    last_try_ms: Option<i64>,
    last_alive_ms: i64,
    last_prune_ms: i64,
}

impl EventRecorder {
    /// `dir` is where the log lives (None: nowhere to write, so nothing is recorded).
    pub fn new(enabled: bool, keep_days: u64, dir: Option<PathBuf>) -> EventRecorder {
        EventRecorder {
            enabled,
            keep_days,
            dir,
            own_home: std::env::var("HOME").ok(),
            writer: None,
            tracker: Tracker::new(),
            homes: BTreeMap::new(),
            clones: BTreeMap::new(),
            last_try_ms: None,
            last_alive_ms: 0,
            last_prune_ms: 0,
        }
    }

    /// Whether this watch holds the place of the writer.
    #[cfg(test)]
    pub fn is_writer(&self) -> bool {
        self.writer.is_some()
    }

    /// One pass at a sample. Returns the sentence for the screen when files past their time to live were deleted.
    pub fn pass(&mut self, panel: &WatchPanel, now_ms: i64) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let mut said = None;
        if self.writer.is_none() {
            if self.last_try_ms.is_some_and(|last| now_ms - last < TAKE_EVERY_MS) {
                return None;
            }
            self.last_try_ms = Some(now_ms);
            let dir = self.dir.clone()?;
            let writer = Writer::take(&dir).ok().flatten()?;
            // A new place: what was remembered is another writer's, so everything is written as a baseline again.
            self.tracker.forget();
            self.homes.clear();
            writer.append(&[record(now_ms, Body::Watch(Lifecycle::Started))]);
            self.last_alive_ms = now_ms;
            self.last_prune_ms = now_ms;
            said = pruned(&writer, now_ms, self.keep_days);
            self.writer = Some(writer);
        }
        let mut lines = Vec::new();
        if let Some(rows) = panel.sessions.as_deref() {
            let seen = self.seen(rows);
            lines.extend(self.tracker.sessions(&seen, now_ms));
        }
        let points = quota_points(&panel.quotas);
        if !points.is_empty() {
            lines.extend(self.tracker.quotas(&points, now_ms));
        }
        if now_ms - self.last_alive_ms >= ALIVE_EVERY_MS {
            self.last_alive_ms = now_ms;
            lines.push(record(now_ms, Body::Alive));
        }
        if let Some(writer) = &self.writer {
            writer.append(&lines);
            if now_ms - self.last_prune_ms >= PRUNE_EVERY_MS {
                self.last_prune_ms = now_ms;
                said = said.or_else(|| pruned(writer, now_ms, self.keep_days));
            }
        }
        said
    }

    /// The watch is ending: records it, when it holds the place.
    pub fn finish(&mut self, now_ms: i64) {
        if let Some(writer) = self.writer.take() {
            writer.append(&[record(now_ms, Body::Watch(Lifecycle::Stopped))]);
        }
    }

    /// The sessions to record: the ones whose process has this watch's `HOME`, with the clone's directory name.
    fn seen(&mut self, rows: &[AgentSessionRow]) -> Vec<Seen> {
        let live: Vec<u32> = rows.iter().map(|row| row.pid).collect();
        self.homes.retain(|pid, _| live.contains(pid));
        let mut out = Vec::new();
        for row in rows {
            if !self.is_ours(row.pid) {
                continue;
            }
            out.push(Seen {
                pid: row.pid,
                agent: row.agent.clone(),
                session: row.identifier(),
                clone: self.clone_of(&row.cwd),
                cwd: row.cwd.clone(),
                role: row.role.clone(),
                state: State::of_row(&row.status),
            });
        }
        out
    }

    /// Whether the session's process has this watch's `HOME`. A mismatch is remembered; an environment that cannot be read is not (a process that has only just started has none yet), and counts as "not ours" for this sample only.
    fn is_ours(&mut self, pid: u32) -> bool {
        if let Some(known) = self.homes.get(&pid) {
            return *known;
        }
        let verdict = same_home(self.own_home.as_deref(), pid);
        if let Some(known) = verdict {
            self.homes.insert(pid, known);
        }
        verdict.unwrap_or(false)
    }

    /// The directory name of the root of the working tree that holds `cwd`: the form of the `clone` of the tasks log. None for an empty or unreadable cwd.
    fn clone_of(&mut self, cwd: &str) -> Option<String> {
        if cwd.is_empty() {
            return None;
        }
        self.clones
            .entry(cwd.to_string())
            .or_insert_with(|| {
                crate::config::repo_root::find_root_from(Some(Path::new(cwd)))
                    .and_then(|root| root.file_name().map(|name| name.to_string_lossy().to_string()))
            })
            .clone()
    }
}

/// Deletes the files past their time to live and returns the sentence for the screen (None when none was deleted).
fn pruned(writer: &Writer, now_ms: i64, keep_days: u64) -> Option<String> {
    let names = writer.prune(now_ms, keep_days);
    if names.is_empty() {
        return None;
    }
    Some(msg!(
        "watch.events.log_pruned",
        "{keep} 日を過ぎたイベントの記録のファイルを {count} 個消した: {names}",
        keep = keep_days,
        count = names.len(),
        names = names.join(&msg!("watch.events.list_separator", "、"))
    ))
}

fn record(at_ms: i64, body: Body) -> Record {
    Record { at_ms, body }
}

/// Whether the process has the same `HOME` as this watch; None when that cannot be told. The judgement is `core::home` (shared with the list of sessions). Where this process's own environment cannot be read there is no `/proc`,
/// and everything counts as the same (the limit of the decision); every other "cannot tell" is None, which the caller does not write.
fn same_home(own: Option<&str>, pid: u32) -> Option<bool> {
    match home_verdict(own, pid) {
        HomeVerdict::Same | HomeVerdict::CannotTell(Unknown::NoProc) => Some(true),
        HomeVerdict::Different => Some(false),
        HomeVerdict::Ended | HomeVerdict::CannotTell(_) => None,
    }
}

/// The quota windows worth writing: those of a card that was read now and without a failure. A failed or old reading says nothing about the window.
fn quota_points(cards: &[QuotaCard]) -> Vec<QuotaPoint> {
    cards
        .iter()
        .filter(|card| card.error.is_none() && !card.stale && card.fetched_at_ms.is_some())
        .flat_map(|card| {
            card.windows.iter().map(|window| QuotaPoint {
                backend: card.label.to_lowercase(),
                window: window.name.clone(),
                used_percent: window.used_percent,
                resets_at_ms: window.resets_at_ms,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::core::record::{Cause, SessionChange};
    use crate::events::io::store::read;
    use crate::tempdir::TempDir;
    use crate::watch::core::types::quota::QuotaWindowView;
    use crate::watch::io::processes::proc_environ;
    use std::process::{Child, Command, Stdio};

    const NOW: i64 = 1_762_743_600_000;

    /// A process that only sleeps, with the `HOME` the test gives it (None: this process's own).
    struct Sleeper(Child);

    impl Sleeper {
        fn with_home(home: Option<&str>) -> Sleeper {
            let mut command = Command::new("sleep");
            command.arg("30").stdin(Stdio::null());
            if let Some(home) = home {
                command.env("HOME", home);
            }
            let child = command.spawn().unwrap();
            // Wait until /proc shows its environment: it is empty until the exec is done.
            let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
            while std::time::Instant::now() < until {
                if !proc_environ(child.id()).is_empty() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Sleeper(child)
        }

        fn pid(&self) -> u32 {
            self.0.id()
        }
    }

    impl Drop for Sleeper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn row(pid: u32, status: &str, cwd: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.pid = pid;
        row.status = crate::session_status::Status::from_host(Some(status));
        row.cwd = cwd.to_string();
        row.session_id = Some(format!("sid{pid}"));
        row
    }

    fn panel(rows: Vec<AgentSessionRow>) -> WatchPanel {
        let mut panel = WatchPanel::empty(NOW, NOW, None);
        panel.sessions = Some(rows);
        panel
    }

    fn lines(dir: &Path) -> Vec<Record> {
        read(dir, None, None).records
    }

    fn sessions_in(dir: &Path) -> Vec<SessionChange> {
        lines(dir)
            .into_iter()
            .filter_map(|record| match record.body {
                Body::Session(change) => Some(change),
                _ => None,
            })
            .collect()
    }

    fn recorder(scratch: &TempDir) -> (EventRecorder, PathBuf) {
        let dir = scratch.path.join("events");
        (EventRecorder::new(true, 90, Some(dir.clone())), dir)
    }

    #[test]
    fn a_session_with_another_home_is_not_written_and_one_with_this_home_is() {
        let scratch = TempDir::new("agents-harness-recorder-home-").unwrap();
        let (mut events, dir) = recorder(&scratch);
        let ours = Sleeper::with_home(None);
        let fake = Sleeper::with_home(Some("/tmp/another-home"));
        let rows = vec![row(ours.pid(), "idle", "/w/ours"), row(fake.pid(), "idle", "/w/fake")];
        events.pass(&panel(rows), NOW);
        let written = sessions_in(&dir);
        // Passing example: the session of this HOME is written. Failing example: the one of another HOME is not.
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].pid, ours.pid());
        assert_eq!(
            written[0].session.as_deref(),
            Some(&*format!("claude-sid{}", ours.pid()))
        );
        assert_eq!(written[0].cause, Cause::Baseline);
    }

    #[test]
    fn a_session_whose_environment_cannot_be_read_is_not_written() {
        let scratch = TempDir::new("agents-harness-recorder-gone-").unwrap();
        let (mut events, dir) = recorder(&scratch);
        // An exited child that is not yet reaped (a zombie): its pid is held by us, so no other process can own it, and its environment reads as empty, which is not this HOME. No fixed pid number is assumed.
        let mut gone = Command::new("true").spawn().unwrap();
        let stat = format!("/proc/{}/stat", gone.id());
        let mut zombie = false;
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        while std::time::Instant::now() < until {
            zombie = std::fs::read_to_string(&stat).is_ok_and(|text| text.contains(") Z "));
            if zombie {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(zombie, "the exited child did not become a zombie: {stat}");
        assert!(proc_environ(gone.id()).is_empty());
        events.pass(&panel(vec![row(gone.id(), "idle", "/w/x")]), NOW);
        let _ = gone.wait();
        assert!(sessions_in(&dir).is_empty());
    }

    #[test]
    fn a_sample_with_no_change_writes_nothing_and_a_change_writes_one_line() {
        let scratch = TempDir::new("agents-harness-recorder-change-").unwrap();
        let (mut events, dir) = recorder(&scratch);
        let ours = Sleeper::with_home(None);
        events.pass(&panel(vec![row(ours.pid(), "idle", "/w/ours")]), NOW);
        let before = lines(&dir).len();
        events.pass(&panel(vec![row(ours.pid(), "idle", "/w/ours")]), NOW + 1_000);
        assert_eq!(lines(&dir).len(), before, "no change, no line");
        events.pass(&panel(vec![row(ours.pid(), "busy", "/w/ours")]), NOW + 2_000);
        let written = sessions_in(&dir);
        assert_eq!(written.len(), 2);
        assert_eq!(
            (written[1].from, written[1].to, written[1].cause),
            (Some(State::Idle), Some(State::Busy), Cause::Change)
        );
    }

    #[test]
    fn the_clone_is_the_root_of_the_working_tree_that_holds_the_cwd() {
        let scratch = TempDir::new("agents-harness-recorder-clone-").unwrap();
        let (mut events, dir) = recorder(&scratch);
        let clone = scratch.path.join("repo4");
        std::fs::create_dir_all(clone.join(".git")).unwrap();
        std::fs::create_dir_all(clone.join("crates/inner")).unwrap();
        let ours = Sleeper::with_home(None);
        let inside = clone.join("crates/inner").display().to_string();
        events.pass(&panel(vec![row(ours.pid(), "idle", &inside)]), NOW);
        let written = sessions_in(&dir);
        // The last segment of the cwd would be `inner`, which no task of the tasks log is tied to.
        assert_eq!(written[0].clone.as_deref(), Some("repo4"));
        assert_eq!(written[0].cwd, inside);
    }

    #[test]
    fn only_one_recorder_writes_and_the_next_takes_over_with_a_baseline_when_it_ends() {
        let scratch = TempDir::new("agents-harness-recorder-takeover-").unwrap();
        let (mut first, dir) = recorder(&scratch);
        let mut second = EventRecorder::new(true, 90, Some(dir.clone()));
        let ours = Sleeper::with_home(None);
        let rows = || panel(vec![row(ours.pid(), "idle", "/w/ours")]);
        first.pass(&rows(), NOW);
        second.pass(&rows(), NOW);
        assert!(first.is_writer() && !second.is_writer());
        // Failing example: the one without the place writes nothing, so the change is not written twice.
        first.pass(&panel(vec![row(ours.pid(), "busy", "/w/ours")]), NOW + 1_000);
        second.pass(&panel(vec![row(ours.pid(), "busy", "/w/ours")]), NOW + 1_000);
        assert_eq!(sessions_in(&dir).len(), 2);
        first.finish(NOW + 2_000);
        assert!(!first.is_writer());
        // Passing example: after the first ends the second takes the place, writes that it started, and writes the state it finds as a baseline, which is not a start.
        //
        // A child another test has just forked may hold the lock for an instant before it execs, so the second tries again (each try is 5 seconds later by the clock it is given).
        let until = std::time::Instant::now() + crate::test_support::EVENT_LIMIT;
        for attempt in 0.. {
            second.pass(
                &panel(vec![row(ours.pid(), "busy", "/w/ours")]),
                NOW + 10_000 + attempt * 5_000,
            );
            if second.is_writer() || std::time::Instant::now() >= until {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(second.is_writer());
        let causes: Vec<_> = sessions_in(&dir).iter().map(|change| change.cause).collect();
        assert_eq!(causes, [Cause::Baseline, Cause::Change, Cause::Baseline]);
        let kinds: Vec<_> = lines(&dir)
            .iter()
            .filter_map(|record| match &record.body {
                Body::Watch(kind) => Some(*kind),
                _ => None,
            })
            .collect();
        assert_eq!(kinds, [Lifecycle::Started, Lifecycle::Stopped, Lifecycle::Started]);
    }

    fn quota_panel(error: Option<&str>, stale: bool, fetched: Option<i64>, percent: f64) -> WatchPanel {
        let mut panel = WatchPanel::empty(NOW, NOW, None);
        let mut card = crate::test_support::quota_card();
        card.windows = vec![QuotaWindowView {
            name: "5h".into(),
            used_percent: percent,
            resets_at_ms: Some(NOW + 3_600_000),
        }];
        card.error = error.map(str::to_string);
        card.stale = stale;
        card.fetched_at_ms = fetched;
        panel.quotas = vec![card];
        panel
    }

    fn quotas_in(dir: &Path) -> Vec<QuotaPoint> {
        lines(dir)
            .into_iter()
            .filter_map(|record| match record.body {
                Body::Quota(point) => Some(point),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_quota_is_written_when_its_value_moves_and_never_when_the_reading_failed_or_is_old() {
        let scratch = TempDir::new("agents-harness-recorder-quota-").unwrap();
        let (mut events, dir) = recorder(&scratch);
        events.pass(
            &quota_panel(Some("cannot read credentials"), false, Some(NOW), 5.0),
            NOW,
        );
        events.pass(&quota_panel(None, true, Some(NOW), 6.0), NOW + 1_000);
        events.pass(&quota_panel(None, false, None, 7.0), NOW + 2_000);
        assert!(
            quotas_in(&dir).is_empty(),
            "failed, old and never-read readings say nothing"
        );
        events.pass(&quota_panel(None, false, Some(NOW), 8.0), NOW + 3_000);
        events.pass(&quota_panel(None, false, Some(NOW), 8.0), NOW + 4_000);
        events.pass(&quota_panel(None, false, Some(NOW), 9.0), NOW + 5_000);
        let written = quotas_in(&dir);
        assert_eq!(
            written.iter().map(|point| point.used_percent).collect::<Vec<_>>(),
            [8.0, 9.0]
        );
        assert_eq!(written[0].backend, "claude");
    }

    #[test]
    fn a_sign_of_life_is_written_every_five_minutes_and_not_between() {
        let scratch = TempDir::new("agents-harness-recorder-alive-").unwrap();
        let (mut events, dir) = recorder(&scratch);
        let alive_count = |dir: &Path| lines(dir).iter().filter(|record| record.body == Body::Alive).count();
        events.pass(&panel(Vec::new()), NOW);
        events.pass(&panel(Vec::new()), NOW + ALIVE_EVERY_MS - 1);
        assert_eq!(alive_count(&dir), 0);
        events.pass(&panel(Vec::new()), NOW + ALIVE_EVERY_MS);
        events.pass(&panel(Vec::new()), NOW + ALIVE_EVERY_MS + 1_000);
        assert_eq!(alive_count(&dir), 1);
    }

    #[test]
    fn a_recorder_that_is_off_or_has_nowhere_to_write_writes_nothing() {
        let scratch = TempDir::new("agents-harness-recorder-off-").unwrap();
        let dir = scratch.path.join("events");
        let ours = Sleeper::with_home(None);
        let rows = || panel(vec![row(ours.pid(), "idle", "/w/ours")]);
        EventRecorder::new(false, 90, Some(dir.clone())).pass(&rows(), NOW);
        EventRecorder::new(true, 90, None).pass(&rows(), NOW);
        assert!(!dir.exists());
    }

    #[test]
    fn deleting_old_month_files_is_said_with_their_names_and_nothing_is_said_when_none_was_deleted() {
        let scratch = TempDir::new("agents-harness-recorder-prune-").unwrap();
        let dir = scratch.path.join("events");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        std::fs::write(dir.join("2026-01.jsonl"), "").unwrap();
        std::fs::write(dir.join("2026-10.jsonl"), "").unwrap();
        let mut events = EventRecorder::new(true, 90, Some(dir.clone()));
        let later = crate::iso::parse("2026-11-10T03:00:00Z").unwrap();
        let said = events.pass(&panel(Vec::new()), later).unwrap();
        assert!(
            said.contains("2026-01.jsonl") && !said.contains("2026-10.jsonl"),
            "{said}"
        );
        assert!(!dir.join("2026-01.jsonl").exists() && dir.join("2026-10.jsonl").exists());
        assert!(events.pass(&panel(Vec::new()), later + 1_000).is_none());
    }

    #[test]
    fn the_sessions_of_a_watch_that_reads_none_are_not_taken_for_ended() {
        let scratch = TempDir::new("agents-harness-recorder-none-").unwrap();
        let (mut events, dir) = recorder(&scratch);
        let ours = Sleeper::with_home(None);
        events.pass(&panel(vec![row(ours.pid(), "idle", "/w/ours")]), NOW);
        // The sessions section not being read (None) is not "no session": nothing ends.
        events.pass(&WatchPanel::empty(NOW, NOW, None), NOW + 1_000);
        assert_eq!(sessions_in(&dir).len(), 1);
    }
}
