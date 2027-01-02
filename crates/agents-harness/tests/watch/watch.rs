//! Decision table for `harness watch` (`--once`, the loop, the events log, the sections of the machine, the quota, the pull, the servers, and the bar of a session), apart from the scenes that check `sessions` as well, which are in `watch_sessions`.

use super::support::{
    CONFIG, FakeClone, MACHINE_OFF, bar_of, claude_record, codex_calls, command, has_japanese, listing,
    put_live_session, run, setup, setup_with,
};
use crate::common;
use crate::common::{EVENT_LIMIT, Scratch, text, write_exec};
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The one call a read-only run may make besides the reads of its own section: the sessions reader's observation of the panes.
const PANE_READ: &str = "tmux list-panes -a -F ";

/// The tools the fakes recorded, without the sessions reader's observation of the panes.
fn started_tools(calls: &Path) -> Vec<String> {
    fs::read_to_string(calls)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.starts_with(PANE_READ))
        .map(str::to_string)
        .collect()
}

/// The bit of SIGPIPE (13) in the `SigIgn` mask of `/proc/<pid>/status`: set when the process ignores SIGPIPE.
#[cfg(target_os = "linux")]
const SIGPIPE_BIT: u64 = 1 << 12;

/// Replaces the fake `codex` by one that writes whether its parent ignores SIGPIPE to the returned file and ends at once, without reading its stdin. The
/// harness then writes to a pipe nobody reads: with SIGPIPE ignored that is an error it reports, with the default it ends the process.
#[cfg(target_os = "linux")]
fn codex_that_notes_sigpipe(root_scratch: &Scratch) -> PathBuf {
    let seen = root_scratch.path.join("parent-sigign.txt");
    write_exec(
        &root_scratch.path.join("fake-bin").join("codex"),
        // PATH holds only the fakes, so the script uses nothing but the shell's own commands.
        &format!(
            "#!/bin/sh\nwhile read -r key value; do\n  [ \"$key\" = \"SigIgn:\" ] && echo \"$value\" >> \"{}\"\ndone < /proc/$PPID/status\nexit 0\n",
            seen.display()
        ),
    );
    seen
}

/// The `SigIgn` masks the fake wrote, one per start.
#[cfg(target_os = "linux")]
fn sigign_masks(seen: &Path) -> Vec<u64> {
    fs::read_to_string(seen)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| u64::from_str_radix(line.trim(), 16).ok())
        .collect()
}

#[cfg(not(target_os = "linux"))]
#[test]
fn once_ignores_sigpipe_is_looked_at_only_on_linux() {
    crate::common::not_run::case("not Linux", "the SIGPIPE of watch --once");
}

