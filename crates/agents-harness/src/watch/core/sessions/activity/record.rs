//! What a conversation record says: what one line says (`Seen`), and what the lines have said so far (`Tally`), which the ticks are cut from.
//!
//! - Claude: a `user` or `assistant` line is the session doing something at that moment, and a `system` line whose `subtype` is `turn_duration` carries `durationMs`, the length of
//!   the turn that ended at its timestamp. The two are complementary: a turn that runs one long tool writes no line while it waits, and a turn the user interrupted writes no
//!   `turn_duration`. Measured on Claude Code 2.1.283–2.1.301 (2026-10-16, a 10.3 MB record of 57 hours): the turn lengths cover 2.58 hours, and 388 of its 3,556 lines fall outside them.
//! - Codex: a turn is the span from the `task_started` event to the `task_complete` (or `turn_aborted`) event. One that has not ended is still running, and one that a later
//!   `task_started` cut off (the process died) ends at the last line before it.

use super::members::{members, plain_string};
use super::ticks::{MAX_TICKS, Tick, Worked};
use crate::iso;

/// What one line of a transcript says about the session's activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// The session did something at this moment.
    Moment(i64),
    /// The session worked through this whole span.
    Span(i64, i64),
    /// A Codex turn began.
    TurnStart(i64),
    /// A Codex turn ended (completed or aborted).
    TurnEnd(i64),
    /// A line with a time that says nothing about activity.
    Other(i64),
}

/// The fields of a line that matter here, and no others.
#[derive(Default)]
struct Line<'a> {
    kind: Option<&'a str>,
    subtype: Option<&'a str>,
    timestamp: Option<&'a str>,
    duration_ms: Option<f64>,
    /// The `type` of the object in `payload` (Codex). A payload that is not an object, or has no `type`, gives None.
    payload_kind: Option<&'a str>,
}

impl<'a> Line<'a> {
    fn of(text: &'a [u8]) -> Line<'a> {
        let mut line = Line::default();
        for (key, value) in members(text) {
            match key {
                b"type" => line.kind = plain_string(value),
                b"subtype" => line.subtype = plain_string(value),
                b"timestamp" => line.timestamp = plain_string(value),
                b"durationMs" => {
                    line.duration_ms = std::str::from_utf8(value).ok().and_then(|number| number.parse().ok());
                }
                b"payload" => {
                    line.payload_kind = members(value)
                        .into_iter()
                        .find(|(key, _)| *key == b"type")
                        .and_then(|(_, value)| plain_string(value));
                }
                _ => {}
            }
        }
        line
    }
}

/// What one line of a Claude record says. None for a line with no readable time (the bookkeeping lines `mode`, `custom-title` and the like carry none) or one that is not JSON.
pub fn read_claude_line(line: &[u8]) -> Option<Seen> {
    let parsed = Line::of(line);
    let at = iso::parse(parsed.timestamp?)?;
    Some(match (parsed.kind, parsed.subtype) {
        (Some("user" | "assistant"), _) => Seen::Moment(at),
        (Some("system"), Some("turn_duration")) => match parsed.duration_ms {
            Some(length) if length.is_finite() && length > 0.0 => Seen::Span(at - length as i64, at),
            _ => Seen::Moment(at),
        },
        _ => Seen::Other(at),
    })
}

/// What one line of a Codex rollout says. None for a line with no readable time or one that is not JSON.
pub fn read_codex_line(line: &[u8]) -> Option<Seen> {
    let parsed = Line::of(line);
    let at = iso::parse(parsed.timestamp?)?;
    Some(match (parsed.kind, parsed.payload_kind) {
        (Some("event_msg"), Some("task_started")) => Seen::TurnStart(at),
        (Some("event_msg"), Some("task_complete" | "turn_aborted")) => Seen::TurnEnd(at),
        _ => Seen::Other(at),
    })
}

/// Which CLI's lines are being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cli {
    Claude,
    Codex,
}

/// Everything a record has said so far, built line by line. It is the state that survives between two looks, so the next look reads only what was appended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    worked: Worked,
    /// A Codex turn that has begun and not ended.
    open_since: Option<i64>,
    /// The time of the latest line, so a turn that a later one cut off ends where it last showed life.
    last_ms: Option<i64>,
}

