//! The ticks of the bar: the time a record shows the session worked, and the value of each tick cut from it.
//!
//! Neither CLI's record says that the session was waiting for an approval: in Claude's, the gap from a `tool_use` line to its `tool_result` line looks the same for a person who has
//! not answered yet and for a command that is still running. So the record gives a tick no waiting value. Waiting comes from two other places: the watch's own events log, which saw the
//! session's state at every sample and so can say that it waited in a tick (`SessionActivity::with_waits`; only for the time a watch was writing it), and the row's status, which the bar's
//! last tick takes (`finish_ticks`).

use crate::session_status::Status;
/// How many ticks are kept per session: the most `layout.bar` ever asks for.
pub const MAX_TICKS: usize = 24;

/// The default length of one tick, in minutes: the value of `[watch] session_tick_minutes` in the table of defaults, which is the only place that writes it. At least 1, so that a bar always has ticks.
pub fn default_tick_minutes() -> u64 {
    let table = crate::config::defaults::defaults("watch");
    match crate::config::defaults::find(&table, "SESSION_TICK_MINUTES") {
        Some(crate::config::value::Value::Int(minutes)) => u64::try_from(*minutes).unwrap_or(0).max(1),
        _ => 1,
    }
}

/// The longest tick the setting may ask for (a day).
const MAX_TICK_MINUTES: u64 = 24 * 60;

/// A line is one moment, but a bar of minutes cannot show a second: a moment is widened to its minute, which also keeps the spans few.
const MINUTE_MS: i64 = 60_000;

/// The length of a tick in milliseconds, from the setting in minutes. Nothing (0) or more than a day gives the default: a bar has to have ticks, and what the setting meant cannot be told.
pub fn tick_ms_of(minutes: u64) -> i64 {
    let minutes = if (1..=MAX_TICK_MINUTES).contains(&minutes) {
        minutes
    } else {
        default_tick_minutes()
    };
    i64::try_from(minutes * MINUTE_MS as u64).unwrap_or(i64::MAX)
}

/// What one tick says about the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// The session worked at some point in the tick.
    Busy,
    /// The record covers the tick and shows no work in it.
    Idle,
    /// The record does not reach back this far, or there is no record.
    NoRecord,
    /// The session waited at some point in the tick: the events log says so for a past tick, and the row's status for the last one.
    Waiting,
}

impl Tick {
    /// The word `--json` prints.
    pub fn as_str(self) -> &'static str {
        match self {
            Tick::Busy => "busy",
            Tick::Idle => "idle",
            Tick::NoRecord => "none",
            Tick::Waiting => "waiting",
        }
    }
}

/// The ticks of one session: `tick_seconds` long each, oldest first, the last one holding now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionActivity {
    pub tick_seconds: u64,
    pub ticks: Vec<Tick>,
    /// The time the ticks were cut at (the last tick holds it), or None when there is no record and so no cut.
    pub cut_ms: Option<i64>,
}

impl SessionActivity {
    /// A session with no record: every tick says so.
    pub fn none(tick_seconds: u64) -> SessionActivity {
        SessionActivity {
            tick_seconds,
            ticks: vec![Tick::NoRecord; MAX_TICKS],
            cut_ms: None,
        }
    }

    /// The same ticks, with `Waiting` in every tick that a stretch of waiting (`(start, end)` in epoch milliseconds) overlaps, even for an instant. Ticks are put where `Worked::ticks` put them, ending at the cut.
    /// With no cut (no record) nothing is changed.
    pub fn with_waits(&self, waits: &[(i64, i64)]) -> SessionActivity {
        let mut out = self.clone();
        let (Some(cut_ms), true) = (self.cut_ms, self.tick_seconds > 0) else {
            return out;
        };
        let tick_ms = i64::try_from(self.tick_seconds)
            .unwrap_or(i64::MAX)
            .saturating_mul(1000);
        let current = cut_ms.div_euclid(tick_ms);
        let count = out.ticks.len() as i64;
        for (back, tick) in out.ticks.iter_mut().enumerate() {
            let index = current - (count - 1 - back as i64);
            let (from, to) = (
                index.saturating_mul(tick_ms),
                index.saturating_add(1).saturating_mul(tick_ms),
            );
            if waits.iter().any(|(start, end)| *start < to && *end > from) {
                *tick = Tick::Waiting;
            }
        }
        out
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "tickSeconds": self.tick_seconds,
            "ticks": self.ticks.iter().map(|tick| tick.as_str()).collect::<Vec<_>>(),
        })
    }
}

/// The time a record shows the session worked, as spans of epoch milliseconds that never touch or overlap, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Worked {
    spans: Vec<(i64, i64)>,
    /// The earliest timestamp seen. Ticks before it say `NoRecord`, not `Idle`: nothing is known about them.
    first_ms: Option<i64>,
}

impl Worked {
    /// Adds the span `[start, end]`, joining it to the ones it touches.
    pub fn add_span(&mut self, start: i64, end: i64) {
        let (start, end) = (start.min(end), start.max(end));
        self.first_ms = Some(self.first_ms.map_or(start, |first| first.min(start)));
        // A record is appended in time order, so the span almost always belongs at the end.
        let at = self.spans.partition_point(|span| span.1 < start);
        let joined = self.spans[at..].iter().take_while(|span| span.0 <= end).count();
        if joined == 0 {
            self.spans.insert(at, (start, end));
            return;
        }
        let merged = (start.min(self.spans[at].0), end.max(self.spans[at + joined - 1].1));
        self.spans.splice(at..at + joined, [merged]);
    }

