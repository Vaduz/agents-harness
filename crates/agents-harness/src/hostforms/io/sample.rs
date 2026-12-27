//! The newest files the hosts wrote, read within a limit: the newest `RECORDS` records of each host, the beginning and the end of each (`WINDOW` bytes each, the middle of a big one is not read), the newest `LEDGERS` files of Claude's
//! registry, and the end of the newest month of the harness's events log (→ docs/decisions/doctor.md#t18-はホストの記録の形を読めなくなったことを注つきの-pass-で知らせる).
//!
//! Nothing here fails: a directory or a file that cannot be read is left out, so a machine without a host has nothing sampled.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::events::io::store::month_files;
use crate::watch::io::file_window::{file_size, read_head, read_tail};

/// How many records of each host are read, newest first.
pub const RECORDS: usize = 8;

/// How many files of Claude's registry are read, newest first.
pub const LEDGERS: usize = 20;

/// The bytes read from the beginning and from the end of a record, and from the end of the events log.
pub const WINDOW: u64 = 2 * 1024 * 1024;
const EVENTS_TAIL: u64 = 1024 * 1024;
const LEDGER_CAP: u64 = 64 * 1024;

/// One sampled file: its name (without the extension) and what was read of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: String,
    pub text: String,
}

fn written(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    });
    found.sort();
    found
}

fn files_in(dir: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    fs::read_dir(dir).map_or_default(|entries| {
        entries
            .flatten()
            .filter(|entry| wanted(&entry.file_name().to_string_lossy()))
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect()
    })
}

/// The newest `count` of the files, by when they were last written.
fn newest(mut files: Vec<PathBuf>, count: usize) -> Vec<PathBuf> {
    files.sort_by_key(|path| std::cmp::Reverse(written(path)));
    files.truncate(count);
    files
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_default(|name| name.to_string_lossy().to_string())
}

/// The beginning and the end of a record, each cut at a line break so that no half line is read; a record that fits in the two windows is read whole.
fn windows_of(path: &Path) -> Option<String> {
    let size = file_size(path)?;
    if size <= 2 * WINDOW {
        return Some(read_head(path, size));
    }
    let head = read_head(path, WINDOW);
    let head = &head[..head.rfind('\n').map_or(0, |at| at + 1)];
    let tail = read_tail(path, WINDOW);
    let tail = &tail[tail.find('\n').map_or(tail.len(), |at| at + 1)..];
    Some(format!("{head}{tail}"))
}

fn window_of(path: &Path) -> Option<Window> {
    Some(Window {
        id: stem(path),
        text: windows_of(path)?,
    })
}

/// The newest records of Claude: `projects/<directory>/<session>.jsonl`. A subagent's record is deeper and is not listed.
pub fn claude_records(projects: &Path) -> Vec<Window> {
    let files: Vec<PathBuf> = subdirs(projects)
        .iter()
        .flat_map(|dir| files_in(dir, |name| name.ends_with(".jsonl")))
        .collect();
    newest(files, RECORDS)
        .iter()
        .filter_map(|path| window_of(path))
        .collect()
}

/// The newest rollouts of Codex: `sessions/<YYYY>/<MM>/<DD>/rollout-<time>-<id>.jsonl`. The days are walked from the newest, and the walk stops once there are `RECORDS` files.
pub fn codex_records(sessions: &Path) -> Vec<Window> {
    let mut files: Vec<PathBuf> = Vec::new();
    'days: for year in subdirs(sessions).into_iter().rev() {
        for month in subdirs(&year).into_iter().rev() {
            for day in subdirs(&month).into_iter().rev() {
                files.extend(files_in(&day, |name| {
                    name.starts_with("rollout-") && name.ends_with(".jsonl")
                }));
                if files.len() >= RECORDS {
                    break 'days;
                }
            }
        }
    }
    newest(files, RECORDS)
        .iter()
        .filter_map(|path| {
            let mut window = window_of(path)?;
            // The identifier of a rollout is the last 5 groups of its name (`rollout-<time>-<id>`).
            let groups: Vec<&str> = window.id.split('-').collect();
            window.id = groups[groups.len().saturating_sub(5)..].join("-");
            Some(window)
        })
        .collect()
}

/// The newest files of Claude's registry: `sessions/<pid>.json`, read whole (they are small).
pub fn ledgers(sessions: &Path) -> Vec<Window> {
    newest(files_in(sessions, |name| name.ends_with(".json")), LEDGERS)
        .iter()
        .map(|path| Window {
            id: stem(path),
            text: read_head(path, LEDGER_CAP),
        })
        .collect()
}

