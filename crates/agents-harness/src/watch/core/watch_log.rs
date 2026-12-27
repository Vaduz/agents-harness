//! Write events out as lines and read them back (`watch.jsonl`). Pure functions; nothing here touches the disk.
//!
//! Events that only ever go to the terminal vanish the moment the watcher is restarted. So they are appended one JSON object per line and replayed
//! at startup. **Each line stands alone** (this is not a JSON array): appending is all that is needed, and a crash mid-write damages exactly one
//! line, which the reader drops and carries on.
//!
//! The rules: at startup at most `RESTORE_LIMIT` (200) events no older than `RESTORE_WITHIN_MS` (12 hours) come back,
//! because a row shows only `HH:MM:SS` and an older one would read as today; a line whose mark is unknown, whose time is unreadable, or that is
//! not a JSON object is dropped; a tone outside the list is not a reason to drop the line, the row comes back with no colour of its own.
//! The file is cut to its newest `MAX_LINES` (5,000) lines when it is read at startup.

use std::fmt::Write as _;

use serde_json::{Value, json};

use super::types::event::{Mark, Tone, WatchEvent};
use crate::iso;

/// The file name inside the log directory.
pub const FILE_NAME: &str = "watch.jsonl";
/// At most this many events are replayed, taken from the newest end.
pub const RESTORE_LIMIT: usize = 200;
/// Nothing older than this (milliseconds) is replayed.
pub const RESTORE_WITHIN_MS: i64 = 12 * 60 * 60 * 1_000;
/// Past this many lines, the old lines are dropped at startup.
pub const MAX_LINES: usize = 5_000;

/// One event as one line (without the trailing newline, which the caller adds).
pub fn encode(event: &WatchEvent) -> String {
    // The key order is `at`, `mark`, `text`, `tone`, which `serde_json` would sort, so the line is assembled by hand. A tone of None is omitted,
    // as `JSON.stringify` omits an undefined value.
    let quote = |text: &str| json!(text).to_string();
    let mut line = format!(
        "{{\"at\":{},\"mark\":{},\"text\":{}",
        quote(&iso::format(event.at_ms)),
        quote(event.mark.as_str()),
        quote(&event.text)
    );
    if let Some(tone) = event.tone {
        let _ = write!(line, ",\"tone\":{}", quote(tone.as_str()));
    }
    line.push('}');
    line
}

/// One line back into an event. None for a line that cannot be read and for an unknown mark.
pub fn decode(line: &str) -> Option<WatchEvent> {
    let Value::Object(object) = serde_json::from_str::<Value>(line).ok()? else {
        return None;
    };
    let at_ms = iso::parse(object.get("at")?.as_str()?)?;
    let mark = Mark::parse(object.get("mark")?.as_str()?)?;
    let text = object.get("text")?.as_str()?.to_string();
    let tone = object.get("tone").and_then(Value::as_str).and_then(Tone::parse);
    Some(WatchEvent {
        at_ms,
        mark,
        text,
        tone,
    })
}

/// Replay from the whole log (or its tail), oldest first: lines that cannot be read and events older than `within_ms` before `now_ms` are
/// dropped, and the newest `limit` of the rest are kept. Dropping what is too old is the point.
pub fn decode_log(text: &str, now_ms: i64, limit: usize, within_ms: i64) -> Vec<WatchEvent> {
    let mut events: Vec<WatchEvent> = text
        .lines()
        .filter(|line| !line.is_empty())
        .filter_map(decode)
        .filter(|event| now_ms - event.at_ms <= within_ms)
        .collect();
    let excess = events.len().saturating_sub(limit);
    events.drain(..excess);
    events
}