    /// Adds one moment, widened to the minute it falls in.
    pub fn add_moment(&mut self, at_ms: i64) {
        let start = at_ms.div_euclid(MINUTE_MS) * MINUTE_MS;
        self.add_span(start, start + MINUTE_MS);
    }

    /// Notes that the record reaches back to `at_ms`, with no work in it.
    pub fn note(&mut self, at_ms: i64) {
        self.first_ms = Some(self.first_ms.map_or(at_ms, |first| first.min(at_ms)));
    }

    /// Forgets what ended before `before_ms`: the bar never looks back that far again, and a watcher runs for days.
    pub fn forget_before(&mut self, before_ms: i64) {
        self.spans.retain(|span| span.1 > before_ms);
    }

    /// The ticks ending at `now_ms`: [`MAX_TICKS`] of them, `tick_ms` long each, cut on multiples of `tick_ms` so a tick keeps its place as time passes (the last one is the part
    /// of the current tick that has gone by). `open_since` is when a span that has not ended began (a Codex turn still running), counted as lasting until now.
    pub fn ticks(&self, now_ms: i64, tick_ms: i64, open_since: Option<i64>) -> Vec<Tick> {
        let current = now_ms.div_euclid(tick_ms);
        let first_tick = self.first_ms.map(|first| first.div_euclid(tick_ms));
        (0..MAX_TICKS as i64)
            .map(|back| {
                let index = current - (MAX_TICKS as i64 - 1 - back);
                let (from, to) = (index * tick_ms, (index + 1) * tick_ms);
                let busy = self.spans.iter().any(|span| span.0 < to && span.1 > from)
                    || open_since.is_some_and(|since| since < to && now_ms >= from);
                match first_tick {
                    None => Tick::NoRecord,
                    Some(_) if busy => Tick::Busy,
                    Some(first) if index >= first => Tick::Idle,
                    Some(_) => Tick::NoRecord,
                }
            })
            .collect()
    }
}

/// Lets the row's status have the last tick: a waiting session is waiting now, whatever its record shows. Any other status leaves the record's value, so a record is never
/// overruled into busy or idle (`busy` with no line yet in this tick is the long tool the record cannot show).
pub fn finish_ticks(ticks: &mut [Tick], status: &Status) {
    if *status == Status::Waiting
        && let Some(last) = ticks.last_mut()
    {
        *last = Tick::Waiting;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: i64 = 1_200_000;
    const CUT: i64 = 100 * TICK + 300_000;

    fn bar(ticks: Vec<Tick>, cut_ms: Option<i64>) -> SessionActivity {
        SessionActivity {
            tick_seconds: 1200,
            ticks,
            cut_ms,
        }
    }

    fn shape(activity: &SessionActivity) -> String {
        activity
            .ticks
            .iter()
            .map(|tick| match tick {
                Tick::Busy => 'B',
                Tick::Idle => 'i',
                Tick::NoRecord => '.',
                Tick::Waiting => 'W',
            })
            .collect()
    }

    #[test]
    fn a_stretch_of_waiting_marks_every_tick_it_touches_even_for_an_instant() {
        // 24 ticks; the last holds the cut (tick 100), the first is tick 77. Busy, idle and no-record ticks are all marked.
        let mut ticks = vec![Tick::NoRecord; 4];
        ticks.extend([Tick::Idle; 18]);
        ticks.extend([Tick::Busy, Tick::Idle]);
        let base = bar(ticks, Some(CUT));
        assert_eq!(shape(&base), "....iiiiiiiiiiiiiiiiiiBi");
        // One second inside tick 99 (a busy one), and from 5 s inside tick 96 to 1 s inside tick 98.
        let marked = base.with_waits(&[
            (99 * TICK + 1_000, 99 * TICK + 2_000),
            (96 * TICK + 5_000, 98 * TICK + 1_000),
        ]);
        assert_eq!(shape(&marked), "....iiiiiiiiiiiiiiiWWWWi");
        // The last tick, which holds the cut.
        assert_eq!(
            shape(&base.with_waits(&[(100 * TICK + 10_000, 100 * TICK + 20_000)])),
            "....iiiiiiiiiiiiiiiiiiBW"
        );
        // Failing example: a stretch that ends where a tick begins, or begins where one ends, does not touch it.
        assert_eq!(
            shape(&base.with_waits(&[(98 * TICK, 100 * TICK)])),
            "....iiiiiiiiiiiiiiiiiWWi"
        );
    }

    #[test]
    fn with_no_cut_or_no_tick_length_nothing_is_marked_and_no_stretch_marks_nothing() {
        let base = bar(vec![Tick::Idle; 24], None);
        assert_eq!(base.with_waits(&[(0, i64::MAX)]), base);
        let zero = SessionActivity {
            tick_seconds: 0,
            ticks: vec![Tick::Idle; 24],
            cut_ms: Some(CUT),
        };
        assert_eq!(zero.with_waits(&[(0, i64::MAX)]), zero);
        let idle = bar(vec![Tick::Idle; 24], Some(CUT));
        assert_eq!(idle.with_waits(&[]), idle);
        // Failing example: a stretch that is all before the first tick (tick 77) marks none.
        assert_eq!(idle.with_waits(&[(10 * TICK, 77 * TICK)]), idle);
    }
}