#[cfg(target_os = "linux")]
#[test]
fn once_ignores_sigpipe_so_a_codex_that_ended_first_is_an_error_and_not_the_end() {
    // Passing example: the codex ends before reading anything, and `watch --once` still ends with 0 and prints the panel, every time. The fake notes that its parent
    // (the harness) ignores SIGPIPE, which is what makes this hold on a machine where the codex ends first only now and then.
    let scratch = Scratch::new("watch-sigpipe");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let seen = codex_that_notes_sigpipe(&scratch);
    // At the same time: a run waits half a second between its two looks at the resources, so 30 runs one after another are 15 s of waiting.
    let rounds: Vec<u32> = (0..30).collect();
    together(&rounds, |round| {
        let done = run(&root, &["watch", "--once", "--json"], &path, &home);
        assert_eq!(done.status.code(), Some(0), "round {round}: {}", text(&done.stderr));
        assert!(!text(&done.stdout).is_empty(), "round {round} printed nothing");
    });
    let masks = sigign_masks(&seen);
    assert!(
        !masks.is_empty(),
        "the fake codex was never started, so nothing was checked"
    );
    assert!(
        masks.iter().all(|mask| mask & SIGPIPE_BIT != 0),
        "`watch --once` left SIGPIPE at the default: {masks:x?}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_sigpipe_probe_does_see_a_parent_that_does_not_ignore_it() {
    // Failing example: a parent that leaves SIGPIPE at the default (a `sh` the test starts; the standard library resets SIGPIPE in the children it starts) is
    // recorded without the bit, so the table above can fail. The `;:` keeps the `sh` as the parent instead of replacing it by the fake.
    let scratch = Scratch::new("watch-sigpipe-probe");
    let FakeClone { root, path, .. } = setup(&scratch, &[]);
    let seen = codex_that_notes_sigpipe(&scratch);
    let fake = scratch.path.join("fake-bin").join("codex");
    let done = Command::new("/bin/sh")
        .args(["-c", "\"$0\"; :"])
        .arg(&fake)
        .current_dir(&root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let masks = sigign_masks(&seen);
    assert_eq!(masks.len(), 1, "{masks:x?}");
    assert_eq!(masks[0] & SIGPIPE_BIT, 0, "the probe saw SIGPIPE ignored: {masks:x?}");
}

#[test]
fn the_fake_tools_do_record_a_call_so_the_table_above_can_fail() {
    // The check is not blind: starting one of the fakes leaves the record the table looks for.
    let scratch = Scratch::new("watch-fake");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&scratch, &[]);
    let done = Command::new("/bin/sh")
        .args(["-c", "git status"])
        .current_dir(&root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", &path)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(done.status.code(), Some(99));
    assert!(fs::read_to_string(&calls).unwrap().contains("git status"));
}

#[test]
fn once_json_carries_the_resources_of_the_machine_where_there_is_a_proc_and_null_when_switched_off() {
    // Linux only: with no `/proc` nothing is read, and `resources` is null whatever the setting says (that is the form the decision table of the reader checks).
    if !std::path::Path::new("/proc/stat").is_file() {
        crate::common::not_run::tool("/proc", "the resources of the machine");
        return;
    }
    let scratch = Scratch::new("watch-resources-on");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let machine = &common::json_of(&done)["resources"]["machine"];
    // The two looks of `--once` are apart, so the CPU of the machine is a number; the cores, the memory and the three loads are there.
    assert!(machine["cpuPercent"].is_number(), "{machine}");
    assert!(machine["cores"].as_u64().unwrap() >= 1, "{machine}");
    assert!(
        machine["memoryTotalBytes"].as_u64().unwrap() > machine["memoryAvailableBytes"].as_u64().unwrap(),
        "{machine}"
    );
    assert_eq!(machine["load"].as_array().unwrap().len(), 3, "{machine}");
    // The file system the watch ran in (the clone's) has a size and a free space under it.
    assert!(
        machine["diskTotalBytes"].as_u64().unwrap() >= machine["diskFreeBytes"].as_u64().unwrap(),
        "{machine}"
    );
    assert!(machine["diskTotalBytes"].as_u64().unwrap() > 0, "{machine}");
    // The sessions of this test are none, so there is no session entry (the table is empty and not absent).
    assert_eq!(common::json_of(&done)["resources"]["sessions"], serde_json::json!({}));

    // Switched off: null, and no wait between two looks.
    let scratch = Scratch::new("watch-resources-off");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[(CONFIG, "[watch]\nresources = false\n")]);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(common::json_of(&done)["resources"].is_null());
}

#[test]
fn once_json_is_the_panel_with_the_sessions_read_and_the_quota_filled() {
    let scratch = Scratch::new("watch-json");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    let object = panel.as_object().expect("an object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "access",
            "events",
            "incoming",
            "lastPull",
            "nextCheckSeconds",
            "nowMs",
            "quotaSessions",
            "quotas",
            "repo",
            "resources",
            "selfVersion",
            "servers",
            "services",
            "sessions",
            "ssh",
            "startedAtMs",
            "tasks",
            "versions",
        ]
    );
    // The sessions reader has run, so its section is read and empty ([]), not unread (null); the sections of the waves that have not landed are empty.
    assert_eq!(panel["sessions"], serde_json::json!([]));
    assert!(panel["repo"].is_null() && panel["ssh"].is_null());
    for key in ["servers", "events", "services", "versions"] {
        assert_eq!(panel[key], serde_json::json!([]), "{key}");
    }
    // The quota section is filled even on a machine with no credentials and no usable codex: each backend keeps its row with the reason it could not be read, and
    // every CLI has a row for how its window is opened (off, as nothing is set).
    let quotas = panel["quotas"].as_array().unwrap();
    assert_eq!(
        quotas
            .iter()
            .map(|card| card["label"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Claude", "Codex"]
    );
    for card in quotas {
        assert!(
            card["error"].is_string() && card["windows"] == serde_json::json!([]),
            "{card}"
        );
        assert!(card["fetchedAtMs"].is_null() && card["stale"] == false, "{card}");
    }
    assert!(
        quotas[0]["error"].as_str().unwrap().contains(".credentials.json"),
        "{}",
        quotas[0]
    );
    let rows = panel["quotaSessions"].as_array().unwrap();
    assert_eq!(
        rows.iter().map(|row| row["cli"].as_str().unwrap()).collect::<Vec<_>>(),
        ["claude", "codex"]
    );
    assert!(
        rows.iter().all(|row| row["mode"] == "off" && row["sending"] == false),
        "{rows:?}"
    );
    assert_eq!(panel["access"], serde_json::json!({}));
    assert_eq!(panel["selfVersion"], env!("CARGO_PKG_VERSION"));
    let now = panel["nowMs"].as_i64().unwrap();
    assert_eq!(panel["startedAtMs"].as_i64().unwrap(), now);
    // A time of today: not zero and not in seconds.
    assert!(now > 1_700_000_000_000, "{now}");
}

/// The lines taken from `lines` until the row of an event contains `needle`, or a panic after `EVENT_LIMIT`. A row of the panel does not end the wait: the panel's event log
/// repeats earlier events, so a wait for the second time a thing happens would be answered by the first.
fn lines_until(lines: &std::sync::mpsc::Receiver<String>, needle: &str) -> Vec<String> {
    let mut seen = Vec::new();
    let deadline = Instant::now() + EVENT_LIMIT;
    while Instant::now() < deadline {
        if let Ok(line) = lines.recv_timeout(Duration::from_millis(200)) {
            seen.push(line.clone());
            if line.contains(needle) && !shown(&line).starts_with('│') {
                return seen;
            }
        }
    }
    panic!("no line with {needle:?}; saw {seen:?}");
}

#[test]
fn a_wait_for_an_event_is_not_answered_by_the_panel_that_repeats_it() {
    let (sender, lines) = std::sync::mpsc::channel();
    let panel = "│ 09:57:37 ○ dev is listening on http://localhost:4999 │";
    // A panel row printed behind the heartbeat reaches a pipe in the same line as it.
    let behind_the_heartbeat = format!("  ⠙ 09:57:38 · up 1s{CLEAR_LINE}{panel}");
    let event = "  09:57:39 ○ dev is listening on http://localhost:4999".to_string();
    for line in [panel.to_string(), behind_the_heartbeat.clone(), event.clone()] {
        sender.send(line).unwrap();
    }
    assert_eq!(
        lines_until(&lines, "listening on"),
        [panel.to_string(), behind_the_heartbeat, event]
    );
}

/// What the heartbeat writes before each of its rows and before the row that replaces it (`CLEAR_LINE` in `watch/cli/screen.rs`).
const CLEAR_LINE: &str = "\r\x1b[2K";

/// The text a screen would show for `line`: what follows the last `CLEAR_LINE`. Off a terminal the watch rewrites its heartbeat in place, without a newline,
/// so a row printed after it reaches a pipe in the same line, behind the heartbeat and its clear codes.
fn shown(line: &str) -> String {
    line.rsplit(CLEAR_LINE).next().unwrap_or(line).to_string()
}

/// Runs `harness watch` (stdout is a pipe, so it streams lines), waits for the started event, waits `settle` more, stops it with `signal`, and returns the exit
/// code and the lines it printed, each as `shown`.
///
/// How long the signal comes after the start is not the watch's to decide: with `--sample 1`, any update or the first tick before it draws a heartbeat, and the
/// stopped row then shares its line with that heartbeat. A run with no `settle` mostly stops before one is drawn, and a run with a `settle` longer than the
/// sample always has one drawn before the signal, so the table holds in both cases and on a slow machine.
fn watch_once_started_then(
    root: &Path,
    path: &str,
    home: &Path,
    signal: i32,
    settle: Duration,
) -> (Option<i32>, Vec<String>) {
    // The display language is Japanese: the lines waited for and the log are English all the same.
    let watch = stream(command(root, &["watch", "--sample", "1"], path, home, "ja"));
    let mut printed = lines_until(&watch.lines, "started");
    std::thread::sleep(settle);
    watch.signal(signal);
    printed.extend(lines_until(&watch.lines, "stopped"));
    let (code, rest) = watch.finish();
    printed.extend(rest);
    (code, printed.iter().map(|line| shown(line)).collect())
}

/// The lines of the events log under `home`'s state directory, as JSON (the `watch` and the other lines alike).
fn events_log(home: &Path) -> Vec<serde_json::Value> {
    let dir = home.join(".local/state/agents-harness/events");
    let mut files: Vec<PathBuf> =
        fs::read_dir(&dir).map_or_default(|entries| entries.flatten().map(|entry| entry.path()).collect());
    files.sort();
    files
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .flat_map(|path| {
            fs::read_to_string(path)
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect()
}

#[test]
fn the_watch_writes_the_events_log_outside_the_clone_and_ends_it_with_a_stop_and_it_is_off_when_the_setting_says_so() {
    // Passing example: a watch that ends on SIGTERM writes that it started and that it stopped, in the month file under the state directory, and nothing of it is in the clone.
    let scratch = Scratch::new("watch-events");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[(CONFIG, "[watch]\nlog_dir = \"out/logs\"\n")]);
    let (code, _) = watch_once_started_then(&root, &path, &home, libc::SIGTERM, Duration::from_millis(1500));
    assert_eq!(code, Some(0));
    let lines = events_log(&home);
    let kinds: Vec<(&str, &str)> = lines
        .iter()
        .filter(|line| line["event"] == "watch")
        .map(|line| (line["event"].as_str().unwrap(), line["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(kinds, [("watch", "started"), ("watch", "stopped")], "{lines:?}");
    assert!(
        lines.iter().all(|line| line["schema"] == 1 && line["at"].is_string()),
        "{lines:?}"
    );
    assert!(!root.join("events").exists() && !root.join("out/logs/events").exists());
    // The screen's log keeps its own form: a line has `at`, `mark` and `text`.
    let screen = fs::read_to_string(root.join("out/logs/watch.jsonl")).unwrap();
    assert!(
        screen
            .lines()
            .all(|line| line.contains("\"mark\"") && line.contains("\"text\"")),
        "{screen}"
    );
    assert!(screen.contains("started") && !has_japanese(&screen), "{screen}");

    // Failing example: with `events = false` the directory is not made, and the watch still starts and stops.
    let off = Scratch::new("watch-events-off");
    let FakeClone { root, path, home, .. } = setup(&off, &[(CONFIG, "[watch]\nevents = false\n")]);
    let (code, printed) = watch_once_started_then(&root, &path, &home, libc::SIGTERM, Duration::from_millis(1500));
    assert_eq!(code, Some(0), "{printed:?}");
    assert!(!home.join(".local/state/agents-harness/events").exists());
}

/// `ms` as the form the events log writes (`2026-11-10T03:00:00.000Z`), and the month file it belongs to (`2026-11.jsonl`).
fn log_time(ms: i64) -> (String, String) {
    let date = |format: &str| {
        let out = Command::new("date")
            .args(["-u", "-d", &format!("@{}", ms / 1000), format])
            .output()
            .expect("date");
        text(&out.stdout).trim().to_string()
    };
    (date("+%Y-%m-%dT%H:%M:%S.000Z"), format!("{}.jsonl", date("+%Y-%m")))
}

/// Puts the lines (JSON values with an `at` in epoch milliseconds in place of the text) in the events log under `home`, each in the file of its month.
fn put_events(home: &Path, lines: &[(i64, serde_json::Value)]) {
    use std::io::Write as _;
    let dir = home.join(".local/state/agents-harness/events");
    fs::create_dir_all(&dir).unwrap();
    for (at, line) in lines {
        let (iso, file) = log_time(*at);
        let mut line = line.clone();
        line["at"] = serde_json::json!(iso);
        line["schema"] = serde_json::json!(1);
        let mut out = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(&file))
            .unwrap();
        writeln!(out, "{line}").unwrap();
    }
}

#[test]
fn once_json_draws_the_trend_of_each_window_from_the_events_log_and_is_silent_when_the_setting_is_off() {
    let hour = 3_600_000;
    // A log whose writer started 3 hours ago and was heard from a minute ago, with the 5h window at 40 % since 2h30m ago (and resetting in 2 hours). The shared file gives the screen's own values: 12 % and 30 %.
    let write_log = |home: &Path, now: i64| {
        let (reset, _) = log_time(now + 2 * hour);
        put_events(
            home,
            &[
                (now - 3 * hour, serde_json::json!({"event": "watch", "kind": "started"})),
                (
                    now - 150 * 60_000,
                    serde_json::json!({"event": "quota", "backend": "claude", "window": "5h", "used_percent": 40.0, "resets_at": reset}),
                ),
                (now - 60_000, serde_json::json!({"event": "alive"})),
            ],
        );
    };
    let scratch = Scratch::new("watch-trend");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let now = now_ms();
    put_shared_quota(&home, now - 60_000, now + 2 * hour);
    write_log(&home, now);
    let before = events_log(&home).len();
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    let windows = panel["quotas"][0]["windows"].as_array().unwrap();
    // Passing example: the 5h window shows 5 hours. Nothing before the writer started (3 hours ago) and before the reading (2h30m ago); 40 % from the column that ends at the reading; the last is the screen's own 12 %.
    let want: Vec<serde_json::Value> = [None; 5]
        .into_iter()
        .chain([Some(40.0); 6])
        .chain([Some(12.0)])
        .map(|value| serde_json::json!(value))
        .collect();
    assert_eq!(
        windows[0]["trend"],
        serde_json::json!({"hours": 5, "values": want}),
        "{windows:?}"
    );
    // The 7d window has no reading in the log: only the last column.
    assert_eq!(windows[1]["trend"]["hours"], 168);
    let values: Vec<serde_json::Value> = windows[1]["trend"]["values"].as_array().unwrap().clone();
    assert_eq!(values.iter().filter(|value| !value.is_null()).count(), 1, "{values:?}");
    assert_eq!(values[11], 30.0);
    // A reader only reads: the log has the lines that were put there, and `--once` added none.
    assert_eq!(events_log(&home).len(), before);

    // Failing example: with `trend = false` no window has a trend, and the bars of the sessions are the record's.
    let off = Scratch::new("watch-trend-off");
    let FakeClone { root, path, home, .. } = setup(&off, &[(CONFIG, "[watch]\ntrend = false\n")]);
    let now = now_ms();
    put_shared_quota(&home, now - 60_000, now + 2 * hour);
    write_log(&home, now);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    for window in panel["quotas"][0]["windows"].as_array().unwrap() {
        assert!(window.get("trend").is_none(), "{window:?}");
    }

    // No log at all is a log with nothing in it: every column but the last has no value, and nothing is created.
    let empty = Scratch::new("watch-trend-none");
    let FakeClone { root, path, home, .. } = setup(&empty, &[]);
    put_shared_quota(&home, now_ms() - 60_000, now_ms() + 2 * hour);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    let values = panel["quotas"][0]["windows"][0]["trend"]["values"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(values.iter().filter(|value| !value.is_null()).count(), 1, "{values:?}");
    assert!(!home.join(".local/state/agents-harness/events").exists());
}

#[test]
fn watch_streams_events_records_them_and_stops_cleanly_on_a_signal() {
    let scratch = Scratch::new("watch-loop");
    // The disk notice is off: under a tenth of free space it asks git for the clone's `origin` to find the Organizer, so whether this table sees a tool started would depend on the machine. `tests/disk_alert.rs` holds the notice.
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&scratch, &[(CONFIG, "[watch]\nlog_dir = \"out/logs\"\ndisk = false\n")]);
    let log = root.join("out/logs/watch.jsonl");
    // Passing example: SIGTERM (and SIGINT) end the watch with 0 after the stop is recorded, and the rows are `  HH:MM:SS ◎ text`.
    let (code, printed) = watch_once_started_then(&root, &path, &home, libc::SIGTERM, Duration::ZERO);
    assert_eq!(code, Some(0), "{printed:?}");
    assert_eq!(printed.len(), 2, "{printed:?}");
    // A row is: two spaces, `HH:MM:SS`, the mark's glyph (here ◎, the watcher's own), and the text. No colour code reaches a pipe.
    let pattern_ok = |line: &str| {
        let bytes = line.as_bytes();
        line.starts_with("  ")
            && bytes[4] == b':'
            && bytes[7] == b':'
            && line[10..].starts_with(" ◎ ")
            && !line.contains('\x1b')
    };
    assert!(printed.iter().all(|line| pattern_ok(line)), "{printed:?}");
    assert!(printed[0].ends_with("harness watch started"), "{printed:?}");
    assert!(
        printed[1].contains("harness watch stopped (watched for "),
        "{printed:?}"
    );
    let recorded = fs::read_to_string(&log).expect("watch.jsonl");
    let marks: Vec<serde_json::Value> = recorded
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(marks.len(), 2, "{recorded}");
    assert!(marks.iter().all(|event| event["mark"] == "watch"), "{recorded}");
    assert!(
        marks[0]["text"].as_str().unwrap().contains("started")
            && marks[1]["text"].as_str().unwrap().contains("stopped")
    );
    // The line has at, mark, text in this order.
    assert!(recorded.starts_with("{\"at\":\""), "{recorded}");
    // A second run replays the first run's events into the pane without printing them again, and appends its own two.
    //
    // The signal comes after the first tick here, so a heartbeat is on the line before the stopped row; the rows are still the two events.
    let (code, printed) = watch_once_started_then(&root, &path, &home, libc::SIGINT, Duration::from_millis(1500));
    assert_eq!(code, Some(0), "{printed:?}");
    assert_eq!(printed.len(), 2, "replayed events were printed again: {printed:?}");
    assert!(printed.iter().all(|line| pattern_ok(line)), "{printed:?}");
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 4);
    // The sessions reader observes the panes with `tmux list-panes -a`, which the table allows; any other call fails it.
    let started = fs::read_to_string(&calls).unwrap_or_default();
    let unexpected: Vec<&str> = started
        .lines()
        .filter(|line| !line.starts_with("tmux list-panes -a -F "))
        .collect();
    assert!(unexpected.is_empty(), "the watch started a tool: {unexpected:?}");
}

#[test]
fn watch_ends_when_the_reader_of_its_stdout_goes_away() {
    // Failing example: `harness watch | head -1`. With nobody to show it to, the watch ends by itself (it does not run on until a signal).
    let scratch = Scratch::new("watch-pipe");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let mut child = command(&root, &["watch", "--sample", "1"], &path, &home, "en")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("cannot start");
    let mut stdout = child.stdout.take().unwrap();
    let mut first = String::new();
    BufReader::new(&mut stdout).read_line(&mut first).unwrap();
    assert!(first.contains("started"), "{first}");
    drop(stdout);
    let deadline = Instant::now() + EVENT_LIMIT;
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the watch did not end after its stdout was closed");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(code, Some(0));
}

#[test]
fn the_log_is_kept_where_the_setting_says_and_defaults_to_log() {
    let scratch = Scratch::new("watch-logdir");
    // No setting: log/ under the root.
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let (code, _) = watch_once_started_then(&root, &path, &home, libc::SIGTERM, Duration::ZERO);
    assert_eq!(code, Some(0));
    assert!(root.join("log/watch.jsonl").is_file());
}

// --- the tools, services, and ssh sections ---------------------------------------------------------------------------------

/// A local server that stands in for GitHub's API and a status page, until the test process ends. It answers by path: the two `releases/latest` of the
/// default CLIs, and `/api/v2/summary.json`. Returns its address.
fn serve_the_net() -> String {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(count) => request.extend_from_slice(&chunk[..count]),
                    }
                }
                let first = String::from_utf8_lossy(&request)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let body = if first.contains("/repos/anthropics/claude-code/releases/latest") {
                    r#"{"tag_name":"v2.0.0"}"#
                } else if first.contains("/repos/openai/codex/releases/latest") {
                    r#"{"tag_name":"rust-v0.9.0"}"#
                } else if first.contains("/api/v2/summary.json") {
                    r#"{"status":{"indicator":"minor","description":"Partial"},"components":[{"name":"API","status":"major_outage"}]}"#
                } else {
                    ""
                };
                let status = if body.is_empty() { "404 Not Found" } else { "200 OK" };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    address
}

/// The fakes for the machine sections: `claude` and `codex` print a version for `--version` and fail for anything else, `ssh-add -l` says there is no key,
/// and every call is recorded. `open` and the other tools stay the recording failures of `setup`.
fn machine_fakes(path: &str, calls: &Path) {
    let dir = Path::new(path);
    let record = calls.display();
    for (name, output) in [("claude", "1.0.0 (Claude Code)"), ("codex", "codex-cli 0.9.0")] {
        write_exec(
            &dir.join(name),
            &format!(
                "#!/bin/sh\necho \"{name} $*\" >> \"{record}\"\nif [ \"$1\" = \"--version\" ]; then echo '{output}'; exit 0; fi\nexit 99\n"
            ),
        );
    }
    write_exec(
        &dir.join("ssh-add"),
        &format!(
            "#!/bin/sh\necho \"ssh-add $*\" >> \"{record}\"\nif [ \"$1\" = \"-l\" ]; then echo 'The agent has no identities.'; exit 1; fi\nexit 99\n"
        ),
    );
}

#[test]
fn once_fills_versions_services_and_ssh_and_starts_nothing_but_the_reads() {
    // Passing example: with the sections on (their defaults), `--once --json` has the installed and newest versions, the status card, and the ssh state.
    // Failing examples, in the same run: claude is behind its newest release (1.0.0 against 2.0.0) with auto-update on, the ssh-agent has no key, and
    // `open` is available, and the calls show that none of `update`, a bare `ssh-add`, and `open` was started. Only `--version`, `ssh-add -l` and the token the
    // newest releases are read with (`gh auth token`) were: no `gh api`, so nothing new is asked of GitHub.
    let scratch = Scratch::new("watch-machine");
    let net = serve_the_net();
    let config = format!("[watch]\nquota = false\ngithub_api = \"{net}\"\nservice_pages = [\"Fake={net}\"]\n");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup_with(&scratch, &[(CONFIG.to_string(), config)]);
    machine_fakes(&path, &calls);
    let tree_before = listing(&root);
    let home_before = listing(&home);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    assert_eq!(
        panel["versions"],
        serde_json::json!([
            { "name": "claude", "version": "1.0.0", "error": null, "latest": "2.0.0", "latestError": null },
            { "name": "codex", "version": "0.9.0", "error": null, "latest": "0.9.0", "latestError": null },
        ])
    );
    assert_eq!(
        panel["services"],
        serde_json::json!([{
            "name": "Fake", "pageUrl": net, "indicator": "minor", "description": "Partial",
            "degraded": ["API (major_outage)"], "error": null,
        }])
    );
    assert_eq!(
        panel["ssh"],
        serde_json::json!({ "state": "empty", "keys": 0, "error": null })
    );
    let recorded = fs::read_to_string(&calls).unwrap_or_default();
    // The sessions reader's observation of the panes is the one other call that is allowed.
    let mut lines: Vec<&str> = recorded.lines().filter(|line| !line.starts_with(PANE_READ)).collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        ["claude --version", "codex --version", "gh auth token", "ssh-add -l"],
        "{recorded}"
    );
    // The plain form reads the same things.
    let plain = run(&root, &["watch", "--once"], &path, &home);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain.stderr));
    let recorded = fs::read_to_string(&calls).unwrap_or_default();
    assert!(
        recorded.lines().all(|line| matches!(
            line,
            "claude --version" | "codex --version" | "gh auth token" | "ssh-add -l"
        ) || line.starts_with(PANE_READ)),
        "{recorded}"
    );
    assert_eq!(listing(&root), tree_before, "a file was written in the clone");
    assert_eq!(listing(&home), home_before, "a file was written in HOME");
}

