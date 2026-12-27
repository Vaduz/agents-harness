//! How the numbers of a report are written, the same in the table and the page. Pure.

use super::tokens::{Counted, Usage};
use crate::msg;

/// A length of time: `2h05m`, `45m`, `30s`, `1d03h`. The same in every language.
pub fn duration(ms: i64) -> String {
    let seconds = ms.max(0) / 1000;
    let (days, hours, minutes) = (seconds / 86_400, seconds % 86_400 / 3_600, seconds % 3_600 / 60);
    if days > 0 {
        format!("{days}d{hours:02}h")
    } else if hours > 0 {
        format!("{hours}h{minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
    }
}

/// A count of tokens: `950`, `12.3k`, `4.5M`.
pub fn tokens(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

/// `UTC+09:00`.
pub fn offset(offset_minutes: i32) -> String {
    let sign = if offset_minutes < 0 { '-' } else { '+' };
    let minutes = offset_minutes.abs();
    format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// What a figure that may not be known says when it is not.
pub fn unknown_word<T>(counted: &Counted<T>) -> Option<String> {
    match counted {
        Counted::Known(_) => None,
        Counted::NoRecord => Some(msg!("stats.no_record", "記録が無い")),
        Counted::Unreadable => Some(msg!("stats.unreadable", "読めない")),
    }
}

/// The four columns of tokens for a table: the figures, or the word in the first column.
pub fn usage_columns(counted: &Counted<Usage>) -> [String; 4] {
    match counted {
        Counted::Known(usage) => [
            tokens(usage.input),
            tokens(usage.output),
            tokens(usage.cache_read),
            tokens(usage.cache_write),
        ],
        other => [
            unknown_word(other).unwrap_or_default(),
            "-".into(),
            "-".into(),
            "-".into(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso;

    #[test]
    fn a_duration_is_written_in_its_two_largest_units() {
        assert_eq!(duration(0), "0s");
        assert_eq!(duration(45_000), "45s");
        assert_eq!(duration(5 * 60_000), "5m");
        assert_eq!(duration(3_600_000 + 5 * 60_000), "1h05m");
        assert_eq!(duration(27 * 3_600_000), "1d03h");
        assert_eq!(duration(-5), "0s");
    }

    #[test]
    fn tokens_are_written_with_a_unit_from_a_thousand() {
        assert_eq!(
            (tokens(950), tokens(12_345), tokens(4_500_000)),
            ("950".into(), "12.3k".into(), "4.5M".into())
        );
    }

    #[test]
    fn the_offset_and_the_local_time_follow_the_minutes() {
        assert_eq!(offset(540), "UTC+09:00");
        assert_eq!(offset(-330), "UTC-05:30");
        let at = iso::parse("2026-11-10T20:30:00Z").unwrap();
        assert_eq!(iso::local_minute(at, 540), "2026-11-11 05:30");
    }

    #[test]
    fn a_figure_that_is_not_known_says_so_and_is_not_a_zero() {
        assert_eq!(usage_columns(&Counted::Unreadable)[0], "読めない");
        assert_eq!(usage_columns(&Counted::NoRecord)[0], "記録が無い");
        assert_eq!(usage_columns(&Counted::Known(Usage::default()))[0], "0");
    }
}
