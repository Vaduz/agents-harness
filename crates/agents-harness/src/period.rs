//! The period of the flags `--days`, `--since` and `--until` (`harness stats` and `harness recall`): what the three flags mean together, and the span of milliseconds it stands for.
//!
//! The words of the errors are not here: each command writes its own (`stats.*` and `recall.*`), and this module only says which error it is. Pure.

use crate::iso::{self, DAY_MS, day_start};

/// The most days `--days` takes.
pub const MAX_DAYS: u32 = 3650;

/// What the span is: the last days (today included), or from a date to a date (both in the local time, the last one included).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Period {
    Days(u32),
    Dates { since: String, until: Option<String> },
}

/// The span a period stands for, in epoch milliseconds (`to_ms` exclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub from_ms: i64,
    pub to_ms: i64,
}

/// What is wrong with the three flags taken together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// `--days` with `--since` or `--until`.
    DaysAndDates,
    /// `--until` without `--since`.
    UntilAlone,
    /// `--until` is before `--since`.
    UntilBeforeSince,
}

/// `text` when it is `YYYY-MM-DD` and a date of the calendar.
pub fn date(text: &str) -> Option<String> {
    (text.len() == 10 && iso::parse(&format!("{text}T00:00:00Z")).is_some()).then(|| text.to_string())
}

/// The days of `--days`: an integer from 1 to `MAX_DAYS`.
pub fn days(text: &str) -> Option<u32> {
    text.parse::<u32>().ok().filter(|days| (1..=MAX_DAYS).contains(days))
}

/// The period the three flags say, or None when none of them was given.
pub fn from_flags(days: Option<u32>, since: Option<String>, until: Option<String>) -> Result<Option<Period>, Conflict> {
    match (days, since, until) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => Err(Conflict::DaysAndDates),
        (None, None, Some(_)) => Err(Conflict::UntilAlone),
        (Some(days), None, None) => Ok(Some(Period::Days(days))),
        (None, None, None) => Ok(None),
        (None, Some(since), until) => {
            if until.as_ref().is_some_and(|until| *until < since) {
                return Err(Conflict::UntilBeforeSince);
            }
            Ok(Some(Period::Dates { since, until }))
        }
    }
}

/// The span the period asks for, in epoch milliseconds, at `now_ms` in a zone `offset_minutes` ahead of UTC. The end never passes now.
pub fn span_of(period: &Period, now_ms: i64, offset_minutes: i32) -> Span {
    let offset = i64::from(offset_minutes) * 60_000;
    let midnight = |date: &str| iso::parse(&format!("{date}T00:00:00Z")).unwrap_or(now_ms) - offset;
    match period {
        Period::Days(days) => Span {
            from_ms: day_start(now_ms, offset_minutes) - (i64::from(*days) - 1) * DAY_MS,
            to_ms: now_ms,
        },
        Period::Dates { since, until } => Span {
            from_ms: midnight(since),
            to_ms: until
                .as_ref()
                .map_or(now_ms, |until| (midnight(until) + DAY_MS).min(now_ms)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> i64 {
        iso::parse(text).unwrap()
    }

    #[test]
    fn the_last_days_include_today_and_start_at_a_local_midnight() {
        // At UTC+9, 2026-11-10 21:00 UTC is 2026-11-11 06:00 local. Three days are 11-09, 11-10 and 11-11, and the first starts at 11-08 15:00 UTC.
        let now = at("2026-11-10T21:00:00Z");
        let span = span_of(&Period::Days(3), now, 540);
        assert_eq!((span.from_ms, span.to_ms), (at("2026-11-08T15:00:00Z"), now));
        assert_eq!(span_of(&Period::Days(1), now, 540).from_ms, at("2026-11-10T15:00:00Z"));
    }

    #[test]
    fn dates_are_local_dates_and_the_last_one_is_included_but_the_end_never_passes_now() {
        let now = at("2026-11-10T21:00:00Z");
        let dates = Period::Dates {
            since: "2026-11-01".into(),
            until: Some("2026-11-03".into()),
        };
        let span = span_of(&dates, now, 540);
        assert_eq!(
            (span.from_ms, span.to_ms),
            (at("2026-10-31T15:00:00Z"), at("2026-11-03T15:00:00Z"))
        );
        let future = Period::Dates {
            since: "2026-11-01".into(),
            until: Some("2026-12-31".into()),
        };
        assert_eq!(span_of(&future, now, 540).to_ms, now);
        let open = Period::Dates {
            since: "2026-11-01".into(),
            until: None,
        };
        assert_eq!(span_of(&open, now, 540).to_ms, now);
    }

    #[test]
    fn a_date_is_a_date_of_the_calendar_in_ten_characters() {
        for (text, ok) in [
            ("2026-11-10", true),
            ("2024-02-29", true),
            ("2026-02-29", false),
            ("2026-13-01", false),
            ("2026-1-10", false),
            ("20261110", false),
            ("2026-11-10T", false),
            ("", false),
        ] {
            assert_eq!(date(text).is_some(), ok, "{text}");
        }
        assert_eq!(date("2026-11-10").as_deref(), Some("2026-11-10"));
    }

    #[test]
    fn days_are_from_one_to_the_most_and_nothing_else() {
        for (text, expected) in [
            ("1", Some(1)),
            ("3650", Some(3650)),
            ("+7", Some(7)),
            ("0", None),
            ("3651", None),
            ("-1", None),
            ("4294967297", None),
            ("seven", None),
            ("", None),
        ] {
            assert_eq!(days(text), expected, "{text}");
        }
    }

    #[test]
    fn the_flags_together_make_one_period_or_one_conflict() {
        let since = || Some("2026-11-01".to_string());
        let until = |text: &str| Some(text.to_string());
        assert_eq!(from_flags(None, None, None), Ok(None));
        assert_eq!(from_flags(Some(3), None, None), Ok(Some(Period::Days(3))));
        assert_eq!(
            from_flags(None, since(), None),
            Ok(Some(Period::Dates {
                since: "2026-11-01".into(),
                until: None
            }))
        );
        assert_eq!(
            from_flags(None, since(), until("2026-11-01")),
            Ok(Some(Period::Dates {
                since: "2026-11-01".into(),
                until: Some("2026-11-01".into())
            }))
        );
        assert_eq!(from_flags(Some(3), since(), None), Err(Conflict::DaysAndDates));
        assert_eq!(
            from_flags(Some(3), None, until("2026-11-03")),
            Err(Conflict::DaysAndDates)
        );
        assert_eq!(from_flags(None, None, until("2026-11-03")), Err(Conflict::UntilAlone));
        assert_eq!(
            from_flags(None, since(), until("2026-10-31")),
            Err(Conflict::UntilBeforeSince)
        );
    }
}
