//! The quota windows: a series of readings, cut into cycles by the reset time, with the tokens used meanwhile. Pure.

use std::collections::BTreeMap;

use super::issues::tokens_of;
use super::{Input, QuotaCycle, QuotaSeries, overlap};
use crate::events::core::record::Body;
use crate::events::core::timeline::{Lifetime, Segment};
use crate::events::core::track::same_reset;
use crate::stats::core::tokens::Counted;

/// A reading of a quota window: the time, the percentage, and the reset time.
type Reading = (i64, f64, Option<i64>);

pub(super) fn quota(input: &Input, scoped: &[Segment], lives: &[Lifetime]) -> Vec<QuotaSeries> {
    let mut by_window: BTreeMap<(String, String), Vec<Reading>> = BTreeMap::new();
    for record in input.records {
        if let Body::Quota(point) = &record.body {
            by_window
                .entry((point.backend.clone(), point.window.clone()))
                .or_default()
                .push((record.at_ms, point.used_percent, point.resets_at_ms));
        }
    }
    by_window
        .into_iter()
        .filter_map(|((backend, window), points)| {
            let inside: Vec<_> = points
                .iter()
                .filter(|(at, _, _)| *at >= input.span.from_ms && *at < input.span.to_ms)
                .cloned()
                .collect();
            if inside.is_empty() {
                return None;
            }
            // A cycle is a run of readings that share a reset time.
            let mut cycles: Vec<QuotaCycle> = Vec::new();
            let mut previous: Option<Option<i64>> = None;
            for (at, percent, resets) in &inside {
                // The same cycle while the reset time moves only by the drift a backend's arithmetic makes (`same_reset`); the window having reset moves it by hours.
                let continues = previous.is_some_and(|before| same_reset(before, *resets));
                previous = Some(*resets);
                if !continues {
                    cycles.push(QuotaCycle {
                        resets_ms: *resets,
                        start_ms: *at,
                        end_ms: *at,
                        first_percent: *percent,
                        last_percent: *percent,
                        max_percent: *percent,
                        tokens: Counted::Unreadable,
                    });
                    continue;
                }
                if let Some(cycle) = cycles.last_mut() {
                    cycle.end_ms = *at;
                    cycle.last_percent = *percent;
                    cycle.max_percent = cycle.max_percent.max(*percent);
                }
            }
            for cycle in &mut cycles {
                let end = cycle
                    .resets_ms
                    .map_or(cycle.end_ms, |resets| resets.min(input.now_ms))
                    .max(cycle.end_ms);
                let found: Vec<&Segment> = scoped
                    .iter()
                    .filter(|segment| segment.agent == backend)
                    .filter(|segment| overlap(segment.start_ms, segment.end_ms, cycle.start_ms, end) > 0)
                    .collect();
                cycle.tokens = tokens_of(input, &found, cycle.start_ms, end, lives);
            }
            Some(QuotaSeries {
                backend,
                window,
                points: inside.iter().map(|(at, percent, _)| (*at, *percent)).collect(),
                cycles,
            })
        })
        .collect()
}
