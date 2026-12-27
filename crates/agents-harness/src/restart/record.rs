//! The record of harness restart (→ docs/decisions/restart.md#再起動したセッションは-tmux-のペインの記録で名乗る).
//!
//! That a restart was done is recorded in the tmux user option of that pane (`@agents-harness-restart`). The responses before the restart may not
//! remain in the conversation record, and the restarted side cannot trace from the conversation that "I ran restart". The record is written at the head of the delayed sequence, just before
//! `respawn-pane`, so it is not written with `--check` or when tmux did not accept it. The record attaches only to that pane, and disappears if the pane or the tmux server
//! disappears (no file is written). The value is one line of JSON, and has the mode, the time of the run, the delayed seconds, the previous session id, the previous claude pid, the location, and the role.
//! When an Organizer restarted, who ran it (`by_pane`, `by_role`, `by_session`) is added. These are made optional fields
//! (when the version is raised, the new SessionStart reads a record written by an old restart).
//!
//! The restarted side reads by 2 paths. The SessionStart hook (`crates/agents-harness/src/hooks/session_start.rs`) outputs one line of notice,
//! and `--status` outputs the same judgment at any time (Codex has no SessionStart notice, so this is the only path). It claims only when the time this pane's agent started is between
//! `CLOCK_SLACK` seconds before the record's time and "the delayed seconds + `WINDOW` seconds" after, and, for resume, the conversation id is the same as the record's previous session id (`verdict`). What is compared
//! is clocks since boot (the record's `requested_boot` and the agent's starttime; → docs/decisions/restart.md#restart-の名乗りは時計の誤差を見込んだウィンドウで比べる). This is so that a clone that restarted by another means after an old record does not wrongly
//! claim. A record that has no `requested_boot` is not read, as a broken record (→ docs/decisions/restart.md#restart-の記録は起動からの時計が無ければ壊れた記録として読まない). The record is not erased after reading, and is overwritten at the next restart. If `by_pane`
//! differs from its own pane, the restarted side says "restarted from an Organizer's pane".

use std::env;
use std::path::Path;

use crate::agent_process::{find_agent, parent_pid, process_started_boot};
use crate::msg;
use crate::own_agent::{Running, require_in_pane_on};
use crate::pin;
use crate::process::tmux::{Tmux, Unanswered, probe};
use crate::pyjson::{self, value::Json};
use crate::pyshlex;
use crate::tmux_server::require_same_server_on;

use super::start_command;

/// The tmux user option of the pane where the record that a restart was done is placed.
pub const OPTION: &str = "@agents-harness-restart";
/// The width within which the start time is taken as "the restart of this record" (after the time of the run plus the delayed seconds).
const WINDOW: i64 = 60;
/// The width allowed before the time of the run (seconds).
const CLOCK_SLACK: f64 = 0.5;

/// A record (fields that always exist, and optional fields).
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub mode: String,
    pub requested: i64,
    pub delay: i64,
    pub previous: String,
    pub pid: i64,
    pub root: String,
    pub role: String,
    pub requested_boot: f64,
    pub by_pane: Option<String>,
    pub by_role: Option<String>,
    pub by_session: Option<String>,
}

impl Record {
    /// The value written to the pane's option (one line of JSON. Separators are compacted, and not escaped to ASCII). The `by_*` fields
    /// that are `Some` follow the fixed ones, in the order by_pane, by_role, by_session. `requested_boot` is the clock seconds since boot at the time of the run, rounded to 3 decimal places.
    pub fn value(&self) -> String {
        let mut entries = vec![
            ("mode", Json::str(&self.mode)),
            ("requested", Json::Int(self.requested)),
            ("delay", Json::Int(self.delay)),
            ("previous", Json::str(&self.previous)),
            ("pid", Json::Int(self.pid)),
            ("root", Json::str(&self.root)),
            ("role", Json::str(&self.role)),
            ("requested_boot", Json::Float(round3(self.requested_boot))),
        ];
        let by = [
            ("by_pane", &self.by_pane),
            ("by_role", &self.by_role),
            ("by_session", &self.by_session),
        ];
        entries.extend(
            by.into_iter()
                .filter_map(|(key, value)| Some((key, Json::str(value.as_ref()?)))),
        );
        pyjson::dump::dumps_compact(&Json::object(entries), false)
    }
}