#[test]
fn once_says_which_settings_are_not_used() {
    // Passing example: entries of the right form give no event and no row. Failing examples: an entry of each key that is not `a=b`, a settings file
    // that is not TOML, and a server entry that is wrong. The clone group has nothing to do throughout.
    let scratch = Scratch::new("watch-settings-notice");
    let net = serve_the_net();
    let config = |tools: &str, pages: &str| {
        format!("[watch]\nquota = false\ngithub_api = \"{net}\"\ntool_repos = [{tools}]\nservice_pages = [{pages}]\n")
    };
    let right = config("\"claude=anthropics/claude-code\"", &format!("\"Fake={net}\""));
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup_with(&scratch, &[(CONFIG.to_string(), right)]);
    machine_fakes(&path, &calls);
    let read = || {
        let done = run(&root, &["watch", "--once", "--json"], &path, &home);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        common::json_of(&done)
    };
    let said = |panel: &serde_json::Value| -> Vec<String> {
        panel["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["text"].as_str().unwrap().to_string())
            .collect()
    };
    let panel = read();
    assert_eq!(said(&panel), Vec::<String>::new());

    fs::write(root.join(CONFIG), config("\"claude\"", "\"broken\"")).unwrap();
    let panel = read();
    let lines = said(&panel);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[0].contains("\"claude\"") && lines[0].contains("<command>=<owner>/<repo>"),
        "{lines:?}"
    );
    assert!(
        lines[1].contains("\"broken\"") && lines[1].contains("<name>=<page URL>"),
        "{lines:?}"
    );

    // A single run says an unreadable file once, on standard error, and not again in the panel.
    fs::write(root.join(CONFIG), "[watch\n").unwrap();
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(text(&done.stderr).matches(CONFIG).count(), 1, "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    assert_eq!(said(&panel), Vec::<String>::new());

    // `pull` is off and no valid server is left: the line is there, and nothing of the clone group is shown or started. Passing example: no server entry.
    for (servers, expected) in [("[[watch.servers]]\nid = \"web\"\n", 1), ("", 0)] {
        let tools = "\"claude=anthropics/claude-code\"";
        fs::write(root.join(CONFIG), config(tools, &format!("\"Fake={net}\"")) + servers).unwrap();
        let panel = read();
        assert_eq!(said(&panel).len(), expected, "{servers:?}: {:?}", said(&panel));
        assert!(panel["repo"].is_null());
        assert_eq!(panel["servers"], serde_json::json!([]));
        assert_eq!(panel["access"], serde_json::json!({}));
    }
}

#[test]
fn a_section_that_cannot_be_reached_keeps_its_rows_with_the_reason() {
    // Failing examples: GitHub and the status page refuse the connection, `codex` is not installed, and there is no `ssh-add`. The run still ends with 0 and
    // every row is there, each with the reason; the rows are not dropped and nothing is guessed.
    let scratch = Scratch::new("watch-unreachable");
    // Not a port number taken from a dropped listener: another table's fake server can be given the same number before watch connects, and then
    // it is answered. The address is held for the whole table instead.
    let refused = common::RefusedAddress::take();
    let closed = &refused.url;
    let config = format!("[watch]\nquota = false\ngithub_api = \"{closed}\"\nservice_pages = [\"Down={closed}\"]\n");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup_with(&scratch, &[(CONFIG.to_string(), config)]);
    machine_fakes(&path, &calls);
    fs::remove_file(Path::new(&path).join("codex")).unwrap();
    fs::remove_file(Path::new(&path).join("ssh-add")).unwrap();
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    let versions = panel["versions"].as_array().unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0]["version"], "1.0.0");
    assert!(versions[0]["latest"].is_null() && versions[0]["latestError"].is_string());
    assert!(versions[1]["version"].is_null() && versions[1]["error"].is_string());
    assert_eq!(panel["services"][0]["indicator"], "unknown");
    assert!(panel["services"][0]["error"].is_string());
    assert_eq!(panel["ssh"]["state"], "unknown");
    assert!(panel["ssh"]["error"].is_string());
}