impl Tally {
    /// Takes in one line.
    pub fn take(&mut self, seen: Seen) {
        match seen {
            Seen::Moment(at) => self.worked.add_moment(at),
            Seen::Span(start, end) => {
                self.worked.add_span(start, end);
                self.worked.add_moment(end);
            }
            Seen::TurnStart(at) => {
                if let (Some(open), Some(last)) = (self.open_since, self.last_ms) {
                    self.worked.add_span(open, last.max(open));
                }
                self.open_since = Some(at);
                // The record begins at the start of a turn as well as at a line.
                self.worked.add_moment(at);
            }
            Seen::TurnEnd(at) => {
                if let Some(open) = self.open_since.take() {
                    self.worked.add_span(open, at);
                }
                self.worked.add_moment(at);
            }
            Seen::Other(at) => {
                // The first line of a record fixes where it begins even when it says nothing about activity.
                self.worked.note(at);
            }
        }
        let at = match seen {
            Seen::Moment(at) | Seen::Other(at) | Seen::TurnStart(at) | Seen::TurnEnd(at) | Seen::Span(_, at) => at,
        };
        self.last_ms = Some(self.last_ms.map_or(at, |last| last.max(at)));
    }

    /// The ticks at `now_ms`, and the old spans dropped.
    pub fn ticks(&mut self, now_ms: i64, tick_ms: i64) -> Vec<Tick> {
        self.worked.forget_before(now_ms - tick_ms * (MAX_TICKS as i64 + 1));
        self.worked.ticks(now_ms, tick_ms, self.open_since)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    /// 2026-10-16T09:00:00Z.
    const T0: i64 = 1_792_141_200_000;

    #[test]
    fn a_claude_line_is_a_moment_a_turn_length_or_nothing() {
        let user = br#"{"type":"user","timestamp":"2026-10-16T09:00:00.000Z","message":{"content":"x"}}"#;
        assert_eq!(read_claude_line(user), Some(Seen::Moment(T0)));
        let assistant = br#"{"type":"assistant","timestamp":"2026-10-16T09:00:00.000Z","message":{}}"#;
        assert_eq!(read_claude_line(assistant), Some(Seen::Moment(T0)));
        let turn = br#"{"type":"system","subtype":"turn_duration","durationMs":120000,"timestamp":"2026-10-16T09:00:00.000Z"}"#;
        assert_eq!(read_claude_line(turn), Some(Seen::Span(T0 - 2 * MIN, T0)));
        // Failing examples: the same `system` line of another subtype, a bookkeeping line with no time, a line that is not JSON, and a zero length.
        let other = br#"{"type":"system","subtype":"informational","timestamp":"2026-10-16T09:00:00.000Z"}"#;
        assert_eq!(read_claude_line(other), Some(Seen::Other(T0)));
        assert_eq!(read_claude_line(br#"{"type":"mode","mode":"normal"}"#), None);
        assert_eq!(read_claude_line(b"not json"), None);
        let zero =
            br#"{"type":"system","subtype":"turn_duration","durationMs":0,"timestamp":"2026-10-16T09:00:00.000Z"}"#;
        assert_eq!(read_claude_line(zero), Some(Seen::Moment(T0)));
    }

    #[test]
    fn a_nested_timestamp_does_not_stand_for_the_lines() {
        // The attachment of a tool's result can carry a `timestamp` key of its own; only the line's own counts.
        let line = br#"{"type":"attachment","attachment":{"timestamp":"2020-01-01T00:00:00Z"},"timestamp":"2026-10-16T09:00:00.000Z"}"#;
        assert_eq!(read_claude_line(line), Some(Seen::Other(T0)));
    }

    #[test]
    fn a_codex_line_starts_or_ends_a_turn() {
        let start = br#"{"timestamp":"2026-10-16T09:00:00.000Z","type":"event_msg","payload":{"type":"task_started"}}"#;
        let done = br#"{"timestamp":"2026-10-16T09:00:00.000Z","type":"event_msg","payload":{"type":"task_complete"}}"#;
        let abort = br#"{"timestamp":"2026-10-16T09:00:00.000Z","type":"event_msg","payload":{"type":"turn_aborted"}}"#;
        assert_eq!(read_codex_line(start), Some(Seen::TurnStart(T0)));
        assert_eq!(read_codex_line(done), Some(Seen::TurnEnd(T0)));
        assert_eq!(read_codex_line(abort), Some(Seen::TurnEnd(T0)));
        // Failing examples: the same payload type under a `response_item` is not an event, and another event does not start a turn.
        let item =
            br#"{"timestamp":"2026-10-16T09:00:00.000Z","type":"response_item","payload":{"type":"task_started"}}"#;
        let count = br#"{"timestamp":"2026-10-16T09:00:00.000Z","type":"event_msg","payload":{"type":"token_count"}}"#;
        assert_eq!(read_codex_line(item), Some(Seen::Other(T0)));
        assert_eq!(read_codex_line(count), Some(Seen::Other(T0)));
    }

    fn at(minutes: i64) -> i64 {
        T0 + minutes * MIN
    }

    #[test]
    fn a_tick_with_a_line_in_it_is_busy_and_one_the_record_covers_with_none_is_idle() {
        // Ticks of 20 minutes, cut on multiples of 20 minutes: T0 is a multiple, so the last tick is 09:40–10:00 and now is 09:50.
        let mut tally = Tally::default();
        tally.take(Seen::Moment(at(-70)));
        tally.take(Seen::Moment(at(30)));
        let ticks = tally.ticks(at(50), 20 * MIN);
        assert_eq!(ticks.len(), MAX_TICKS);
        // The tick of 09:20–09:40 holds the line of 09:30; 09:00–09:20 holds none; the line at -70 minutes is in the tick of 07:40–08:00.
        let n = MAX_TICKS;
        assert_eq!(ticks[n - 1], Tick::Idle, "09:40–10:00 holds no line");
        assert_eq!(ticks[n - 2], Tick::Busy, "09:20–09:40");
        assert_eq!(ticks[n - 3], Tick::Idle, "09:00–09:20");
        assert_eq!(ticks[n - 4], Tick::Idle, "08:40–09:00");
        assert_eq!(ticks[n - 5], Tick::Idle, "08:20–08:40");
        assert_eq!(ticks[n - 6], Tick::Idle, "08:00–08:20");
        assert_eq!(ticks[n - 7], Tick::Busy, "07:40–08:00 holds the first line");
        // Failing example: before the first line the record says nothing, which is not the same as idle.
        assert_eq!(ticks[n - 8], Tick::NoRecord);
        assert_eq!(ticks[0], Tick::NoRecord);
    }

    #[test]
    fn a_turn_longer_than_its_ticks_fills_the_ticks_in_the_middle() {
        // One tool ran for 70 minutes and wrote no line while it did: the ticks in between are busy because a turn covers them.
        let mut tally = Tally::default();
        tally.take(Seen::Span(at(-70), at(0)));
        let ticks = tally.ticks(at(30), 20 * MIN);
        let n = MAX_TICKS;
        // 07:50–09:00 touches the ticks 07:40–08:00 through 08:40–09:00; 09:00–09:20 is after it, except for the moment of its end, which is widened to 09:00–09:01.
        assert!(ticks[n - 6..=n - 2].iter().all(|tick| *tick == Tick::Busy), "{ticks:?}");
        assert_eq!(ticks[n - 1], Tick::Idle, "09:20–09:40");
    }

    #[test]
    fn a_codex_turn_runs_from_its_start_to_its_end_and_an_open_one_runs_until_now() {
        let mut tally = Tally::default();
        tally.take(Seen::TurnStart(at(-100)));
        tally.take(Seen::Other(at(-90)));
        tally.take(Seen::TurnEnd(at(-50)));
        tally.take(Seen::TurnStart(at(10)));
        let ticks = tally.ticks(at(50), 20 * MIN);
        let n = MAX_TICKS;
        // 07:20–08:10 is busy; 08:10–09:10 is idle apart from the minute that holds the start at 09:10; the open turn then reaches now at 09:50.
        assert_eq!(ticks[n - 1], Tick::Busy, "the turn that has not ended");
        assert_eq!(
            ticks[n - 2],
            Tick::Busy,
            "09:20–09:40 is inside the open turn that began at 09:10"
        );
        assert_eq!(ticks[n - 3], Tick::Busy, "09:00–09:20 holds the start of it");
        assert_eq!(
            ticks[n - 4],
            Tick::Idle,
            "08:40–09:00 is after the turn that ended at 08:10"
        );
        assert_eq!(ticks[n - 6], Tick::Busy, "08:00–08:20 holds the end of the first turn");
        assert_eq!(ticks[n - 8], Tick::Busy, "07:20–07:40 is inside the first turn");
    }
}