/// Python's `round(value, 3)` (the nearest 3 decimal digits. Ties go to even).
fn round3(value: f64) -> f64 {
    format!("{value:.3}").parse().unwrap_or(value)
}

/// The command handed to the tmux server. After the delay, writes the record, restarts the pane, and types in the launch line. `run-shell` expands the string
/// passed as a tmux format, so `#` is made `##` (otherwise `#S` in a flag value would be replaced by the session name;
/// measured on tmux 3.4). The same treatment applies to the record's JSON (which contains the location path).
/// `start_command` is the command the pane was started with (`Tmux::pane_start_command`; None when unreadable). The four paths that restart a pane (its own, an Organizer's, the dashboard's, the watch's) all
/// build the sequence here, so a pane whose start command launches an agent is refused here, for all four alike (→ `start_command`).
pub fn tmux_args(
    pane: &str,
    root: &Path,
    line: &str,
    record: &str,
    delay: i64,
    start_command: Option<&str>,
) -> Result<Vec<String>, String> {
    if let Some(reason) = start_command::refusal(pane, start_command, Some(line)) {
        return Err(reason);
    }
    let sequence = format!(
        "set-option -p -t {pane} {OPTION} {} ; respawn-pane -k -t {pane} -c {} ; send-keys -t {pane} -l {} ; send-keys -t {pane} Enter",
        pyshlex::quote(record),
        pyshlex::quote(&root.display().to_string()),
        pyshlex::quote(line)
    )
    .replace('#', "##");
    Ok([
        "tmux",
        "run-shell",
        "-b",
        "-d",
        &delay.to_string(),
        "-C",
        "-t",
        pane,
        &sequence,
    ]
    .iter()
    .map(std::string::ToString::to_string)
    .collect())
}

