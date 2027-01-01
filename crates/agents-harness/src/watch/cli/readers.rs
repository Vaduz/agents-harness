//! The readers of `harness watch`: the one list that both the screen loop and `--once` run.
//!
//! `all` lists the readers (sessions, quota, tools, services, ssh, tree), each as a `ReaderSpec` whose `read` returns whole-section snapshots
//! and events. The loop starts them on threads and keeps reading; `--once` calls each `read` once, applies the result to an empty panel, and prints it.
//! A reader that is off by its setting is left out of the list.

use std::path::Path;
use std::time::{Duration, Instant};

use super::args::Options;
use super::quota::{self, QuotaSettings};
use crate::config::{self, defaults, value::Value};
use crate::watch::core::section::{Section, Update};
use crate::watch::io::cloud_workers::CloudReader;
use crate::watch::io::reader::ReaderSpec;
use crate::watch::io::sessions::SessionsReader;

/// The sessions reader: `ps`, `tmux list-panes`, and reads under `/proc` and the user's home. It only observes, so `--once` runs it too. It owns its caches (the tails of the transcripts), so the one
/// `SessionsReader` lives with the reader's closure.
fn sessions(options: &Options) -> ReaderSpec {
    let values = config::section::values("watch", &defaults::defaults("watch"));
    let mut reader = SessionsReader::from_env()
        .with_record_cache()
        .with_tick_minutes(session_tick_minutes(&values));
    let resources = resources_on(&values);
    if resources {
        reader = reader.with_resources();
    }
    let tasks = config::typed::flag(&values, "TASKS");
    let once = options.once;
    let self_pid = std::process::id();
    let mut task_watch = crate::tasks::io::watch::TaskWatch::default();
    ReaderSpec {
        name: "sessions",
        interval: Duration::from_secs(options.sample_seconds),
        read: Box::new(move || {
            let mut rows = reader.read(crate::clock::now_ms(), self_pid);
            // A CPU use is a difference between two looks, so a single run looks twice, a moment apart. Without it every CPU would be empty.
            if once && resources {
                std::thread::sleep(RESOURCES_ONCE_GAP);
                rows = reader.read(crate::clock::now_ms(), self_pid);
            }
            // The bars and the resources go as sections of their own, after the rows they belong to.
            let cells = tasks.then(|| {
                crate::message::io::dirs::current()
                    .map_or_default(|dirs| crate::tasks::io::watch::cells_for(&dirs, &rows, &mut task_watch))
            });
            let mut updates = vec![
                Update::Section(Section::Sessions(rows)),
                Update::Section(Section::SessionActivity(reader.bars().clone())),
            ];
            if resources {
                updates.push(Update::Section(Section::Resources(reader.resources().cloned())));
            }
            if let Some(cells) = cells {
                updates.push(Update::Section(Section::Tasks(Some(cells))));
            }
            updates
        }),
    }
}

/// The cloud Workers reader: the records of the cloud Workers on this machine and the tasks logs of their repositories. It only reads, so `--once` runs it too. It follows the logs with a `TaskWatch` of its
/// own: the one of the sessions reader forgets the repositories no session works in, and a cloud Worker's repository need have none. With no place to read from there is nothing to read.
fn cloud_workers(options: &Options) -> Option<ReaderSpec> {
    let values = config::section::values("watch", &defaults::defaults("watch"));
    let tasks = config::typed::flag(&values, "TASKS");
    let dirs = crate::message::io::dirs::current().ok()?;
    let mut reader = CloudReader::default();
    Some(ReaderSpec {
        name: "cloud-workers",
        interval: Duration::from_secs(options.sample_seconds),
        read: Box::new(move || {
            let rows = reader.read(&dirs, tasks, Instant::now());
            vec![Update::Section(Section::CloudWorkers(rows))]
        }),
    })
}

/// The trend reader: the recent part of the events log, cut down to what the screen draws (the quota trends and the past waiting of the sessions). It only reads, so `--once` runs it too, and it never writes the log (the
/// writer is the one watch that holds the lock, whatever this watch's settings are). Off by `[watch] trend`, and with no place to read from (the state directory cannot be decided) there is nothing to read. The first read goes back
/// from the end of the files and the later ones take only what was appended (`events::io::tail`).
fn trend(options: &Options) -> Option<ReaderSpec> {
    let values = config::section::values("watch", &defaults::defaults("watch"));
    if !config::typed::flag(&values, "TREND") {
        return None;
    }
    let dir = crate::message::io::dirs::current()
        .ok()
        .map(|dirs| crate::events::io::store::events_root(&dirs))?;
    let mut tail = crate::events::io::tail::Tail::new(&dir);
    Some(ReaderSpec {
        name: "trend",
        interval: Duration::from_secs(options.sample_seconds),
        read: Box::new(move || {
            let now = crate::clock::now_ms();
            let snapshot = crate::watch::core::trend::TrendSnapshot::of(tail.refresh(now), now);
            vec![Update::Section(Section::Trend(Some(snapshot)))]
        }),
    })
}

