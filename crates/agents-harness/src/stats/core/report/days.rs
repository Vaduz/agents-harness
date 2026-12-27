//! The session days and the waits: how long each session was in each state on each local day, and the longest waits. Pure.

use std::collections::BTreeMap;

use super::{DayNote, DayRow, Input, WAIT_LIST, Wait, day_label, overlap, state_index};
use crate::events::core::record::State;
use crate::events::core::timeline::{Lifetime, Segment};
use crate::iso::{DAY_MS, day_start};
use crate::period::Span;

/// The local days the span touches, as (start, end) clipped to the span.
fn days_of(span: Span, offset_minutes: i32) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut start = day_start(span.from_ms, offset_minutes);
    while start < span.to_ms {
        let end = start + DAY_MS;
        let (from, to) = (start.max(span.from_ms), end.min(span.to_ms));
        if to > from {
            out.push((from, to));
        }
        start = end;
    }
    out
}

pub(super) fn session_days(input: &Input, scoped: &[Segment], lives: &[Lifetime]) -> (Vec<DayRow>, Vec<DayNote>) {
    let days = days_of(input.span, input.offset_minutes);
    let mut rows: BTreeMap<(String, String), DayRow> = BTreeMap::new();
    for segment in scoped {
        for (from, to) in &days {
            let ms = overlap(segment.start_ms, segment.end_ms, *from, *to);
            if ms == 0 {
                continue;
            }
            let day = day_label(*from, input.offset_minutes);
            let row = rows.entry((day.clone(), segment.label())).or_insert_with(|| DayRow {
                day,
                session: segment.label(),
                agent: segment.agent.clone(),
                clone: segment.clone.clone(),
                ms: [0; 5],
            });
            row.ms[state_index(segment.state)] += ms;
        }
    }
    let notes = days
        .iter()
        .map(|(from, to)| {
            let observed: i64 = lives
                .iter()
                .map(|life| overlap(life.start_ms, life.end_ms, *from, *to))
                .sum();
            let no_record = input
                .begins_ms
                .map_or(*to - *from, |begins| overlap(*from, *to, i64::MIN, begins));
            DayNote {
                day: day_label(*from, input.offset_minutes),
                no_record_ms: no_record,
                unobserved_ms: (*to - *from - observed - no_record).max(0),
            }
        })
        .collect();
    (rows.into_values().collect(), notes)
}

pub(super) fn waits(input: &Input, scoped: &[Segment]) -> (Vec<Wait>, i64, usize) {
    let mut found: Vec<Wait> = scoped
        .iter()
        .filter(|segment| segment.state == State::Waiting)
        .filter_map(|segment| {
            let from = segment.start_ms.max(input.span.from_ms);
            let to = segment.end_ms.min(input.span.to_ms);
            (to > from).then(|| Wait {
                session: segment.label(),
                agent: segment.agent.clone(),
                clone: segment.clone.clone(),
                start_ms: from,
                ms: to - from,
            })
        })
        .collect();
    let total = found.iter().map(|wait| wait.ms).sum();
    let count = found.len();
    found.sort_by(|a, b| b.ms.cmp(&a.ms).then(a.start_ms.cmp(&b.start_ms)));
    found.truncate(WAIT_LIST);
    (found, total, count)
}
