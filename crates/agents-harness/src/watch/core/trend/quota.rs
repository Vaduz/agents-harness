//! The course of one quota window over the last span of its own length, in a few columns. Pure.
//!
//! Each column is the end of an equal part of the span, and its value is the usage in force at that moment: the last reading of the window at or before it, carried forward while it still holds. It holds until the window resets
//! (`resets_at` of that reading), and only inside the span of one writer (the log says what changed, so a writer that was there and saw nothing change is the only thing that says the value stayed). Past a reset with no new
//! reading, or while no writer was there, or before the log reaches back, there is no value. The last column is the value the screen has now.

use super::window::window_hours;
use super::{Mark, TrendSnapshot};
use crate::watch::core::types::quota::QuotaWindowView;

/// How many columns a trend has.
pub const COLUMNS: usize = 12;

const HOUR_MS: i64 = 3_600_000;

/// The trend of one window: the span it shows in hours, and the value at the end of each of its columns, oldest first (`None`: no value).
#[derive(Clone, Debug, PartialEq)]
pub struct QuotaTrend {
    pub hours: u64,
    pub values: Vec<Option<f64>>,
}

impl QuotaTrend {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "hours": self.hours, "values": self.values })
    }

    /// The columns as text: eight heights for 0 to 100 %, and `·` where there is no value (as the activity bar says there is no record).
    pub fn glyphs(&self) -> String {
        self.values
            .iter()
            .map(|value| match value {
                None => '·',
                Some(percent) => HEIGHTS[((percent.clamp(0.0, 100.0) / 12.5) as usize).min(7)],
            })
            .collect()
    }
}

const HEIGHTS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

impl TrendSnapshot {
    /// The usage of `backend`'s window in force at `at_ms`, from the readings, or None.
    fn value_at(&self, marks: &[Mark], at_ms: i64) -> Option<f64> {
        let mark = marks[..marks.partition_point(|mark| mark.at_ms <= at_ms)].last()?;
        if mark.resets_at_ms.is_some_and(|resets| at_ms >= resets) {
            return None;
        }
        let life = self
            .lifetimes
            .iter()
            .find(|life| life.start_ms <= mark.at_ms && mark.at_ms <= life.end_ms)?;
        (at_ms < life.end_ms).then_some(mark.used_percent)
    }

    /// The trend of `window` of `backend` (lower case) at `now_ms`, over the span its name gives.
    pub fn quota_trend(&self, backend: &str, window: &QuotaWindowView, now_ms: i64) -> QuotaTrend {
        let hours = window_hours(&window.name);
        let span = hours as i64 * HOUR_MS;
        let none: &[Mark] = &[];
        let marks = self
            .marks
            .get(&(backend.to_string(), window.name.clone()))
            .map_or(none, Vec::as_slice);
        let mut values: Vec<Option<f64>> = (0..COLUMNS as i64)
            .map(|column| {
                let end = now_ms - span + span * (column + 1) / COLUMNS as i64;
                self.value_at(marks, end)
            })
            .collect();
        values[COLUMNS - 1] = Some(window.used_percent);
        QuotaTrend { hours, values }
    }
}

#[cfg(test)]
mod tests;