#[test]
fn a_refused_address_refuses_connections_and_cannot_be_taken_by_another_server() {
    // Failing example: a connection to the address is refused at once (not accepted, not left waiting).
    // Passing example: while the value lives, binding a listener to the same address fails, so no fake server of another table can answer there.
    // (That the port is free after the value is dropped is not checked: another table running at the same time can take it first, which is the very race this avoids.)
    let refused = common::RefusedAddress::take();
    let at = refused.url.trim_start_matches("http://").to_string();
    let started = std::time::Instant::now();
    let error = std::net::TcpStream::connect(&at).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::ConnectionRefused, "{error}");
    assert!(started.elapsed() < common::EVENT_LIMIT);
    let taken = std::net::TcpListener::bind(&at).unwrap_err();
    assert_eq!(taken.kind(), std::io::ErrorKind::AddrInUse, "{taken}");
}

#[test]
fn each_switch_turns_its_own_section_off() {
    // Failing example: with `tools`, `services`, and `ssh_agent` off, `--once --json` has no rows and starts none of the three commands.
    // Passing example: with only `services` off, the other two are still read.
    let scratch = Scratch::new("watch-switches");
    let net = serve_the_net();
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup_with(
        &scratch,
        &[(
            CONFIG.to_string(),
            format!("[watch]\nquota = false\ngithub_api = \"{net}\"\nservices = false\n"),
        )],
    );
    machine_fakes(&path, &calls);
    let panel = common::json_of(&run(&root, &["watch", "--once", "--json"], &path, &home));
    assert_eq!(panel["services"], serde_json::json!([]));
    assert_eq!(panel["versions"].as_array().unwrap().len(), 2);
    assert_eq!(panel["ssh"]["state"], "empty");

    let other = Scratch::new("watch-switches-off");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&other, &[(CONFIG, "[watch]\nquota = false\n")]);
    machine_fakes(&path, &calls);
    let panel = common::json_of(&run(&root, &["watch", "--once", "--json"], &path, &home));
    assert_eq!(panel["versions"], serde_json::json!([]));
    assert!(panel["ssh"].is_null());
    let recorded = fs::read_to_string(&calls).unwrap_or_default();
    assert!(recorded.lines().all(|line| line.starts_with(PANE_READ)), "{recorded}");
}

// --- the quota ---------------------------------------------------------------------------------------------------------
//
// --- quota -------------------------------------------------------------------------------------------------------------

/// A fake `codex` that plays the app server: answers `initialize`, and then the request for the limits with a five-hour window and a weekly one.
const APP_SERVER: &str = r#"#!/bin/sh
echo "codex $*" >> "$CODEX_CALLS"
read line
echo '{"id":1,"result":{}}'
read line
read line
echo '{"id":2,"result":{"rateLimits":{"planType":"plus","primary":{"usedPercent":3,"windowDurationMins":300,"resetsAt":1790000000},"secondary":{"usedPercent":40,"windowDurationMins":10080,"resetsAt":1790500000}}}}'
"#;

/// Writes the shared cache file of the Claude quota, which is what the watcher reads before asking the network.
fn put_shared_quota(home: &Path, fetched_at_ms: i64, five_hour_resets_at_ms: i64) {
    let dir = home.join("tmp/repo-cache");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("claude-quota.json"),
        serde_json::json!({
            "fetchedAtMs": fetched_at_ms,
            "plan": "Shared 5x",
            "windows": [
                {"name": "5h", "usedPercent": 12.0, "resetsAtMs": five_hour_resets_at_ms},
                {"name": "7d", "usedPercent": 30.0, "resetsAtMs": five_hour_resets_at_ms + 86_400_000},
            ],
        })
        .to_string(),
    )
    .unwrap();
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// What `quota_panel` read: the panel, the file the fakes record their calls in, and the HOME the watch ran with.
struct QuotaPanel {
    panel: serde_json::Value,
    calls: PathBuf,
    home: PathBuf,
}

/// The panel of `harness watch --once --json` with the app server played by `APP_SERVER` and the shared cache file in place, with `extra` arguments.
fn quota_panel(
    scratch: &Scratch,
    config: &[(&str, &str)],
    resets_at: impl Fn(i64) -> i64,
    extra: &[&str],
) -> QuotaPanel {
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(scratch, config);
    write_exec(&scratch.path.join("fake-bin/codex"), APP_SERVER);
    let now = now_ms();
    put_shared_quota(&home, now - 60_000, resets_at(now));
    let mut args = vec!["watch", "--once", "--json"];
    args.extend_from_slice(extra);
    let done = command(&root, &args, &path, &home, "en")
        .env("CODEX_CALLS", codex_calls(&calls))
        .output()
        .expect("cannot start");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    QuotaPanel {
        panel: common::json_of(&done),
        calls,
        home,
    }
}

