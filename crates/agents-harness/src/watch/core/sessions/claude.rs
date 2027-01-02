//! Reading the live Claude Code sessions. Pure: no filesystem, no processes.
//!
//! Claude Code writes `~/.claude/sessions/<pid>.json` per session and rewrites it whenever the state changes. **A file existing does not mean the session is alive.** The json of a
//! session that died stays behind, so whether a session is alive is decided from the pid (`is_live_session`). What lives here is the reading and the folding: one json into one
//! row, the ordering, and the model and context size out of the tail of a transcript.

use serde_json::Value;

use crate::session_status::Status;
use crate::watch::core::types::session::AgentSessionRow;

/// The fields read out of one session file.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentSessionRecord {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    /// The session's name, which a title hook may rewrite.
    pub name: Option<String>,
    /// busy / idle / shell / waiting, and sometimes absent.
    pub status: Option<String>,
    pub started_at_ms: Option<i64>,
    /// When the status last changed.
    pub status_updated_at_ms: Option<i64>,
    pub kind: Option<String>,
    /// How it was started. The non-interactive entrypoint (`sdk-cli`) is filtered out by `is_interactive_session`.
    pub entrypoint: Option<String>,
    /// The version it started with. Older files do not have it.
    pub version: Option<String>,
    /// The `starttime` of the process, which the CLI records so that a reused pid can be told apart from the original. Digits as written, not a date.
    pub proc_start: Option<String>,
    /// The tmux pane the CLI says it runs in, as `<session name>:<window id>.<pane id>`. Older files and sessions outside tmux do not have it.
    pub tmux: Option<String>,
    /// The socket the session takes messages on, by its full path. Older files do not have it.
    pub messaging_socket: Option<String>,
}

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn number(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64).filter(|number| number.is_finite())
}

/// A clock-tick count as written. The CLI writes it as a string; a number is accepted too, so that the comparison does not start failing silently if that ever changes.
fn ticks(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => {
            (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())).then(|| text.clone())
        }
        Value::Number(number) => number.as_u64().map(|ticks| ticks.to_string()),
        _ => None,
    }
}

/// The pid as written: a whole number from 1 to `u32::MAX`. A string of decimal digits is taken too (as `ticks` takes a number), so that a file written by another tool that quotes it is still read.
fn pid_of(value: Option<&Value>) -> Option<f64> {
    let pid = match value? {
        Value::String(text) => {
            if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            text.parse::<f64>().ok()?
        }
        other => number(Some(other))?,
    };
    (pid >= 1.0 && pid.fract() == 0.0 && pid <= f64::from(u32::MAX)).then_some(pid)
}

/// Reads one file. Without a readable pid and session id it is not a session and returns None.
pub fn parse_agent_session(raw: &str) -> Option<AgentSessionRecord> {
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let object = parsed.as_object()?;
    let pid = pid_of(object.get("pid"))?;
    let session_id = text(object.get("sessionId"))?;
    let millis = |key: &str| number(object.get(key)).map(|value| value as i64);
    Some(AgentSessionRecord {
        pid: pid as u32,
        session_id,
        cwd: text(object.get("cwd")).unwrap_or_default(),
        name: text(object.get("name")),
        status: text(object.get("status")),
        started_at_ms: millis("startedAt"),
        status_updated_at_ms: millis("statusUpdatedAt").or_else(|| millis("updatedAt")),
        kind: text(object.get("kind")),
        entrypoint: text(object.get("entrypoint")),
        version: text(object.get("version")),
        proc_start: ticks(object.get("procStart")),
        tmux: text(object.get("tmux")),
        messaging_socket: text(object.get("messagingSocketPath")),
    })
}

/// Whether a `ps` command column is the CLI itself.
///
/// Two shapes run side by side on one machine: `claude …`, and the versioned binary a background session execs, `~/.local/share/claude/versions/2.1.267 --session-id …`, whose last path
/// segment is the version, not a name. So what counts is a path segment `claude` anywhere in the command (the pattern `(^|/)claude(/|\s|$)`), a strict widening of matching only the
/// argv[0] basename. `@anthropic-ai/claude-code/cli.js` is not a match: its segment is `claude-code`.
pub fn is_claude_command(command: &str) -> bool {
    command.match_indices("claude").any(|(at, word)| {
        let before = command[..at].chars().next_back();
        let after = command[at + word.len()..].chars().next();
        before.is_none_or(|ch| ch == '/') && after.is_none_or(|ch| ch == '/' || ch.is_whitespace())
    })
}