/// The end of the newest month of the events log, from the first whole line. None when there is no log.
pub fn events_tail(events: &Path) -> Option<Window> {
    let name = month_files(events).pop()?;
    let path = events.join(&name);
    let size = file_size(&path)?;
    let tail = read_tail(&path, EVENTS_TAIL);
    let text = if size > EVENTS_TAIL {
        tail[tail.find('\n').map_or(tail.len(), |at| at + 1)..].to_string()
    } else {
        tail
    };
    Some(Window { id: stem(&path), text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::time::Duration;

    fn write(path: &Path, text: &str, age_s: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(age_s))
            .unwrap();
    }

    #[test]
    fn the_newest_records_are_taken_and_a_subagents_and_a_file_that_is_not_a_record_are_not() {
        let scratch = TempDir::new("agents-harness-sample-").unwrap();
        let projects = scratch.path.join("projects");
        for n in 0..(RECORDS + 3) {
            write(
                &projects.join(format!("-w-r{}/s{n:02}.jsonl", n % 2)),
                "{}\n",
                (n as u64) * 10,
            );
        }
        write(&projects.join("-w-r0/s00/subagents/agent-x.jsonl"), "{}\n", 0);
        write(&projects.join("-w-r0/notes.txt"), "x", 0);
        let ids: Vec<String> = claude_records(&projects).into_iter().map(|window| window.id).collect();
        // Newest first, and only RECORDS of them.
        assert_eq!(ids.len(), RECORDS);
        assert_eq!((ids[0].as_str(), ids[RECORDS - 1].as_str()), ("s00", "s07"));
        assert!(!ids.contains(&"agent-x".to_string()));
    }

    #[test]
    fn a_big_record_is_read_at_its_two_ends_cut_at_a_line_break_and_a_small_one_whole() {
        let scratch = TempDir::new("agents-harness-sample-").unwrap();
        let big = scratch.path.join("projects/-w-r/big.jsonl");
        let line = format!("{{\"n\":\"{}\"}}\n", "x".repeat(1000));
        write(&big, &line.repeat(5000), 0); // about 5 MB
        let window = window_of(&big).unwrap();
        assert!(window.text.len() as u64 <= 2 * WINDOW);
        assert!(
            window
                .text
                .lines()
                .all(|line| line == line.trim_end() && line.starts_with("{\"n\":\"") && line.ends_with("\"}"))
        );
        let small = scratch.path.join("projects/-w-r/small.jsonl");
        write(&small, "{\"a\":1}\n{\"b\":2}\n", 0);
        assert_eq!(window_of(&small).unwrap().text, "{\"a\":1}\n{\"b\":2}\n");
    }

    #[test]
    fn codex_walks_the_days_from_the_newest_and_names_a_rollout_by_the_end_of_its_name() {
        let scratch = TempDir::new("agents-harness-sample-").unwrap();
        let sessions = scratch.path.join("sessions");
        write(
            &sessions.join("2026/11/10/rollout-2026-11-10T08-02-23-01a1c28c-675b-77f0-acc6-faf75de4addf.jsonl"),
            "{}\n",
            5,
        );
        write(
            &sessions.join("2026/06/06/rollout-2026-06-06T01-00-00-0b2b3c4d-1111-2222-3333-444455556666.jsonl"),
            "{}\n",
            9,
        );
        let found = codex_records(&sessions);
        assert_eq!(found[0].id, "01a1c28c-675b-77f0-acc6-faf75de4addf");
        // A tree with no sessions, and a path that is not there, give nothing.
        assert!(codex_records(&scratch.path.join("none")).is_empty());
        assert!(claude_records(&scratch.path.join("none")).is_empty());
        assert!(ledgers(&scratch.path.join("none")).is_empty());
        assert_eq!(events_tail(&scratch.path.join("none")), None);
    }

    #[test]
    fn the_registry_and_the_events_log_are_read_from_the_newest() {
        let scratch = TempDir::new("agents-harness-sample-").unwrap();
        let sessions = scratch.path.join("sessions");
        for n in 0..(LEDGERS + 5) {
            write(&sessions.join(format!("{n}.json")), "{\"pid\":1}", (n as u64) * 10);
        }
        write(&sessions.join("not-a-ledger.txt"), "x", 0);
        let found = ledgers(&sessions);
        assert_eq!(
            (found.len(), found[0].id.as_str(), found[0].text.as_str()),
            (LEDGERS, "0", "{\"pid\":1}")
        );
        let events = scratch.path.join("events");
        write(&events.join("2026-10.jsonl"), "{\"event\":\"old\"}\n", 100);
        write(&events.join("2026-11.jsonl"), "{\"event\":\"quota\"}\n", 0);
        assert_eq!(events_tail(&events).unwrap().text, "{\"event\":\"quota\"}\n");
    }
}