#[test]
fn once_shows_the_claude_figures_from_the_shared_file_and_the_codex_ones_from_the_app_server() {
    let scratch = Scratch::new("watch-quota");
    let tmp_before = BTreeSet::from([
        "tmp/repo-cache".to_string(),
        "tmp/repo-cache/claude-quota.json".to_string(),
    ]);
    let QuotaPanel { panel, calls, home } = quota_panel(&scratch, &[], |now| now + 2 * 3_600_000, &[]);
    let quotas = panel["quotas"].as_array().unwrap();
    // Claude: from the shared file (so no network was needed: the home has no credentials), with its plan and both windows.
    assert_eq!(quotas[0]["label"], "Claude");
    assert_eq!(quotas[0]["plan"], "Shared 5x");
    assert_eq!(quotas[0]["error"], serde_json::Value::Null);
    let names: Vec<_> = quotas[0]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["name"].clone())
        .collect();
    assert_eq!(names, ["5h", "7d"]);
    // Codex: from the app server, the two windows told apart by their length.
    assert_eq!(quotas[1]["label"], "Codex");
    assert_eq!(quotas[1]["plan"], "Plus");
    let windows = quotas[1]["windows"].as_array().unwrap();
    assert_eq!(
        (windows[0]["name"].clone(), windows[0]["usedPercent"].clone()),
        ("5h".into(), 3.0.into())
    );
    assert_eq!(
        (windows[1]["name"].clone(), windows[1]["usedPercent"].clone()),
        ("7d".into(), 40.0.into())
    );
    assert_eq!(
        fs::read_to_string(codex_calls(&calls)).unwrap().trim(),
        "codex app-server"
    );
    // `--once` wrote no cache file: the temp directory holds only what the test put there.
    assert_eq!(
        listing(&home.join("tmp"))
            .iter()
            .map(|p| format!("tmp/{p}"))
            .collect::<BTreeSet<_>>(),
        tmp_before
    );
    assert!(started_tools(&calls).is_empty(), "{:?}", started_tools(&calls));
}

#[test]
fn a_closed_window_is_shown_closed_and_never_opened_by_once_even_with_the_session_on() {
    // The window of the shared file ended a minute ago: closed. The session is switched on three ways (the setting, and each of the flags); `--once` shows the mode of
    // each CLI and the window, and sends nothing: the fake claude (in the table of tools that must not start) is never called.
    for (label, config, extra, mode, next) in [
        (
            "setting",
            "[watch]\nquota_session = true\n",
            &[][..],
            "auto",
            serde_json::Value::Null,
        ),
        ("flag", "", &["--quota-session"][..], "auto", serde_json::Value::Null),
        (
            "times",
            "",
            &["--quota-session-at", "03:00,23:30"][..],
            "manual",
            serde_json::json!(180),
        ),
    ] {
        let scratch = Scratch::new("watch-quota-closed");
        let files: Vec<(&str, &str)> = if config.is_empty() {
            Vec::new()
        } else {
            vec![(CONFIG, config)]
        };
        let QuotaPanel { panel, calls, .. } = quota_panel(&scratch, &files, |now| now - 60_000, extra);
        let claude = &panel["quotaSessions"][0];
        assert_eq!(claude["cli"], "claude", "{label}");
        assert_eq!(claude["mode"], mode, "{label}");
        assert_eq!(claude["window"]["open"], false, "{label}: {claude}");
        assert_eq!(claude["sending"], false, "{label}");
        assert!(
            claude["sentAtMs"].is_null() && claude["lastFailure"].is_null(),
            "{label}"
        );
        if next.is_null() {
            assert!(claude["nextAtMinutes"].is_null(), "{label}");
        } else {
            // The next listed time is the first one ahead of the clock of the machine, so only the two times it can be are accepted.
            assert!(
                [180, 1410].contains(&claude["nextAtMinutes"].as_i64().unwrap()),
                "{label}: {claude}"
            );
        }
        assert!(
            started_tools(&calls).is_empty(),
            "{label}: a tool was started: {:?}",
            started_tools(&calls)
        );
    }
}

#[test]
fn a_shared_file_with_no_five_hour_window_is_shown_off_with_the_reason_and_never_opened() {
    // The shape measured on 2026-11-01 for a plan with no five-hour window: the shared file of Claude holds `7d` and `Fable 7d` only. With the session on, Claude's row is off
    // and says why, nothing is asked of the closed window that is not there, and Codex (whose window is there) is still on. The fake claude (in the table of tools that must not
    // start) is never called.
    let scratch = Scratch::new("watch-quota-no-five-hour");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&scratch, &[(CONFIG, "[watch]\nquota_session = true\n")]);
    write_exec(&scratch.path.join("fake-bin/codex"), APP_SERVER);
    let dir = home.join("tmp/repo-cache");
    fs::create_dir_all(&dir).unwrap();
    let now = now_ms();
    let week = now + 3 * 86_400_000;
    fs::write(
        dir.join("claude-quota.json"),
        serde_json::json!({
            "fetchedAtMs": now - 60_000,
            "plan": "Max 20x",
            "windows": [
                {"name": "7d", "usedPercent": 30.0, "resetsAtMs": week},
                {"name": "Fable 7d", "usedPercent": 4.0, "resetsAtMs": week},
            ],
        })
        .to_string(),
    )
    .unwrap();
    let done = command(&root, &["watch", "--once", "--json"], &path, &home, "en")
        .env("CODEX_CALLS", codex_calls(&calls))
        .output()
        .expect("cannot start");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    let names: Vec<_> = panel["quotas"][0]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["name"].clone())
        .collect();
    assert_eq!(names, ["7d", "Fable 7d"]);
    let claude = &panel["quotaSessions"][0];
    assert_eq!(claude["cli"], "claude");
    assert_eq!(claude["mode"], "off", "{claude}");
    assert_eq!(claude["note"], "no 5h window", "{claude}");
    assert!(claude["window"].is_null(), "{claude}");
    // Passing example: Codex's card has its five-hour window, so its row is as it was.
    let codex = &panel["quotaSessions"][1];
    assert_eq!(codex["cli"], "codex");
    assert_eq!(codex["mode"], "auto", "{codex}");
    assert!(
        started_tools(&calls).is_empty(),
        "a tool was started: {:?}",
        started_tools(&calls)
    );
}

#[test]
fn nothing_is_set_to_send_by_default_and_a_flag_does_not_beat_the_settings() {
    // Passing example: the default is off for both CLIs.
    let scratch = Scratch::new("watch-quota-default");
    let QuotaPanel { panel, .. } = quota_panel(&scratch, &[], |now| now - 60_000, &[]);
    assert!(
        panel["quotaSessions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["mode"] == "off")
    );
    // Failing example: `[watch]` writes a quota_session key (here, one that turns the CLI off), so `--quota-session` is ignored, with the reason on stderr.
    let scratch = Scratch::new("watch-quota-flag");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&scratch, &[(CONFIG, "[watch]\nquota_session = false\n")]);
    let done = command(
        &root,
        &["watch", "--once", "--json", "--quota-session"],
        &path,
        &home,
        "en",
    )
    .output()
    .unwrap();
    assert_eq!(done.status.code(), Some(0));
    assert!(
        text(&done.stderr).contains("--quota-session and --quota-session-at are ignored"),
        "{}",
        text(&done.stderr)
    );
    let panel = common::json_of(&done);
    assert!(
        panel["quotaSessions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["mode"] == "off")
    );
    assert!(started_tools(&calls).is_empty(), "{:?}", started_tools(&calls));
}

#[test]
fn a_bad_setting_or_flag_stops_the_run_with_2_naming_where_it_was_written() {
    // Failing examples: each stops the run before anything is read. The message names the setting or the flag, because the commonest mistake is not knowing which was read.
    let scratch = Scratch::new("watch-quota-bad");
    for (config, extra, says) in [
        (
            "[watch]\nquota_session_at = [\"9:00\"]\n",
            &[][..],
            "[watch] quota_session_at:",
        ),
        (
            "[watch]\nquota_session_codex_at = [\"25:00\"]\n",
            &[],
            "[watch] quota_session_codex_at:",
        ),
        (
            "[watch]\nquota_session_claude = \"auto\"\n",
            &[],
            "[watch] quota_session_claude:",
        ),
        ("", &["--quota-session-at", "noon"][..], "--quota-session-at:"),
    ] {
        let files: Vec<(&str, &str)> = if config.is_empty() {
            Vec::new()
        } else {
            vec![(CONFIG, config)]
        };
        let FakeClone {
            root,
            path,
            calls,
            home,
        } = setup(&scratch, &files);
        let mut args = vec!["watch", "--once", "--json"];
        args.extend_from_slice(extra);
        let done = command(&root, &args, &path, &home, "en").output().unwrap();
        assert_eq!(done.status.code(), Some(2), "{config}{extra:?}");
        assert!(text(&done.stderr).contains(says), "{}", text(&done.stderr));
        assert!(text(&done.stdout).is_empty() && !calls.exists());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
}

// ---- The clone group (pull and the dev servers) ----------------------------------------------------------------------------------------------------

/// Runs git in `dir` with an identity of its own and nothing from the user's configuration, and panics unless it succeeds.
fn git_as(dir: &Path, args: &[&str]) -> String {
    let done = Command::new("git")
        .args(["-c", "maintenance.auto=false"])
        .args(args)
        .current_dir(dir)
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.test")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.test")
        .output()
        .expect("git");
    assert!(done.status.success(), "git {args:?}: {}", text(&done.stderr));
    text(&done.stdout)
}

/// A bare origin, the clone that pushes (`pusher`), and the clone that watches (`watched`), on `main`. The settings file `watch_config` is committed from the start, so the watched
/// clone has it as a tracked file.
struct Trio {
    pusher: PathBuf,
    watched: PathBuf,
}

fn trio(scratch: &Scratch, watch_config: &str) -> Trio {
    let origin = scratch.path.join("origin.git");
    fs::create_dir_all(&origin).unwrap();
    git_as(&origin, &["init", "-q", "--bare", "--initial-branch=main"]);
    let pusher = scratch.path.join("pusher");
    fs::create_dir_all(pusher.join(".config")).unwrap();
    git_as(&pusher, &["init", "-q", "--initial-branch=main"]);
    git_as(&pusher, &["remote", "add", "origin", &origin.to_string_lossy()]);
    fs::write(pusher.join(CONFIG), format!("[watch]\n{MACHINE_OFF}{watch_config}")).unwrap();
    fs::write(pusher.join("README.md"), "first\n").unwrap();
    git_as(&pusher, &["add", "--", CONFIG, "README.md"]);
    git_as(&pusher, &["commit", "-q", "-m", "first"]);
    git_as(&pusher, &["push", "-q", "origin", "main"]);
    git_as(
        scratch.path.as_path(),
        &["clone", "-q", &origin.to_string_lossy(), "watched"],
    );
    Trio {
        watched: scratch.path.join("watched"),
        pusher,
    }
}

fn push_file(trio: &Trio, relative: &str, body: &str, message: &str) {
    let path = trio.pusher.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, body).unwrap();
    git_as(&trio.pusher, &["add", "--", relative]);
    git_as(&trio.pusher, &["commit", "-q", "-m", message]);
    git_as(&trio.pusher, &["push", "-q", "origin", "main"]);
}

