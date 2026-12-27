use super::*;
use crate::events::core::timeline::Lifetime;
use std::collections::BTreeMap;

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
/// A time that is a whole number of hours, so that the columns of a 5-hour span (25 minutes each) and of a day (2 hours) fall on round times.
const NOW: i64 = 1_800_000_000_000 / HOUR * HOUR;

fn window(name: &str, used: f64) -> QuotaWindowView {
    QuotaWindowView {
        name: name.to_string(),
        used_percent: used,
        resets_at_ms: None,
    }
}

fn mark(at_ms: i64, used: f64, resets_at_ms: Option<i64>) -> Mark {
    Mark {
        at_ms,
        used_percent: used,
        resets_at_ms,
    }
}

fn snapshot(lives: &[(i64, i64)], marks: &[Mark]) -> TrendSnapshot {
    TrendSnapshot {
        lifetimes: lives
            .iter()
            .map(|(start_ms, end_ms)| Lifetime {
                start_ms: *start_ms,
                end_ms: *end_ms,
            })
            .collect(),
        marks: BTreeMap::from([(("claude".to_string(), "5h".to_string()), marks.to_vec())]),
        waits: Vec::new(),
    }
}

#[test]
fn a_reading_is_carried_forward_while_a_writer_was_there_and_the_window_had_not_reset() {
    // One writer for the whole 5 hours. The usage was 10 % at 4h30m before now and 40 % at 2h; both readings say the window resets at 1h20m before now, and a new reading of 5 % came at 50 minutes before.
    let reset = Some(NOW - 80 * MIN);
    let log = snapshot(
        &[(NOW - 6 * HOUR, NOW)],
        &[
            mark(NOW - 270 * MIN, 10.0, reset),
            mark(NOW - 120 * MIN, 40.0, reset),
            mark(NOW - 50 * MIN, 5.0, Some(NOW + 4 * HOUR)),
        ],
    );
    let trend = log.quota_trend("claude", &window("5h", 6.0), NOW);
    assert_eq!(trend.hours, 5);
    // The columns end at 4h35m, 4h10m, ... 25m, 0 before now.
    assert_eq!(
        trend.values,
        [
            // Before the first reading: no value.
            None,
            Some(10.0),
            Some(10.0),
            Some(10.0),
            Some(10.0),
            Some(10.0),
            Some(10.0),
            Some(40.0),
            // Failing example: past the reset (1h20m before now) and before the next reading (50 minutes before), nothing is carried.
            None,
            Some(5.0),
            Some(5.0),
            // The last column is the value the screen has now.
            Some(6.0),
        ]
    );
}

#[test]
fn nothing_is_carried_across_the_time_no_writer_was_there_and_nothing_before_the_log_begins() {
    // A writer from 6h to 3h30m before now, none until 1h10m before, and one again after. The reading of 20 % at 4h before now does not reach the columns that end while nobody was there.
    let log = snapshot(
        &[(NOW - 6 * HOUR, NOW - 210 * MIN), (NOW - 70 * MIN, NOW)],
        &[
            mark(NOW - 4 * HOUR, 20.0, Some(NOW + HOUR)),
            mark(NOW - 70 * MIN, 30.0, Some(NOW + HOUR)),
        ],
    );
    let trend = log.quota_trend("claude", &window("5h", 30.0), NOW);
    assert_eq!(
        trend.values,
        [
            // 4h35m, 4h10m before now: the first writer, with the reading at 4h not yet made at 4h35m.
            None,
            None,
            // 3h45m before now: the reading holds.
            Some(20.0),
            // From 3h20m to 1h30m before now, the writer's span has ended: no value.
            None,
            None,
            None,
            None,
            None,
            None,
            // 1h05m and 40m before now: the second writer, whose first reading was at 1h10m.
            Some(30.0),
            Some(30.0),
            Some(30.0),
        ]
    );
}

#[test]
fn a_window_with_no_reading_in_the_log_has_a_value_only_in_the_last_column() {
    let none = snapshot(&[], &[]);
    let trend = none.quota_trend("claude", &window("5h", 12.0), NOW);
    let mut want = vec![None; COLUMNS - 1];
    want.push(Some(12.0));
    assert_eq!(trend.values, want);
    // Another backend's or another window's readings are not this window's.
    let log = snapshot(&[(NOW - 6 * HOUR, NOW)], &[mark(NOW - HOUR, 50.0, Some(NOW + HOUR))]);
    assert_eq!(
        log.quota_trend("codex", &window("5h", 0.0), NOW).values[COLUMNS - 2],
        None
    );
    assert_eq!(
        log.quota_trend("claude", &window("7d", 0.0), NOW).values[COLUMNS - 2],
        None
    );
    assert_eq!(
        log.quota_trend("claude", &window("5h", 0.0), NOW).values[COLUMNS - 2],
        Some(50.0)
    );
}

#[test]
fn the_span_follows_the_name_of_the_window_and_a_reading_without_a_reset_time_is_carried_until_the_writer_goes() {
    let marks = BTreeMap::from([(
        ("claude".to_string(), "7d".to_string()),
        vec![mark(NOW - 100 * HOUR, 30.0, None)],
    )]);
    let log = TrendSnapshot {
        lifetimes: vec![Lifetime {
            start_ms: NOW - 200 * HOUR,
            end_ms: NOW,
        }],
        marks,
        waits: Vec::new(),
    };
    let trend = log.quota_trend("claude", &window("7d", 31.0), NOW);
    assert_eq!(trend.hours, 168);
    // 14 hours a column: the columns that end after the reading (100 hours before now) have it, those before it do not.
    let have: Vec<bool> = trend.values.iter().map(Option::is_some).collect();
    assert_eq!(
        have,
        [
            false, false, false, false, true, true, true, true, true, true, true, true
        ]
    );
    assert_eq!(log.quota_trend("claude", &window("Fable", 0.0), NOW).hours, 24);
}

#[test]
fn the_glyphs_have_eight_heights_and_a_dot_for_no_value() {
    // (usage, glyph): the height changes at each eighth.
    let rows = [
        (0.0, '▁'),
        (12.4, '▁'),
        (12.5, '▂'),
        (37.5, '▄'),
        (87.5, '█'),
        (99.0, '█'),
        (100.0, '█'),
        (140.0, '█'),
    ];
    for (percent, glyph) in rows {
        let trend = QuotaTrend {
            hours: 5,
            values: vec![Some(percent)],
        };
        assert_eq!(trend.glyphs(), glyph.to_string(), "{percent}");
    }
    // Failing example: no value is not drawn as the lowest height.
    let gap = QuotaTrend {
        hours: 5,
        values: vec![None, Some(0.0)],
    };
    assert_eq!(gap.glyphs(), "·▁");
    assert_eq!(gap.to_json()["values"], serde_json::json!([null, 0.0]));
}