/// What the OS says about one session's pid, gathered by `io`.
///
/// `None` carries meaning here. A `command` of None is "`ps` had no row", not "the row was empty", and a `proc_start_ticks` of None is "`/proc` could not be read", not "it started at
/// tick zero". `is_live_session` turns on both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PidEvidence {
    /// `kill(pid, 0)` succeeded outright. EPERM is false.
    pub signalable: bool,
    /// `starttime` from `/proc/<pid>/stat`, or None where `/proc` could not be read.
    pub proc_start_ticks: Option<String>,
    /// The `ps` row's command, or None when `ps` had no row for this pid.
    pub command: Option<String>,
    /// Whether `ps` failed as a whole. A property of the snapshot rather than of the pid, carried here so that the decision reads as one table.
    pub ps_failed: bool,
}

/// Whether the session this record describes is the process still running at its pid.
///
/// Three separate ways a dead session used to be shown as live, all seen on one machine: a session that died in June sat in the panel in September because its pid had been taken over by
/// a thread of a root daemon.
pub fn is_live_session(record: &AgentSessionRecord, evidence: &PidEvidence) -> bool {
    // 1. The signal. The CLI runs as the user watching it, so a pid this process may not signal is not one of its sessions (EPERM is dead here).
    if !evidence.signalable {
        return false;
    }
    // 2. The start time. Over a watch lasting days, pids come round again; the record carries the process's `starttime` for exactly this comparison. Where either side is missing
    //    (no `/proc`, or a record written before the field existed) the question is left to the others rather than answered by a guess.
    if let (Some(recorded), Some(running)) = (&record.proc_start, &evidence.proc_start_ticks)
        && recorded != running
    {
        return false;
    }
    // 3. The command. A pid with no `ps` row is running nothing this can recognise (a thread of another user's process has no row of its own, yet `/proc/<tid>/stat` still reads).
    //    Only a `ps` that failed outright is worth waiving the check for, because then no pid has a row.
    match &evidence.command {
        None => evidence.ps_failed,
        Some(command) => is_claude_command(command),
    }
}

/// Whether a session belongs in the list. The `sdk-cli` entrypoint is a programmatic invocation, not a person at a terminal; dozens of those accumulate and make "how many
/// conversations are running on this machine" unreadable, so they are dropped.
pub fn is_interactive_session(record: &AgentSessionRecord) -> bool {
    record.entrypoint.as_deref() != Some("sdk-cli")
}

/// The working tree's name: the last segment of the cwd. That is the unit that tells several checkouts apart, and the other CLI's rows use the same one.
pub fn tree_label(cwd: &str) -> String {
    cwd.split('/').rfind(|part| !part.is_empty()).unwrap_or(cwd).to_string()
}

/// Drops the clone-name prefix from a session name, since the table has a CLONE column already.
fn short_session_name(name: Option<&str>, tree: &str) -> String {
    match name {
        None => "(unnamed)".to_string(),
        Some(name) => name
            .strip_prefix(tree)
            .and_then(|rest| rest.strip_prefix(' '))
            .unwrap_or(name)
            .to_string(),
    }
}

/// Shortens a model id for display (`claude-opus-5[1m]` becomes `opus-5[1m]`, and a trailing `-20250101` date goes).
fn short_model_name(model: &str) -> String {
    let model = model.strip_prefix("claude-").unwrap_or(model);
    match model.rsplit_once('-') {
        Some((head, date)) if date.len() == 8 && date.bytes().all(|byte| byte.is_ascii_digit()) => head.to_string(),
        _ => model.to_string(),
    }
}

/// The line typed to restart a session. `--resume <id>` names the conversation by id; `--continue` would take the newest one in the cwd, which brings up the wrong session whenever
/// two are open in the same checkout.
pub fn claude_resume_command(session_id: &str) -> String {
    format!("claude --resume {session_id}")
}

/// What the transcript yielded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TranscriptTip {
    pub model: Option<String>,
    pub context_tokens: Option<u64>,
}

fn tip_of_line(line: &str) -> Option<TranscriptTip> {
    let record: Value = serde_json::from_str(line).ok()?;
    let message = record.get("message")?.as_object()?;
    let usage = message.get("usage")?.as_object()?;
    let count = |key: &str| {
        usage
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .unwrap_or(0.0)
    };
    let total = count("input_tokens") + count("cache_creation_input_tokens") + count("cache_read_input_tokens");
    Some(TranscriptTip {
        model: message.get("model").and_then(Value::as_str).map(str::to_string),
        context_tokens: (total > 0.0).then_some(total as u64),
    })
}