fn head_of(dir: &Path) -> String {
    git_as(dir, &["rev-parse", "HEAD"]).trim().to_string()
}

/// A `harness watch` running with its stdout read line by line on a thread (`lines`), so a test can wait for a line without blocking on the pipe.
struct Streaming {
    child: std::process::Child,
    reader: std::thread::JoinHandle<()>,
    lines: std::sync::mpsc::Receiver<String>,
}

/// Starts `command` with stdout and stderr piped, and reads its stdout on a thread.
fn stream(mut command: Command) -> Streaming {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start");
    let stdout = child.stdout.take().unwrap();
    let (sender, lines) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    Streaming { child, reader, lines }
}

impl Streaming {
    /// Sends `signal` to the watch.
    fn signal(&self, signal: i32) {
        // SAFETY: kill sends one signal to the child this test started.
        unsafe { libc::kill(self.child.id() as i32, signal) };
    }

    /// Waits for the watch to end and for the reader to drain the pipe: the exit code, and the lines that had not been taken from `lines` yet.
    fn finish(mut self) -> (Option<i32>, Vec<String>) {
        let code = self.child.wait().unwrap().code();
        let _ = self.reader.join();
        (code, self.lines.try_iter().collect())
    }
}

/// Runs `run` on each of `cases` at the same time, each with its own scratch directory and its own watch, and ends when all have ended. A panic in one is raised again here, with its message.
fn together<T: Copy + Send + Sync>(cases: &[T], run: impl Fn(T) + Sync) {
    std::thread::scope(|scope| {
        let runs: Vec<_> = cases
            .iter()
            .map(|case| crate::common::parallel::spawn_named(scope, || run(*case)))
            .collect();
        for run in runs {
            if let Err(panic) = run.join() {
                std::panic::resume_unwind(panic);
            }
        }
    });
}

/// The `--sample 1 --interval 1` loop `harness watch` that pulls and looks after servers, streamed. PATH is `path`.
fn stream_loop(root: &Path, path: &str, home: &Path) -> Streaming {
    stream(command(
        root,
        &["watch", "--sample", "1", "--interval", "1"],
        path,
        home,
        "en",
    ))
}

/// A wrapper in `bin_dir` that runs the real `tool`, so that PATH holds that tool and nothing else the machine has (`ps` is not found, and the pid check rests on the signal alone).
fn wrap_real_tool(bin_dir: &Path, tool: &str) {
    let real = text(
        &Command::new("sh")
            .args(["-c", &format!("command -v {tool}")])
            .output()
            .unwrap()
            .stdout,
    );
    write_exec(
        &bin_dir.join(tool),
        &format!("#!/bin/sh\nexec {} \"$@\"\n", real.trim()),
    );
}

/// Records a claude session with process `pid` working in `cwd`, in `home`'s session records.
fn record_session(home: &Path, pid: u32, cwd: &str) {
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    fs::write(sessions.join(format!("{pid}.json")), claude_record(pid, "s-1", cwd, "")).unwrap();
}

/// Every path under `dir` except `.git`, so a fetch (which writes under `.git`) is not a difference but a file in the working tree is.
fn worktree_listing(dir: &Path) -> BTreeSet<String> {
    listing(dir)
        .into_iter()
        .filter(|path| path != ".git" && !path.starts_with(".git/"))
        .collect()
}

#[test]
fn once_with_the_pull_on_reports_what_would_come_in_and_changes_nothing() {
    let scratch = Scratch::new("watch-tree-once");
    let repo = trio(&scratch, "pull = true\n");
    push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
    push_file(&repo, "docs/note.md", "note\n", "docs: add a note");
    let home = scratch.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let before = head_of(&repo.watched);
    let tree_before = worktree_listing(&repo.watched);
    let home_before = listing(&home);
    // Passing example: --once --json shows the repository two commits behind and what would come in. Failing example: nothing in the clone moves.
    let done = command(
        &repo.watched,
        &["watch", "--once", "--json"],
        "/usr/bin:/bin",
        &home,
        "en",
    )
    .output()
    .expect("cannot start");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    assert_eq!(panel["repo"]["behind"], 2, "{panel}");
    assert_eq!(panel["repo"]["branch"], "main");
    assert_eq!(panel["incoming"]["totalCommits"], 2);
    assert_eq!(
        panel["incoming"]["files"],
        serde_json::json!(["docs/note.md", "web/app.ts"])
    );
    assert!(panel["lastPull"].is_null() && panel["nextCheckSeconds"].is_null());
    let said = panel["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["text"].as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(said.contains("2 commit(s) would come in"), "{said}");
    let text_form = command(&repo.watched, &["watch", "--once"], "/usr/bin:/bin", &home, "en")
        .output()
        .expect("cannot start");
    assert_eq!(text_form.status.code(), Some(0), "{}", text(&text_form.stderr));
    assert_eq!(head_of(&repo.watched), before, "a merge happened");
    assert_eq!(
        worktree_listing(&repo.watched),
        tree_before,
        "a file was written in the clone"
    );
    assert_eq!(listing(&home), home_before, "a file was written in HOME");
    assert!(!repo.watched.join("log/watch-access.json").exists());
    assert!(!repo.watched.join("log/watch.jsonl").exists());
}

#[test]
fn once_names_the_watched_remote_on_the_repository_row_in_sync_and_behind() {
    let scratch = Scratch::new("watch-tree-remote");
    let repo = trio(&scratch, "pull = true\npull_remote = \"upstream/main\"\n");
    let origin = scratch.path.join("origin.git");
    git_as(&repo.watched, &["remote", "add", "upstream", &origin.to_string_lossy()]);
    let home = scratch.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let once = |args: &[&str]| {
        let done = command(&repo.watched, args, "/usr/bin:/bin", &home, "en")
            .output()
            .expect("cannot start");
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        done
    };
    for (behind, wording) in [
        (0, "in sync with upstream/main"),
        (1, "1 commit(s) behind upstream/main"),
    ] {
        if behind == 1 {
            push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
        }
        let panel = common::json_of(&once(&["watch", "--once", "--json"]));
        assert_eq!(panel["repo"]["remote"], "upstream/main", "{panel}");
        assert_eq!(panel["repo"]["behind"], behind, "{panel}");
        let screen = text(&once(&["watch", "--once"]).stdout);
        assert!(screen.contains(wording) && !screen.contains("origin/main"), "{screen}");
    }
}

#[test]
fn once_with_the_pull_off_never_runs_git() {
    // The default: the clone group is off, so a clone with commits waiting is not even fetched. (The git in the PATH here is the fake that records and fails.)
    let scratch = Scratch::new("watch-tree-off");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&scratch, &[]);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    assert!(panel["repo"].is_null() && panel["incoming"].is_null());
    assert_eq!(panel["servers"], serde_json::json!([]));
    let recorded = fs::read_to_string(&calls).unwrap_or_default();
    assert!(!recorded.contains("git "), "git was run: {recorded}");
}