/// Reads an option value as a record. None if it is not JSON, a field is missing, or a type is wrong (a broken record does not claim).
pub fn parse_record(text: &str) -> Option<Record> {
    let record: serde_json::Value = serde_json::from_str(text).ok()?;
    let object = record.as_object()?;
    let text_of = |key: &str| object.get(key).and_then(serde_json::Value::as_str).map(str::to_string);
    let int_of = |key: &str| {
        object
            .get(key)
            .and_then(|value| if value.is_i64() { value.as_i64() } else { None })
    };
    let optional = |key: &str| -> Result<Option<String>, ()> {
        match object.get(key) {
            None => Ok(None),
            Some(serde_json::Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(()),
        }
    };
    let requested_boot = object
        .get("requested_boot")
        .filter(|value| value.is_number())
        .and_then(serde_json::Value::as_f64)?;
    Some(Record {
        mode: text_of("mode")?,
        requested: int_of("requested")?,
        delay: int_of("delay")?,
        previous: text_of("previous")?,
        pid: int_of("pid")?,
        root: text_of("root")?,
        role: text_of("role")?,
        requested_boot,
        by_pane: optional("by_pane").ok()?,
        by_role: optional("by_role").ok()?,
        by_session: optional("by_session").ok()?,
    })
}

/// Reads the record from the pane's option (calls tmux only once). None if absent, unreadable, or broken.
pub fn read_record(tmux: &Tmux, pane: &str) -> Result<Option<Record>, Unanswered> {
    let text = tmux.ask(&["show-options", "-p", "-t", pane, "-v", OPTION])?;
    Ok(text.and_then(|text| parse_record(&text)))
}

/// Python's `time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(seconds))`.
fn local_time(seconds: i64) -> String {
    crate::clock::local(seconds, ' ')
}

/// Whether this pane's agent started from the restart of the record. (whether it claims, the reason or the notice text).
///
/// The stages run in this order, and the first one that settles the result returns: no record, no start time, outside the window (`in_window`),
/// a different conversation for `--resume` (`other_session`); when all pass, it builds the notice (`by_pane_text`, `restarted_text`).
pub fn verdict(record: Option<&Record>, started_boot: Option<f64>, session: &str, pane: &str) -> (bool, String) {
    let Some(record) = record else {
        return (false, no_record_text());
    };
    let when = local_time(record.requested);
    let Some(started) = started_boot else {
        return (false, no_start_text());
    };
    if !in_window(record, started) {
        return (false, outside_window_text(record, &when));
    }
    if other_session(record, session) {
        return (false, other_session_text(record, session, &when));
    }
    let by = by_pane_text(record, pane);
    (true, restarted_text(record, &by, &when))
}

/// `text`, or `fallback` when `text` is empty.
fn or_fallback(text: &str, fallback: String) -> String {
    if text.is_empty() { fallback } else { text.to_string() }
}

/// The word shown for a conversation id that is empty.
fn none_text() -> String {
    msg!("restart.status_none", "無し")
}

/// The reason when the pane has no record (or it cannot be read).
fn no_record_text() -> String {
    msg!(
        "restart.status_no_record",
        "このペインに harness restart の記録（{option}）が無いか、読めない",
        option = OPTION
    )
}

/// The reason when the time the agent started cannot be read.
fn no_start_text() -> String {
    msg!(
        "restart.status_no_start",
        "このペインのエージェントの起きた時刻を読めない"
    )
}

/// Whether the agent started inside the window of the record. `started_boot` is compared with the record's `requested_boot`, clock against clock since boot
/// (→ docs/decisions/restart.md#restart-の名乗りは時計の誤差を見込んだウィンドウで比べる; even if the conversion to wall-clock time drifts on WSL2, both values are fixed
/// at the time of the run and the time of the start, so the judgment does not change). The window starts `CLOCK_SLACK` seconds before the record
/// and ends the delayed seconds + `WINDOW` seconds after it. A record left after the machine was rebooted has a smaller clock since boot,
/// so it is outside the window and does not claim.
fn in_window(record: &Record, started: f64) -> bool {
    let base = record.requested_boot;
    let (low, high) = (base - CLOCK_SLACK, base + (record.delay + WINDOW) as f64);
    low <= started && started <= high
}

/// The reason when the agent did not start inside the window of the record.
fn outside_window_text(record: &Record, when: &str) -> String {
    msg!(
        "restart.status_outside_window",
        "記録は {when} の restart --{mode} だが、このペインのエージェントはその {seconds} 秒の間に起きていない（別の手段で再起動したか、記録が古い）",
        when = when,
        mode = record.mode,
        seconds = record.delay + WINDOW
    )
}

/// Whether the record is for `--resume` and the conversation id now differs from the previous one in the record.
fn other_session(record: &Record, session: &str) -> bool {
    record.mode == "resume" && record.previous != session
}

/// The reason when the conversation id of a `--resume` differs from the record.
fn other_session_text(record: &Record, session: &str, when: &str) -> String {
    msg!(
        "restart.status_other_session",
        "記録は {when} の restart --resume だが、会話の id が違う（記録 {recorded}・今 {current}）",
        when = when,
        recorded = or_fallback(&record.previous, none_text()),
        current = or_fallback(session, none_text())
    )
}

/// The part of the notice that says who ran the restart. If the record's `by_pane` differs from `pane` (this pane), it says the pane was restarted from another pane
/// (an Organizer). Empty for its own pane, and for an old record with no `by_*`.
fn by_pane_text(record: &Record, pane: &str) -> String {
    match &record.by_pane {
        Some(by_pane) if !by_pane.is_empty() && by_pane != pane => msg!(
            "restart.status_by",
            " {role} のペイン（{by_pane}・セッション id {session}）から",
            role = or_fallback(
                record.by_role.as_deref().unwrap_or(""),
                msg!("restart.status_other_role", "ほか")
            ),
            by_pane = by_pane,
            session = or_fallback(
                record.by_session.as_deref().unwrap_or(""),
                msg!("restart.status_unknown", "不明")
            )
        ),
        _ => String::new(),
    }
}

/// The notice that this session was restarted. `by` is the result of `by_pane_text`.
fn restarted_text(record: &Record, by: &str, when: &str) -> String {
    msg!(
        "restart.status_restarted",
        "このセッションは{by} harness restart --{mode} で再起動された（打った時刻 {when}・前のセッション id {previous}・\
         前のエージェントの pid {pid}・置き場 {root}・役割 {role}）",
        by = by,
        mode = record.mode,
        when = when,
        previous = or_fallback(&record.previous, none_text()),
        pid = record.pid,
        root = record.root,
        role = record.role
    )
}

/// The one line added to the SessionStart notice. Empty when it cannot claim, and when unreadable. Does not call tmux unless inside a tmux pane.
pub fn session_start_note(session: &str) -> String {
    let pane = env::var("TMUX_PANE").unwrap_or_default();
    if pane.is_empty() || env::var("TMUX").unwrap_or_default().is_empty() || pin::exe::which("tmux").is_none() {
        return String::new();
    }
    // The start of a session is not held up: a tmux that is slow leaves the line out, which `harness restart --status` can still say.
    let tmux = probe();
    let agent = find_agent(parent_pid());
    let hosted = agent.is_some_and(|(pid, agent)| {
        let running = Running {
            pane: pane.clone(),
            pid,
            agent,
            daemon: false,
        };
        require_in_pane_on(&tmux, &running).is_ok()
    });
    if !hosted || require_same_server_on(&tmux).is_err() {
        return String::new();
    }
    let Ok(Some(record)) = read_record(&tmux, &pane) else {
        return String::new();
    };
    let started = agent.and_then(|(pid, _)| process_started_boot(pid));
    let (ok, text) = verdict(Some(&record), started, session, &pane);
    if ok { text } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(extra: &str) -> String {
        format!(
            r#"{{"mode": "resume", "requested": 0, "delay": 2, "previous": "s1", "pid": 7, "root": "/r", "role": "worker", "requested_boot": 100.0{extra}}}"#
        )
    }

    #[test]
    fn parse_rejects_broken_records() {
        assert!(parse_record(&record("")).is_some());
        assert!(parse_record(&record(r#", "by_pane": "%1""#)).is_some());
        assert!(
            parse_record(&record(r#", "by_pane": 3"#)).is_none(),
            "wrong type in an optional field"
        );
        assert!(
            parse_record(&record("").replace(r#""pid": 7"#, r#""pid": true"#)).is_none(),
            "a bool is not taken as an int"
        );
        assert!(parse_record(&record("").replace(r#""requested_boot": 100.0"#, r#""requested_boot": 100"#)).is_some());
        assert!(parse_record("not json").is_none());
    }

    #[test]
    fn verdict_follows_window_and_session() {
        let parsed = parse_record(&record(r#", "by_pane": "%1", "by_role": "organizer""#)).unwrap();
        let (ok, text) = verdict(Some(&parsed), Some(101.0), "s1", "%2");
        assert!(ok, "{text}");
        assert!(
            text.starts_with(
                "このセッションは organizer のペイン（%1・セッション id 不明）から harness restart --resume"
            ),
            "{text}"
        );
        assert!(
            !verdict(Some(&parsed), Some(99.0), "s1", "%2").0,
            "started before the restart was run"
        );
        assert!(!verdict(Some(&parsed), Some(163.0), "s1", "%2").0, "outside the window");
        let (ok, text) = verdict(Some(&parsed), Some(101.0), "other", "%2");
        assert!(!ok && text.contains("会話の id が違う（記録 s1・今 other）"), "{text}");
        assert!(!verdict(None, Some(1.0), "s1", "%2").0);
    }
    #[test]
    fn written_record_reads_back() {
        // A written record can be read back, and a location containing `#` is kept as is.
        let bare = Record {
            mode: "resume".to_string(),
            requested: 1000,
            delay: 2,
            previous: "s-1".to_string(),
            pid: 7,
            root: "/x#y".to_string(),
            role: "worker".to_string(),
            requested_boot: 1000.0,
            by_pane: None,
            by_role: None,
            by_session: None,
        };
        let value = bare.value();
        // The record is compact JSON with the keys in this order, and `requested_boot` is rounded to 3 decimal places.
        assert_eq!(
            value,
            r#"{"mode":"resume","requested":1000,"delay":2,"previous":"s-1","pid":7,"root":"/x#y","role":"worker","requested_boot":1000.0}"#
        );
        let read = parse_record(&value).expect("cannot read back the written record");
        assert_eq!((read.root.as_str(), read.requested_boot), ("/x#y", 1000.0));
        let by = Record {
            mode: "new".to_string(),
            requested: 5,
            delay: 0,
            previous: String::new(),
            pid: 7,
            root: "/r".to_string(),
            role: "worker".to_string(),
            requested_boot: 12.34567,
            by_pane: Some("%1".to_string()),
            by_role: Some("organizer".to_string()),
            by_session: Some("o-1".to_string()),
        };
        assert_eq!(
            by.value(),
            r#"{"mode":"new","requested":5,"delay":0,"previous":"","pid":7,"root":"/r","role":"worker","requested_boot":12.346,"by_pane":"%1","by_role":"organizer","by_session":"o-1"}"#
        );
        // A broken record is not read (a missing field, a wrong type, no clock since boot).
        let good: serde_json::Value = serde_json::from_str(&value).unwrap();
        let without = |key: &str| {
            let mut copy = good.clone();
            copy.as_object_mut().unwrap().remove(key);
            copy.to_string()
        };
        let with = |key: &str, field: serde_json::Value| {
            let mut copy = good.clone();
            copy[key] = field;
            copy.to_string()
        };
        for (label, text) in [
            ("not JSON", "mode=resume".to_string()),
            ("a field is missing", without("previous")),
            ("wrong type", with("requested", "1000".into())),
            ("a boolean read as a number", with("pid", true.into())),
            (
                "wrong type for the clock since boot",
                with("requested_boot", "500".into()),
            ),
            ("no clock since boot", without("requested_boot")),
        ] {
            assert!(parse_record(&text).is_none(), "read a broken record ({label}): {text}");
        }
    }

    #[test]
    fn tmux_sequence_writes_record_first() {
        // The record is written before respawn-pane, and `#` is made `##`.
        let args = tmux_args("%3", Path::new("/r"), "L", r#"{"root":"/r#a"}"#, 2, None).expect("built");
        assert_eq!(&args[..8], ["tmux", "run-shell", "-b", "-d", "2", "-C", "-t", "%3"]);
        assert_eq!(
            args[8],
            r#"set-option -p -t %3 @agents-harness-restart '{"root":"/r##a"}' ; respawn-pane -k -t %3 -c /r ; send-keys -t %3 -l L ; send-keys -t %3 Enter"#
        );
    }

    #[test]
    fn the_sequence_is_not_built_for_a_pane_whose_start_command_launches_an_agent() {
        // Failing example: the measured downstream-repository form (a shell that runs `claude`), which `respawn-pane` without a command would run again with no `AGENT_ROLE`.
        let launches = r#"zsh -ic "claude -r 0123 --model opus; exec zsh""#;
        let refused = tmux_args("%3", Path::new("/r"), "L", "{}", 0, Some(launches)).expect_err("refused");
        assert!(refused.contains("%3") && refused.contains(launches), "{refused}");
        // Passing examples: the start commands that restart today (none, a bare shell, a wrapper that ends in a shell), and one that could not be read.
        for start in [None, Some("zsh"), Some("env FOO=1 zsh -i")] {
            let args = tmux_args("%3", Path::new("/r"), "L", "{}", 0, start).expect("built");
            assert!(args[8].contains("respawn-pane -k -t %3 -c /r ;"), "{start:?}");
        }
    }

    #[test]
    fn verdict_rows() {
        // (whether it is expected to claim, record, start time, current conversation id, description)
        type Row<'a> = (bool, Option<&'a Record>, Option<f64>, &'a str, &'a str);

        let base = Record {
            mode: "resume".to_string(),
            requested: 1000,
            delay: 2,
            previous: "s-1".to_string(),
            pid: 7,
            root: "/x#y".to_string(),
            role: "worker".to_string(),
            requested_boot: 1000.0,
            by_pane: None,
            by_role: None,
            by_session: None,
        };
        let high = 1000.0 + (base.delay + WINDOW) as f64;
        let new = Record {
            mode: "new".to_string(),
            ..base.clone()
        };
        let rows: &[Row] = &[
            (
                true,
                Some(&base),
                Some(1003.5),
                "s-1",
                "inside the window, same conversation id",
            ),
            (false, None, Some(1003.5), "s-1", "no record"),
            (false, Some(&base), None, "s-1", "cannot read the start time"),
            (
                false,
                Some(&base),
                Some(999.0),
                "s-1",
                "started before the restart was run",
            ),
            (
                true,
                Some(&base),
                Some(999.7),
                "s-1",
                "within the clock tick of the time it was run",
            ),
            (false, Some(&base), Some(high + 1.0), "s-1", "started after the window"),
            (
                false,
                Some(&base),
                Some(1003.5),
                "s-2",
                "resume but the conversation id differs",
            ),
            (
                true,
                Some(&new),
                Some(1003.5),
                "s-2",
                "with new the conversation id changes",
            ),
        ];
        for (want, record, started, session, label) in rows {
            let (got, text) = verdict(*record, *started, session, "");
            assert_eq!(got, *want, "{label}: {text}");
            if got {
                assert!(text.contains("harness restart"), "{label}: {text}");
            }
        }
        // Compared clock against clock since boot. Even if far from the time of the run (wall clock), it claims if the value since boot is inside the window.
        let boot = Record {
            requested_boot: 500.0,
            ..base.clone()
        };
        assert!(verdict(Some(&boot), Some(500.4), "s-1", "").0);
        assert!(!verdict(Some(&boot), Some(500.0 + 62.0 + 10.0), "s-1", "").0);
        // Who ran it. A record run from another pane says so, and a record from its own pane or an old one with no by_* is as before.
        let by = Record {
            by_pane: Some("%1".to_string()),
            by_role: Some("organizer".to_string()),
            by_session: Some("o-1".to_string()),
            ..base.clone()
        };
        let (ok, text) = verdict(Some(&by), Some(1003.5), "s-1", "%2");
        assert!(
            ok && text.contains("organizer のペイン（%1・セッション id o-1）から harness restart --resume"),
            "{text}"
        );
        let (ok, text) = verdict(Some(&by), Some(1003.5), "s-1", "%1");
        assert!(ok && !text.contains("のペイン（"), "{text}");
        let (ok, text) = verdict(Some(&base), Some(1003.5), "s-1", "%2");
        assert!(ok && !text.contains("のペイン（"), "{text}");
    }

    #[test]
    fn a_restart_the_watcher_decided_is_told_under_the_name_watch_with_the_pane_of_the_watcher_or_the_word_watch() {
        let base = Record {
            mode: "resume".to_string(),
            requested: 1000,
            delay: 0,
            previous: "s-1".to_string(),
            pid: 7,
            root: "/r".to_string(),
            role: "worker".to_string(),
            requested_boot: 1000.0,
            by_pane: Some("%3".to_string()),
            by_role: Some("watch".to_string()),
            by_session: Some(String::new()),
        };
        // The watcher in a tmux pane names the pane. Failing example: the same record read in the watcher's own pane says nothing about who ran it.
        let (ok, text) = verdict(Some(&base), Some(1000.5), "s-1", "%2");
        assert!(
            ok && text.contains("watch のペイン（%3・セッション id 不明）から harness restart --resume"),
            "{text}"
        );
        let (ok, text) = verdict(Some(&base), Some(1000.5), "s-1", "%3");
        assert!(ok && !text.contains("のペイン（"), "{text}");
        // The watcher outside tmux has no pane, so the record carries the word `watch` in its place, and the sentence repeats it.
        let outside = Record {
            by_pane: Some("watch".to_string()),
            ..base
        };
        let (ok, text) = verdict(Some(&outside), Some(1000.5), "s-1", "%2");
        assert!(
            ok && text.contains("watch のペイン（watch・セッション id 不明）から"),
            "{text}"
        );
    }

    fn sample_record() -> Record {
        Record {
            mode: "resume".to_string(),
            requested: 1000,
            delay: 2,
            previous: "s-1".to_string(),
            pid: 7,
            root: "/r".to_string(),
            role: "worker".to_string(),
            requested_boot: 1000.0,
            by_pane: None,
            by_role: None,
            by_session: None,
        }
    }

    #[test]
    fn in_window_edges() {
        let record = sample_record();
        let high = 1000.0 + (record.delay + WINDOW) as f64;
        assert!(in_window(&record, 1000.0), "the time it was run");
        assert!(
            in_window(&record, 1000.0 - CLOCK_SLACK),
            "start of the window (within the clock tick)"
        );
        assert!(
            !in_window(&record, 1000.0 - CLOCK_SLACK - 0.1),
            "before the start of the window"
        );
        assert!(in_window(&record, high), "end of the window");
        assert!(!in_window(&record, high + 0.1), "after the end of the window");
    }

    #[test]
    fn other_session_only_for_resume() {
        let record = sample_record();
        assert!(!other_session(&record, "s-1"), "resume with the same id");
        assert!(other_session(&record, "s-2"), "resume with a different id");
        assert!(other_session(&record, ""), "resume with an empty current id");
        let new = Record {
            mode: "new".to_string(),
            ..record
        };
        assert!(!other_session(&new, "s-2"), "with new the id changes");
    }

    #[test]
    fn by_pane_text_names_only_other_panes() {
        let by = Record {
            by_pane: Some("%1".to_string()),
            by_role: Some("organizer".to_string()),
            by_session: Some("o-1".to_string()),
            ..sample_record()
        };
        assert_eq!(
            by_pane_text(&by, "%2"),
            " organizer のペイン（%1・セッション id o-1）から"
        );
        assert_eq!(by_pane_text(&by, "%1"), "", "own pane");
        let bare = Record {
            by_role: None,
            by_session: Some(String::new()),
            ..by.clone()
        };
        assert_eq!(
            by_pane_text(&bare, "%2"),
            " ほか のペイン（%1・セッション id 不明）から",
            "no role and no id"
        );
        let empty = Record {
            by_pane: Some(String::new()),
            ..by
        };
        assert_eq!(by_pane_text(&empty, "%2"), "", "by_pane is empty");
        assert_eq!(by_pane_text(&sample_record(), "%2"), "", "an old record without by_*");
    }

    #[test]
    fn status_texts_fill_in_the_record() {
        let record = Record {
            previous: String::new(),
            ..sample_record()
        };
        assert!(or_fallback("", none_text()) == "無し" && or_fallback("x", none_text()) == "x");
        let text = restarted_text(&record, "", "T");
        assert!(
            text.contains("前のセッション id 無し") && text.contains("打った時刻 T"),
            "{text}"
        );
        let text = other_session_text(&record, "", "T");
        assert!(
            text.contains("（記録 無し・今 無し）") && text.starts_with("記録は T の"),
            "{text}"
        );
        let text = outside_window_text(&record, "T");
        assert!(
            text.contains("その 62 秒の間") && text.contains("restart --resume"),
            "{text}"
        );
    }
}