/// How long `harness watch --once` waits between its two looks at the resources. Half a second of a core is 50 ticks at 100 ticks a second, enough to tell a busy session from a quiet one and short enough to
/// wait for (→ docs/decisions/architecture.md#watch-はマシンの資源とセッションごとの-cpuメモリの使用量を出す).
const RESOURCES_ONCE_GAP: Duration = Duration::from_millis(500);

/// `[watch] resources`: whether the CPU and the memory of the machine and the sessions are read.
pub fn resources_on(values: &[(String, Value)]) -> bool {
    config::typed::flag(values, "RESOURCES")
}

/// `[watch] session_tick_minutes`: how long one tick of the activity bar is. A value that is not a whole number of minutes (the setting loader has already put a wrong type back to the default) is left to the
/// reader, which reads 0 and more than a day as the default.
pub fn session_tick_minutes(values: &[(String, Value)]) -> u64 {
    let minutes = config::typed::int(values, "SESSION_TICK_MINUTES");
    u64::try_from(minutes).unwrap_or(0)
}

/// Checks what the readers will read from the settings, before anything starts. An Err is the message to print (the exit code is 2); an Ok note is a warning for stderr.
pub fn check(options: &Options, root: &Path) -> Result<Option<String>, String> {
    let settings = QuotaSettings::load(options, root)?;
    Ok(settings.flags_ignored.then(QuotaSettings::ignored_flags_message))
}

/// The readers for this run: one line each.
pub fn all(options: &Options) -> Vec<ReaderSpec> {
    let root = config::repo_root::root();
    let mut specs = Vec::new();
    // Sessions.
    specs.push(sessions(options));
    specs.extend(cloud_workers(options));
    // Trend: the recent events log, for the quota trends and the sessions' past waiting.
    specs.extend(trend(options));
    // Tools, services, ssh.
    let machine = super::machine::settings();
    specs.extend(super::machine::readers(&machine, !options.once));
    // Quota: the cards and the rows of how each CLI's window is opened. Off when nothing reads the quota.
    if let Ok(settings) = QuotaSettings::load(options, root) {
        specs.extend(quota::reader(options, &settings, root));
    }
    // Clone: the repository, the servers and their logs (off unless `pull` is on or there is a server).
    let tree = super::tree::runtime_for(options);
    // What of the settings is not used: said once. The reader of the clone group says its own lines, so they come from here only when there is none.
    let mut dropped = machine.problems();
    if tree.is_none() {
        dropped.extend(super::tree::left_out(&config::section::values(
            "watch",
            &defaults::defaults("watch"),
        )));
    }
    // A single run does not repeat the line of an unreadable file: it has been written on standard error before the run (`config::notice`).
    let unreadable = (!options.once).then(config::notice::line).flatten();
    specs.extend(super::settings_notice::reader(unreadable, dropped));
    specs.extend(tree.and_then(|rt| super::tree::observer::reader(&rt, options.once)));
    specs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::sessions::activity::ticks::{default_tick_minutes, tick_ms_of};

    /// `session_tick_minutes` has no default of its own: with the key not written it reads what the table says, and a length the reader cannot use (0, more than a day) becomes that same
    /// value, so the number is written once, in the table.
    #[test]
    fn the_tick_length_is_the_table_value_when_not_written_and_when_unusable() {
        let table = crate::config::defaults::defaults("watch");
        let Some(crate::config::value::Value::Int(written)) =
            crate::config::defaults::find(&table, "SESSION_TICK_MINUTES")
        else {
            panic!("[watch] session_tick_minutes is not an integer in the table");
        };
        let unwritten = session_tick_minutes(&crate::test_support::values_of("watch", &[]));
        assert_eq!(i64::try_from(unwritten).unwrap(), *written);
        assert_eq!(default_tick_minutes(), unwritten);
        for unusable in [0, 24 * 60 + 1] {
            assert_eq!(tick_ms_of(unusable), tick_ms_of(unwritten), "{unusable}");
        }
        assert_ne!(tick_ms_of(unwritten + 1), tick_ms_of(unwritten));
    }
}