/// Whether a process is alive.
fn alive(pid: i32) -> bool {
    // SAFETY: kill with signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// A fake `npm`: `npm run <script>` prints the address a dev server prints and stays up (its pid is recorded), anything else (`install`, `run build`) records the line and ends.
fn fake_npm(bin_dir: &Path, calls: &Path, pids: &Path) {
    write_exec(
        &bin_dir.join("npm"),
        &format!(
            "#!/bin/sh\necho \"npm $*\" >> \"{calls}\"\ncase \"$*\" in\n  'run dev') echo $$ >> \"{pids}\"; echo '- Local: http://localhost:4999'; exec sleep 300;;\nesac\nexit 0\n",
            calls = calls.display(),
            pids = pids.display()
        ),
    );
}

/// What `npm_world` made: the files the fake `npm` records its calls and server pids in, the `home`, and the PATH that holds the fake.
struct NpmWorld {
    calls: PathBuf,
    pids: PathBuf,
    home: PathBuf,
    path: String,
}

/// The fake `npm` in `<scratch>/fake-bin` and the `home` to run the watch with: the files it records its calls and server pids in, `home`, and the PATH that holds the fake.
fn npm_world(scratch: &Scratch) -> NpmWorld {
    let bin_dir = scratch.path.join("fake-bin");
    let (calls, pids) = (scratch.path.join("calls.txt"), scratch.path.join("pids.txt"));
    fake_npm(&bin_dir, &calls, &pids);
    let home = scratch.path.join("home");
    fs::create_dir_all(&home).unwrap();
    NpmWorld {
        calls,
        pids,
        home,
        path: format!("{}:/usr/bin:/bin", bin_dir.display()),
    }
}

#[test]
fn the_loop_pulls_installs_and_restarts_the_server_with_a_fake_package_manager() {
    let scratch = Scratch::new("watch-tree-loop");
    let config = "pull = true\n\n[[watch.servers]]\nid = \"dev\"\nscript = \"dev\"\nignore_paths = [\"docs/\"]\n";
    let repo = trio(&scratch, config);
    let NpmWorld {
        calls,
        pids,
        home,
        path,
    } = npm_world(&scratch);
    let watch = stream_loop(&repo.watched, &path, &home);
    // The server the watch owns is started at startup (once the list of sessions has been read, since the clone pulls: none of this machine's sessions works in this scratch clone).
    lines_until(&watch.lines, "listening on http://localhost:4999");
    push_file(&repo, "package.json", "{}\n", "chore: dependencies");
    lines_until(&watch.lines, "pulled 1 commit(s)");
    lines_until(&watch.lines, "npm install done");
    // The restart: the old server is stopped and a new one listens (a second address line).
    lines_until(&watch.lines, "listening on http://localhost:4999");
    assert_eq!(head_of(&repo.watched), head_of(&repo.pusher));
    let recorded = fs::read_to_string(&calls).unwrap();
    assert_eq!(
        recorded.lines().collect::<Vec<_>>(),
        ["npm run dev", "npm install", "npm run dev"],
        "{recorded}"
    );
    let started: Vec<i32> = fs::read_to_string(&pids)
        .unwrap()
        .lines()
        .map(|line| line.parse().unwrap())
        .collect();
    assert_eq!(started.len(), 2);
    assert!(!alive(started[0]), "the old server was not stopped");
    assert!(alive(started[1]), "the new server is not running");
    // SIGINT ends the watch, and the server it spawned does not outlive it.
    watch.signal(libc::SIGINT);
    let (code, _) = watch.finish();
    assert_eq!(code, Some(0));
    let until = Instant::now() + EVENT_LIMIT;
    while alive(started[1]) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!alive(started[1]), "the server outlived the watch");
}

#[test]
fn a_server_the_watch_spawned_does_not_outlive_it_whichever_signal_ends_the_watch() {
    // Passing example: SIGINT, SIGTERM and SIGHUP (what closing the terminal sends) each end the watch with 0 after the stop is recorded, and the server it spawned is gone.
    // Failing example (the pair): SIGHUP was not handled, so it ended the watch on the spot: no stop in the log, and the server, in a process group of its own, kept running.
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        let scratch = Scratch::new("watch-tree-signal");
        let config = "pull = true\n\n[[watch.servers]]\nid = \"dev\"\nscript = \"dev\"\n";
        let repo = trio(&scratch, config);
        let NpmWorld { pids, home, path, .. } = npm_world(&scratch);
        let watch = stream_loop(&repo.watched, &path, &home);
        lines_until(&watch.lines, "listening on http://localhost:4999");
        let server: i32 = fs::read_to_string(&pids).unwrap().trim().parse().unwrap();
        assert!(alive(server), "the server is not running");
        watch.signal(signal);
        lines_until(&watch.lines, "harness watch stopped");
        let (code, _) = watch.finish();
        assert_eq!(code, Some(0), "signal {signal}");
        let until = Instant::now() + EVENT_LIMIT;
        while alive(server) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!alive(server), "the server outlived the watch ended by signal {signal}");
    }
}

#[test]
fn the_loop_refuses_to_pull_into_a_tree_an_agent_session_works_in() {
    // A claude session record whose cwd is the watched clone and whose pid is a live process (this test's own pid stands in for the agent): the record is read like any other
    // session, and the pull is refused with the occupant named. Failing example (the pair): the same clone with the record's cwd elsewhere is pulled. PATH holds only a `git`
    // that runs the real one, so `ps` is not found and the pid check rests on the signal alone (as in `sessions_lists_the_live_records_…`).
    together(&[true, false], |occupied| {
        let scratch = Scratch::new("watch-tree-occupied");
        let repo = trio(&scratch, "pull = true\n");
        let bin_dir = scratch.path.join("fake-bin");
        wrap_real_tool(&bin_dir, "git");
        let home = scratch.path.join("home");
        let cwd = if occupied {
            repo.watched.display().to_string()
        } else {
            "/somewhere/else".to_string()
        };
        record_session(&home, std::process::id(), &cwd);
        push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
        let before = head_of(&repo.watched);
        let watch = stream_loop(&repo.watched, &bin_dir.display().to_string(), &home);
        let said = lines_until(
            &watch.lines,
            if occupied {
                "an agent session is working"
            } else {
                "pulled 1 commit(s)"
            },
        );
        if occupied {
            assert!(said.iter().all(|line| !line.contains("pulled 1 commit")), "{said:?}");
            // Give a pull the time it would have taken, and see that none happened.
            std::thread::sleep(Duration::from_secs(3));
            assert_eq!(head_of(&repo.watched), before, "the pull happened in an occupied clone");
        } else {
            assert_eq!(head_of(&repo.watched), head_of(&repo.pusher));
        }
        watch.signal(libc::SIGINT);
        watch.finish();
    });
}

#[test]
fn the_loop_pulls_into_a_clone_whose_only_session_has_a_listed_role_and_refuses_the_others() {
    // `pull_allow_roles = ["organizer"]`, and one session recorded in the watched clone. Its role is the `AGENT_ROLE` of its process, so the session is a child (`sleep`) started with
    // that variable. Passing example: the role is `organizer`, and the commit is pulled. Failing examples: `worker` (named with its role), and no `AGENT_ROLE` at all (named as
    // a role that cannot be read). PATH holds only a `git` that runs the real one, as in the test of the plain refusal.
    together(&[Some("organizer"), Some("worker"), None], |role| {
        let scratch = Scratch::new("watch-tree-roles");
        let repo = trio(&scratch, "pull = true\npull_allow_roles = [\"organizer\"]\n");
        let bin_dir = scratch.path.join("fake-bin");
        wrap_real_tool(&bin_dir, "git");
        let home = scratch.path.join("home");
        let mut agent = Command::new("sleep");
        agent.arg("60").env_remove("AGENT_ROLE");
        if let Some(role) = role {
            agent.env("AGENT_ROLE", role);
        }
        let mut agent = agent.spawn().expect("cannot start");
        record_session(&home, agent.id(), &repo.watched.display().to_string());
        push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
        let before = head_of(&repo.watched);
        let watch = stream_loop(&repo.watched, &bin_dir.display().to_string(), &home);
        let said = lines_until(
            &watch.lines,
            if role == Some("organizer") {
                "pulled 1 commit(s)"
            } else {
                "pull_allow_roles"
            },
        );
        match role {
            Some("organizer") => assert_eq!(head_of(&repo.watched), head_of(&repo.pusher)),
            other => {
                let named = lines_until(
                    &watch.lines,
                    if other.is_some() {
                        "(role worker)"
                    } else {
                        "(role cannot be read)"
                    },
                );
                assert!(
                    said.iter().chain(&named).all(|line| !line.contains("pulled 1 commit")),
                    "{said:?}"
                );
                // Give a pull the time it would have taken, and see that none happened.
                std::thread::sleep(Duration::from_secs(3));
                assert_eq!(
                    head_of(&repo.watched),
                    before,
                    "the pull happened with a session that is not allowed"
                );
            }
        }
        watch.signal(libc::SIGINT);
        watch.finish();
        let _ = agent.kill();
        let _ = agent.wait();
    });
}