/// The text to rewrite the file with when it has more than `MAX_LINES` non-empty lines: only the newest `MAX_LINES`, each ending with a newline.
/// None when the file is short enough and is left alone.
pub fn trimmed(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    if lines.len() <= MAX_LINES {
        return None;
    }
    let mut kept = lines[lines.len() - MAX_LINES..].join("\n");
    kept.push('\n');
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_760_580_123_456;

    fn event(at_ms: i64, mark: Mark, text: &str, tone: Option<Tone>) -> WatchEvent {
        WatchEvent {
            at_ms,
            mark,
            text: text.to_string(),
            tone,
        }
    }

    #[test]
    fn an_event_round_trips_through_one_line_in_next_watchs_key_order() {
        let with_tone = event(AT, Mark::Task, "x \"quoted\" 日本語\n", Some(Tone::Bad));
        let line = encode(&with_tone);
        assert!(!line.contains('\n') || line.contains("\\n"), "{line}");
        assert!(
            line.starts_with("{\"at\":\"2025-10-16T02:02:03.456Z\",\"mark\":\"task\",\"text\":"),
            "{line}"
        );
        assert!(line.ends_with(",\"tone\":\"bad\"}"), "{line}");
        assert_eq!(decode(&line), Some(with_tone));
        let plain = event(AT, Mark::Info, "x", None);
        assert!(!encode(&plain).contains("tone"));
        assert_eq!(decode(&encode(&plain)), Some(plain));
    }

    #[test]
    fn decode_drops_a_line_it_cannot_read() {
        // Failing examples: each one is dropped. Passing example: a line the watcher itself writes is read.
        for line in [
            "",
            "not json",
            "[1,2]",
            "null",
            r#"{"at":"2026-08-20T01:00:00.000Z","mark":"???","text":"x"}"#,
            r#"{"at":"nope","mark":"task","text":"x"}"#,
            r#"{"mark":"task","text":"x"}"#,
            r#"{"at":"2026-08-20T01:00:00.000Z","mark":"task"}"#,
            r#"{"at":"2026-08-20T01:00:00.000Z","mark":"task","text":3}"#,
            r#"{"at":"2026-08-20T01:00:00.000Z","mark":"task","text":"x""#,
        ] {
            assert_eq!(decode(line), None, "{line:?}");
        }
        assert!(decode(r#"{"at":"2026-08-20T01:00:00.000Z","mark":"task","text":"x","tone":"bad"}"#).is_some());
    }

    #[test]
    fn an_unknown_tone_keeps_the_row_without_a_colour() {
        // An unknown colour is dropped but the row is kept. The mark is the thing that drops a line.
        let line = r#"{"at":"2026-08-20T01:00:00.000Z","mark":"task","text":"x","tone":"rainbow"}"#;
        assert_eq!(decode(line).map(|event| event.tone), Some(None));
    }

    #[test]
    fn decode_log_keeps_the_newest_in_the_window_oldest_first() {
        let now = AT;
        let lines: Vec<String> = [
            (now - RESTORE_WITHIN_MS - 1, "too old"),
            (now - RESTORE_WITHIN_MS, "edge"),
            (now - 2_000, "a"),
            (now - 1_000, "b"),
            (now, "c"),
        ]
        .into_iter()
        .map(|(at, text)| encode(&event(at, Mark::Info, text, None)))
        .collect();
        let text = format!("{}\nbroken line\n\n{}\n", lines[..3].join("\n"), lines[3..].join("\n"));
        let texts = |limit| -> Vec<String> {
            decode_log(&text, now, limit, RESTORE_WITHIN_MS)
                .into_iter()
                .map(|event| event.text)
                .collect()
        };
        assert_eq!(texts(200), ["edge", "a", "b", "c"]);
        assert_eq!(texts(2), ["b", "c"]);
        assert_eq!(texts(0), Vec::<String>::new());
    }

    #[test]
    fn trimmed_cuts_to_the_newest_lines_only_when_over_the_limit() {
        let lines = |count: usize| -> String {
            (0..count).fold(String::new(), |mut text, number| {
                let _ = writeln!(text, "{{\"n\":{number}}}");
                text
            })
        };
        assert_eq!(trimmed(&lines(MAX_LINES)), None);
        assert_eq!(trimmed(""), None);
        let cut = trimmed(&lines(MAX_LINES + 3)).expect("over the limit");
        assert_eq!(cut.lines().count(), MAX_LINES);
        assert!(cut.starts_with("{\"n\":3}\n") && cut.ends_with("{\"n\":5002}\n"));
        // Blank lines do not count and are not kept.
        let blanks = format!("\n\n{}\n\n", lines(MAX_LINES + 1));
        assert_eq!(trimmed(&blanks).expect("over the limit").lines().count(), MAX_LINES);
    }
}