/// The model and the context size from the last reply on the main thread.
///
/// Lines marked `isSidechain` (a subagent) carry their own usage and would be mixed in. The context figure is `input + cache_creation + cache_read`: what that reply read, a guide to how
/// full the window is, not an exact remainder. The text is the tail of the file, so its first line may be cut in the middle and is skipped as unreadable.
pub fn transcript_tip(text: &str) -> TranscriptTip {
    for line in text.lines().rev() {
        if !line.contains("\"usage\"") || line.contains("\"isSidechain\":true") {
            continue;
        }
        if let Some(tip) = tip_of_line(line) {
            return tip;
        }
    }
    TranscriptTip::default()
}

/// The directory names a cwd may have under `~/.claude/projects/`. Claude Code replaces every character that is not an ASCII letter or digit with `-`, and an older form replaced only
/// `/` and `.`; both are offered (the first is the one in use, the second is the older), so a path with no other character gives one name.
pub fn transcript_slugs(cwd: &str) -> Vec<String> {
    let wide: String = cwd
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    let narrow: String = cwd
        .chars()
        .map(|ch| if ch == '/' || ch == '.' { '-' } else { ch })
        .collect();
    if wide == narrow { vec![wide] } else { vec![wide, narrow] }
}

/// What `io` found out about a session besides its record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowExtra {
    pub tip: TranscriptTip,
    pub is_self: bool,
    /// The tmux pane it is in, or None outside tmux.
    pub pane: Option<String>,
    /// Whether that pane can be used for a restart (`tmux_panes::Placement`).
    pub restartable: bool,
    /// The line to type to restart it, or None when it cannot be resumed.
    pub resume: Option<String>,
    /// `AGENT_ROLE` of the process.
    pub role: Option<String>,
}

/// Folds into one row.
pub fn to_session_row(record: &AgentSessionRecord, now_ms: i64, extra: RowExtra) -> AgentSessionRow {
    let tree = tree_label(&record.cwd);
    AgentSessionRow {
        pid: record.pid,
        agent: "claude".to_string(),
        name: short_session_name(record.name.as_deref(), &tree),
        tree,
        cwd: record.cwd.clone(),
        session_id: Some(record.session_id.clone()),
        role: extra.role,
        status: Status::from_host(record.status.as_deref()),
        model: extra.tip.model.as_deref().map(short_model_name),
        context_tokens: extra.tip.context_tokens,
        idle_seconds: record.status_updated_at_ms.map(|at| elapsed_seconds(now_ms, at)),
        status_at_ms: record.status_updated_at_ms,
        version: record.version.clone(),
        is_self: extra.is_self,
        pane: extra.pane,
        restartable: extra.restartable,
        unrecorded: false,
        // Only the rows built from `ps` alone carry this (the record has the idle time instead).
        started_seconds_ago: None,
        resume: extra.resume,
    }
}

/// Seconds from `at_ms` to `now_ms`, rounded and never negative.
pub fn elapsed_seconds(now_ms: i64, at_ms: i64) -> u64 {
    ((now_ms - at_ms).max(0) as f64 / 1000.0).round() as u64
}