#[test]
fn the_servers_are_started_in_a_tree_an_agent_works_in_and_only_the_pull_is_refused() {
    // `pull` switches taking in origin, not looking after the dev servers, and the merge is the only thing that writes the working tree: with an agent session recorded in the watched
    // clone, the server of the settings still starts, and the pull is refused with the occupant named. (PATH holds wrappers of the real `git` and `sleep` and the fake `npm`, so
    // `ps` is not found and the pid check rests on the signal alone, as in the other tests of this kind.)
    let scratch = Scratch::new("watch-tree-occupied-servers");
    let config = "pull = true\n\n[[watch.servers]]\nid = \"dev\"\nscript = \"dev\"\n";
    let repo = trio(&scratch, config);
    let bin_dir = scratch.path.join("fake-bin");
    for tool in ["git", "sleep"] {
        wrap_real_tool(&bin_dir, tool);
    }
    let (calls, pids) = (scratch.path.join("calls.txt"), scratch.path.join("pids.txt"));
    fake_npm(&bin_dir, &calls, &pids);
    let home = scratch.path.join("home");
    record_session(&home, std::process::id(), &repo.watched.display().to_string());
    push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head_of(&repo.watched);
    let watch = stream_loop(&repo.watched, &bin_dir.display().to_string(), &home);
    // The server's address line may come before or after the refusal. Look in the lines already taken before waiting for it, as the event is printed once.
    let mut said = lines_until(&watch.lines, "an agent session is working");
    if !said
        .iter()
        .any(|line| line.contains("listening on http://localhost:4999"))
    {
        said.extend(lines_until(&watch.lines, "listening on http://localhost:4999"));
    }
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(head_of(&repo.watched), before, "the pull happened in an occupied clone");
    assert_eq!(
        fs::read_to_string(&calls).unwrap().lines().collect::<Vec<_>>(),
        ["npm run dev"]
    );
    watch.signal(libc::SIGINT);
    watch.finish();
}

#[test]
fn a_server_of_the_settings_is_shown_by_once_even_when_the_pull_is_off() {
    // `pull` is off (the default), yet the server of the settings is a row of the panel, down because `--once` starts nothing; there is still no repository and git is not run.
    let scratch = Scratch::new("watch-tree-servers-off");
    let body = "[watch]\n\n[[watch.servers]]\nid = \"dev\"\nscript = \"dev\"\n";
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&scratch, &[(CONFIG, body)]);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    assert!(panel["repo"].is_null());
    let servers = panel["servers"].as_array().unwrap();
    assert_eq!(servers.len(), 1, "{panel}");
    assert_eq!(
        (servers[0]["server"].as_str(), servers[0]["state"].as_str()),
        (Some("dev"), Some("down"))
    );
    let recorded = fs::read_to_string(&calls).unwrap_or_default();
    assert!(!recorded.contains("git "), "git was run: {recorded}");
}

#[test]
fn the_test_side_time_form_is_the_one_date_gives() {
    // `common::iso_at` is an independent copy of the product's conversion, tied here to the `date` command (GNU, as `log_time` already uses). Failing examples would be a shift of a second (`1_000`), of a day (the leap day and the end of the year).
    let instants: [i64; 8] = [
        0,
        1_000,
        951_782_400_000,
        1_709_164_800_999,
        1_735_689_599_000,
        1_735_689_600_000,
        1_792_142_709_123,
        4_102_444_799_999,
    ];
    for ms in instants {
        let out = Command::new("date")
            .args(["-u", "-d", &format!("@{}", ms / 1000), "+%Y-%m-%dT%H:%M:%S"])
            .output()
            .expect("date");
        let want = format!("{}.{:03}Z", text(&out.stdout).trim(), ms % 1000);
        assert_eq!(common::iso_at(ms), want, "{ms}");
    }
    assert_eq!(common::iso_at(1_792_142_709_123), "2026-10-16T09:25:09.123Z");
}

/// One line of a Claude transcript: `user` and `assistant` lines are the session doing something at `at_ms`, and a `turn_duration` one carries the length of the turn that ended then.
fn transcript_line(kind: &str, at_ms: i64, turn_ms: Option<i64>) -> String {
    let subtype = turn_ms.map_or(String::new(), |ms| {
        format!(r#","subtype":"turn_duration","durationMs":{ms}"#)
    });
    format!(
        r#"{{"type":"{kind}"{subtype},"timestamp":"{}"}}"#,
        common::iso_at(at_ms)
    ) + "\n"
}

#[test]
fn once_gives_a_session_the_bar_its_conversation_record_builds_and_writes_nothing() {
    // The record: a line three hours ago, a turn of 50 minutes that ended an hour ago (no line inside it, as when one long tool ran), and a line half a minute ago. With ticks of 20
    // minutes the last ticks are busy, the ticks the turn covers are busy though no line is in them, the ones between are idle, and what is older than the first line is none.
    let scratch = Scratch::new("watch-bar");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let now = now_ms();
    let minute = 60_000;
    let record = [
        transcript_line("user", now - 180 * minute, None),
        transcript_line("system", now - 60 * minute, Some(50 * minute)),
        transcript_line("assistant", now - 30_000, None),
    ]
    .concat();
    put_live_session(&home, Some(&record));
    let (tree_before, home_before) = (listing(&root), listing(&home));
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let panel = common::json_of(&done);
    let (tick_seconds, ticks) = bar_of(&panel);
    assert_eq!(tick_seconds, 1200);
    assert_eq!(ticks.len(), 24, "{ticks:?}");
    assert!(
        ticks[22..].contains(&"busy".to_string()),
        "the line half a minute ago: {ticks:?}"
    );
    // The cut is on multiples of 20 minutes, so where the ticks fall depends on the minute the test runs in. The tick `j` before the last covers `[s + 20(j - 1), s + 20j]` minutes ago, with
    // `s` (0 to 20) the minutes the current tick has gone by. The turn is 110 to 60 minutes ago, and so for every `s`: the ticks 4 and 5 before the last (indexes 19 and 18) lie inside it, with no line in
    // them; the tick 2 before the last (index 21) lies after it and before the line of half a minute ago; the tick 7 before the last (index 16) lies between the turn and the first line.
    assert!(
        ticks[18..=19].iter().all(|tick| tick == "busy"),
        "the turn covers them with no line in them: {ticks:?}"
    );
    assert_eq!(ticks[21], "idle", "after the turn and before the last line: {ticks:?}");
    assert_eq!(ticks[16], "idle", "between the first line and the turn: {ticks:?}");
    assert!(
        ticks[..12].iter().all(|tick| tick == "none"),
        "before the record: {ticks:?}"
    );
    // The bar's raw values are the record's: the row's status (`busy` in this record) does not overrule the last tick.
    assert_eq!(panel["sessions"][0]["status"], "busy");
    // The text form draws it: a third row under the title and the metadata, as long as the terminal's width allows (a pipe is 100 columns: 20 ticks, 6h40m).
    let shown = command(&root, &["watch", "--once"], &path, &home, "en")
        .output()
        .unwrap();
    assert_eq!(shown.status.code(), Some(0), "{}", text(&shown.stderr));
    let screen = text(&shown.stdout);
    let bar_row = screen
        .lines()
        .find(|row| row.contains("6h40m"))
        .unwrap_or_else(|| panic!("{screen}"));
    assert!(
        bar_row.contains('█') && bar_row.contains('▁') && bar_row.contains('·'),
        "{bar_row}"
    );
    // Reading the record writes nothing, in the clone or in HOME.
    assert_eq!(listing(&root), tree_before, "a file was written in the clone");
    assert_eq!(listing(&home), home_before, "a file was written in HOME");
}

#[test]
fn the_tick_length_of_the_setting_changes_the_bar_and_a_value_that_makes_no_sense_is_the_default() {
    let minute = 60_000;
    let now = now_ms();
    let record = [
        transcript_line("user", now - 180 * minute, None),
        transcript_line("assistant", now - 30_000, None),
    ]
    .concat();
    let panel_with = |name: &str, config: &str| {
        let scratch = Scratch::new(name);
        let FakeClone { root, path, home, .. } = setup(&scratch, &[(CONFIG, config)]);
        put_live_session(&home, Some(&record));
        let done = run(&root, &["watch", "--once", "--json"], &path, &home);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        bar_of(&common::json_of(&done))
    };
    // Passing example: 5 minutes. A tick is 300 seconds, the 24 ticks reach back two hours, so the line of three hours ago is out of sight and the record covers every tick: the ticks before the last
    // two are idle, and none is `none`.
    let (seconds, ticks) = panel_with("watch-bar-5", "[watch]\nsession_tick_minutes = 5\n");
    assert_eq!(seconds, 300);
    assert!(ticks[..22].iter().all(|tick| tick == "idle"), "{ticks:?}");
    assert!(ticks[22..].contains(&"busy".to_string()), "{ticks:?}");
    // Failing examples: 0 and more than a day are read as the default 20 minutes (1200 seconds), not as a bar with no ticks.
    assert_eq!(panel_with("watch-bar-0", "[watch]\nsession_tick_minutes = 0\n").0, 1200);
    assert_eq!(
        panel_with("watch-bar-big", "[watch]\nsession_tick_minutes = 5000\n").0,
        1200
    );
}