/// The order: busy first, and within that, whatever moved most recently. The sort is stable.
pub fn sort_session_rows(rows: &mut [AgentSessionRow]) {
    let rank = |status: &Status| match status {
        Status::Busy => 0,
        Status::Waiting => 1,
        Status::Shell => 2,
        _ => 3,
    };
    rows.sort_by_key(|row| (rank(&row.status), row.idle_seconds.unwrap_or(u64::MAX)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real `~/.claude/sessions/<pid>.json`, reduced to the fields that are read.
    const RECORD: &str = r#"{"pid":1094,"sessionId":"82272d05-92e4-4fdc-9543-f04d9efa97a3","cwd":"/home/user/site","startedAt":1781190173847,"procStart":"1354","version":"2.1.172","kind":"interactive","entrypoint":"cli","name":"example-session","updatedAt":1781236689097,"status":"shell","statusUpdatedAt":1781236689097}"#;

    fn record(change: impl FnOnce(&mut AgentSessionRecord)) -> AgentSessionRecord {
        let mut record = AgentSessionRecord {
            pid: 1094,
            session_id: "82272d05-92e4-4fdc-9543-f04d9efa97a3".to_string(),
            cwd: "/home/user/site".to_string(),
            name: Some("example-session".to_string()),
            status: Some("shell".to_string()),
            started_at_ms: Some(1_781_190_173_847),
            status_updated_at_ms: Some(1_781_236_689_097),
            kind: Some("interactive".to_string()),
            entrypoint: Some("cli".to_string()),
            version: Some("2.1.172".to_string()),
            proc_start: Some("1354".to_string()),
            tmux: None,
            messaging_socket: None,
        };
        change(&mut record);
        record
    }

    #[test]
    fn a_real_record_is_read_with_proc_start_as_a_string_of_ticks() {
        let parsed = parse_agent_session(RECORD).expect("a session");
        assert_eq!(parsed, record(|_| {}));
    }

    #[test]
    fn proc_start_is_read_in_every_shape_it_can_be_written() {
        // Passing: a string, a number, a record before the field existed (None). Failing: not a tick count, a negative number, a fraction.
        let cases: [(&str, Option<&str>, Option<&str>); 6] = [
            ("a string of digits", Some(r#""1354""#), Some("1354")),
            ("a number is taken too", Some("4234772"), Some("4234772")),
            ("a record written before the field existed", None, None),
            ("something that is not a tick count", Some(r#""abc""#), None),
            ("a negative number", Some("-1"), None),
            ("a fraction", Some("1.5"), None),
        ];
        for (name, value, expected) in cases {
            let raw = match value {
                Some(value) => format!(r#"{{"pid":1,"sessionId":"s","procStart":{value}}}"#),
                None => r#"{"pid":1,"sessionId":"s"}"#.to_string(),
            };
            assert_eq!(
                parse_agent_session(&raw).and_then(|r| r.proc_start).as_deref(),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn a_pid_is_read_as_a_number_or_a_string_of_digits_and_the_tmux_field_as_text() {
        // Passing: a number, a string of digits. Failing: an empty string, a signed string, a fraction in a string, a number past u32, a bool.
        let pid = |value: &str| {
            parse_agent_session(&format!(r#"{{"pid":{value},"sessionId":"s"}}"#)).map(|record| record.pid)
        };
        assert_eq!(pid("7"), Some(7));
        assert_eq!(pid(r#""7""#), Some(7));
        for bad in [r#""""#, r#""-7""#, r#""1.5""#, r#""7 ""#, "4294967296", "true"] {
            assert_eq!(pid(bad), None, "{bad}");
        }
        let tmux = |value: &str| {
            parse_agent_session(&format!(r#"{{"pid":7,"sessionId":"s"{value}}}"#)).and_then(|record| record.tmux)
        };
        assert_eq!(tmux(r#","tmux":"t:@1.%2""#).as_deref(), Some("t:@1.%2"));
        assert_eq!(tmux(r#","tmux":3"#), None);
        assert_eq!(tmux(""), None);
    }

    #[test]
    fn what_is_not_a_session_record_is_refused() {
        // Failing examples: not JSON, not an object, no pid, a pid that is not a whole number, no session id. Passing: the minimum.
        for raw in [
            "not json",
            "[]",
            r#"{"sessionId":"s"}"#,
            r#"{"pid":1.5,"sessionId":"s"}"#,
            r#"{"pid":0,"sessionId":"s"}"#,
            r#"{"pid":1}"#,
            r#"{"pid":1,"sessionId":""}"#,
        ] {
            assert!(parse_agent_session(raw).is_none(), "{raw}");
        }
        let minimum = parse_agent_session(r#"{"pid":7,"sessionId":"s"}"#).expect("a session");
        assert_eq!(
            (
                minimum.cwd.as_str(),
                minimum.status.as_deref(),
                minimum.status_updated_at_ms
            ),
            ("", None, None)
        );
        // updatedAt is the fallback of statusUpdatedAt.
        let fallback = parse_agent_session(r#"{"pid":7,"sessionId":"s","updatedAt":5}"#).unwrap();
        assert_eq!(fallback.status_updated_at_ms, Some(5));
    }

    #[test]
    fn the_cli_is_told_from_the_things_that_only_look_like_it() {
        let cases = [
            ("claude", true),
            (
                "claude --resume 8bccdc61-b535-49dd-a92c-334cc18b4e78 --fork-session",
                true,
            ),
            ("/usr/local/bin/claude", true),
            // A background session execs the versioned binary, whose last path segment is the version.
            (
                "/home/user/.local/share/claude/versions/2.1.267 --session-id 8bccdc61 --permission-mode auto",
                true,
            ),
            ("/home/user/.local/share/claude/versions/2.1.267", true),
            // Not the CLI: the segment is `claude-code`, a name that merely starts with it, and unrelated daemons.
            ("node /home/user/n_m/@anthropic-ai/claude-code/cli.js", false),
            ("claude-code-mode-host", false),
            (
                "/usr/sbin/tailscaled --state=/var/lib/tailscale/tailscaled.state",
                false,
            ),
            ("/usr/lib/systemd/systemd-timesyncd", false),
            ("notclaude", false),
        ];
        for (command, expected) in cases {
            assert_eq!(is_claude_command(command), expected, "{command}");
        }
    }

    fn evidence(signalable: bool, ticks: Option<&str>, command: Option<&str>, ps_failed: bool) -> PidEvidence {
        PidEvidence {
            signalable,
            proc_start_ticks: ticks.map(str::to_string),
            command: command.map(str::to_string),
            ps_failed,
        }
    }

    #[test]
    fn a_session_is_live_only_when_the_three_stages_agree() {
        // Each row names which of the old ways of saying "alive" it overturns, or which one it keeps.
        let cases: Vec<(&str, AgentSessionRecord, PidEvidence, bool)> = vec![
            (
                "a running session",
                record(|r| {
                    r.pid = 1_665_838;
                    r.proc_start = Some("4234772".to_string());
                }),
                evidence(true, Some("4234772"), Some("claude"), false),
                true,
            ),
            (
                // The bug: EPERM used to read as alive, so a pid taken over by a root daemon's thread kept a session that died in June on screen in September.
                "a pid another user holds now",
                record(|_| {}),
                evidence(false, Some("3580"), None, false),
                false,
            ),
            (
                // Even signalable, the tick counts disagree, so the process at that number is not the one the record describes.
                "a pid reused since the record was written",
                record(|_| {}),
                evidence(true, Some("3580"), Some("claude"), false),
                false,
            ),
            (
                // ps ran and had nothing for this pid: a thread has no row of its own.
                "a pid ps has no row for",
                record(|_| {}),
                evidence(true, Some("1354"), None, false),
                false,
            ),
            (
                // The one case the waiver is for: with ps failed, no pid has a row.
                "a pid ps could not be run for at all",
                record(|_| {}),
                evidence(true, Some("1354"), None, true),
                true,
            ),
            (
                "a pid running something else entirely",
                record(|_| {}),
                evidence(true, Some("1354"), Some("/usr/sbin/tailscaled"), false),
                false,
            ),
            (
                "a background session on the versioned binary",
                record(|r| {
                    r.pid = 1_396_556;
                    r.proc_start = Some("3677647".to_string());
                }),
                evidence(
                    true,
                    Some("3677647"),
                    Some("/home/user/.local/share/claude/versions/2.1.267 --session-id 8bccdc61"),
                    false,
                ),
                true,
            ),
            (
                // Not Linux, or /proc unreadable: the tick check abstains rather than guessing.
                "no /proc to compare against",
                record(|_| {}),
                evidence(true, None, Some("claude"), false),
                true,
            ),
            (
                "a record written before procStart existed",
                record(|r| r.proc_start = None),
                evidence(true, Some("3580"), Some("claude"), false),
                true,
            ),
        ];
        for (name, record, evidence, expected) in cases {
            assert_eq!(is_live_session(&record, &evidence), expected, "{name}");
        }
    }

    #[test]
    fn programmatic_sessions_are_not_listed() {
        assert!(is_interactive_session(&record(|_| {})));
        assert!(is_interactive_session(&record(|r| r.entrypoint = None)));
        assert!(!is_interactive_session(&record(
            |r| r.entrypoint = Some("sdk-cli".to_string())
        )));
    }

    #[test]
    fn names_are_shortened_for_the_table() {
        assert_eq!(tree_label("/home/user/Code/site"), "site");
        assert_eq!(tree_label("/home/user/Code/site/"), "site");
        assert_eq!(tree_label("/"), "/");
        assert_eq!(short_session_name(Some("site fix the 404"), "site"), "fix the 404");
        assert_eq!(short_session_name(Some("sitemap"), "site"), "sitemap");
        assert_eq!(short_session_name(None, "site"), "(unnamed)");
        assert_eq!(short_model_name("claude-opus-5[1m]"), "opus-5[1m]");
        assert_eq!(short_model_name("claude-sonnet-4-20250514"), "sonnet-4");
        assert_eq!(short_model_name("gpt-6"), "gpt-6");
        assert_eq!(claude_resume_command("abc"), "claude --resume abc");
    }

    #[test]
    fn the_tip_comes_from_the_last_main_thread_reply() {
        let reply = |model: &str, input: u64, created: u64, read: u64, extra: &str| {
            format!(
                r#"{{"type":"assistant"{extra},"message":{{"model":"{model}","usage":{{"input_tokens":{input},"cache_creation_input_tokens":{created},"cache_read_input_tokens":{read}}}}}}}"#
            )
        };
        let text = [
            "cut in the middle of a line {\"usage\"".to_string(),
            reply("claude-opus-5", 10, 20, 30, ""),
            reply("claude-haiku-5", 1, 1, 1, r#","isSidechain":true"#),
            r#"{"type":"user","message":{"content":"hi"}}"#.to_string(),
        ]
        .join("\n");
        // Passing: the sidechain line and the user line after it are skipped. The sums are added, not summarised.
        assert_eq!(
            transcript_tip(&text),
            TranscriptTip {
                model: Some("claude-opus-5".to_string()),
                context_tokens: Some(60)
            }
        );
        // Failing examples: nothing with usage, and a usage of zero (no context figure, but the model is kept).
        assert_eq!(transcript_tip("{\"a\":1}\n"), TranscriptTip::default());
        assert_eq!(
            transcript_tip(&reply("m", 0, 0, 0, "")),
            TranscriptTip {
                model: Some("m".to_string()),
                context_tokens: None
            }
        );
    }

    #[test]
    fn the_transcript_directory_name_has_one_or_two_candidates() {
        assert_eq!(transcript_slugs("/home/u/site"), ["-home-u-site"]);
        assert_eq!(
            transcript_slugs("/home/u/my_site"),
            ["-home-u-my-site", "-home-u-my_site"]
        );
        assert_eq!(transcript_slugs("/home/u/a.b"), ["-home-u-a-b"]);
    }

    #[test]
    fn a_row_is_folded_from_the_record_and_what_io_found() {
        let now = 1_781_236_689_097 + 90_000;
        let extra = RowExtra {
            tip: TranscriptTip {
                model: Some("claude-opus-5".to_string()),
                context_tokens: Some(1200),
            },
            is_self: true,
            pane: Some("%3".to_string()),
            restartable: true,
            resume: Some("claude --resume x".to_string()),
            role: Some("worker".to_string()),
        };
        let row = to_session_row(&record(|r| r.name = Some("site fix".to_string())), now, extra);
        assert_eq!(
            (
                row.pid,
                row.agent.as_str(),
                row.name.as_str(),
                row.tree.as_str(),
                row.cwd.as_str()
            ),
            (1094, "claude", "fix", "site", "/home/user/site")
        );
        assert_eq!(
            (
                row.session_id.as_deref(),
                row.role.as_deref(),
                row.status.as_str(),
                row.model.as_deref()
            ),
            (
                Some("82272d05-92e4-4fdc-9543-f04d9efa97a3"),
                Some("worker"),
                "shell",
                Some("opus-5")
            )
        );
        assert_eq!(
            (row.idle_seconds, row.status_at_ms, row.is_self, row.unrecorded),
            (Some(90), Some(1_781_236_689_097), true, false)
        );
        assert_eq!(
            (row.pane.as_deref(), row.resume.as_deref()),
            (Some("%3"), Some("claude --resume x"))
        );
        // A status that is absent is `?`, and an absent timestamp gives no idle time.
        let bare = to_session_row(
            &record(|r| {
                r.status = None;
                r.status_updated_at_ms = None;
            }),
            now,
            RowExtra::default(),
        );
        assert_eq!((bare.status.as_str(), bare.idle_seconds), ("?", None));
    }

    #[test]
    fn rows_are_ordered_busy_first_then_by_recent_movement() {
        let row = |pid: u32, status: &str, idle: Option<u64>| {
            let mut row = to_session_row(&record(|r| r.pid = pid), 0, RowExtra::default());
            row.status = Status::from_host(Some(status));
            row.idle_seconds = idle;
            row
        };
        let mut rows = vec![
            row(1, "idle", Some(5)),
            row(2, "busy", Some(100)),
            row(3, "shell", Some(1)),
            row(4, "busy", Some(10)),
            row(5, "waiting", None),
            row(6, "?", None),
        ];
        sort_session_rows(&mut rows);
        assert_eq!(rows.iter().map(|row| row.pid).collect::<Vec<_>>(), [4, 2, 5, 3, 1, 6]);
    }
}
