//! UTC times in the ISO 8601 form `watch.jsonl` uses (`2026-10-16T02:02:03.123Z`, the form of JavaScript's `Date.toISOString()`), and the
//! UTC date alone (`2026-10-16`).
//!
//! This is the only conversion between epoch milliseconds and such a time: `watch.jsonl`, the Codex rollouts, the activity bar's reading of the conversation records
//! (`crates/agents-harness/src/watch/core/sessions/activity/record.rs`) and the decision table of `crates/agents-harness/tests/watch.rs` all call it.
//!
//! The standard library has no calendar, and this crate depends on no date crate, so the conversion between epoch milliseconds and a civil date
//! is written here with the days-from-civil algorithm. Pure.
//!
//! The one length of a day in milliseconds (`DAY_MS`), the start of a local day (`day_start`) and a time in the local time of an offset (`local_minute`) are here too: they are calendar
//! arithmetic on values the caller gives, so they read nothing of the machine (the machine's own clock and offset are in `crate::clock`).

/// The length of a day in milliseconds.
pub const DAY_MS: i64 = 86_400_000;

/// Days since 1970-01-01 of the civil date (proleptic Gregorian calendar).
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date (year, month, day) of the days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Epoch milliseconds as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn format(at_ms: i64) -> String {
    let in_day = at_ms.rem_euclid(DAY_MS);
    format!(
        "{}T{:02}:{:02}:{:02}.{:03}Z",
        format_date(at_ms),
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1_000 % 60,
        in_day % 1_000
    )
}

/// The UTC date of epoch milliseconds as `YYYY-MM-DD` (the date part of `format`).
pub fn format_date(at_ms: i64) -> String {
    let (year, month, day) = civil_from_days(at_ms.div_euclid(DAY_MS));
    format!("{year:04}-{month:02}-{day:02}")
}

/// The start of the local day that holds `at_ms`, in a zone `offset_minutes` ahead of UTC.
pub fn day_start(at_ms: i64, offset_minutes: i32) -> i64 {
    let offset = i64::from(offset_minutes) * 60_000;
    (at_ms + offset).div_euclid(DAY_MS) * DAY_MS - offset
}

/// `YYYY-MM-DD HH:MM` of `at_ms` in the local time of a zone `offset_minutes` ahead of UTC.
pub fn local_minute(at_ms: i64, offset_minutes: i32) -> String {
    format(at_ms + i64::from(offset_minutes) * 60_000)[..16].replace('T', " ")
}

/// Epoch milliseconds of `YYYY-MM-DDTHH:MM:SS[.fraction](Z|±HH:MM)`. None for anything else (a date with no time, a calendar date that does
/// not exist, and so on). The fraction is cut to milliseconds.
pub fn parse(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let number = |from: usize, len: usize| -> Option<i64> {
        let part = bytes.get(from..from + len)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(part).ok()?.parse().ok()
    };
    let (year, month, day) = (number(0, 4)?, number(5, 2)?, number(8, 2)?);
    if bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') || bytes.get(10) != Some(&b'T') {
        return None;
    }
    let (hour, minute, second) = (number(11, 2)?, number(14, 2)?, number(17, 2)?);
    if bytes.get(13) != Some(&b':') || bytes.get(16) != Some(&b':') {
        return None;
    }
    let mut at = 19;
    let mut millis = 0;
    if bytes.get(at) == Some(&b'.') {
        let digits = bytes[at + 1..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let kept = &text[at + 1..at + 1 + digits.min(3)];
        millis = kept.parse::<i64>().ok()? * 10_i64.pow(3 - kept.len() as u32);
        at += 1 + digits;
    }
    let offset_minutes = match bytes.get(at..) {
        Some(b"Z") => 0,
        Some([sign @ (b'+' | b'-'), ..]) if bytes.len() == at + 6 && bytes[at + 3] == b':' => {
            let offset = number(at + 1, 2)? * 60 + number(at + 4, 2)?;
            if *sign == b'-' { -offset } else { offset }
        }
        _ => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    // A day that does not exist in the month (such as February 30) does not round-trip.
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    Some(((days * 24 + hour) * 60 + minute - offset_minutes) * 60_000 + second * 1_000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_instants_in_the_to_iso_string_form() {
        // Passing examples measured with JavaScript's `new Date(ms).toISOString()`.
        for (ms, text) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (1_000, "1970-01-01T00:00:01.000Z"),
            (1_760_580_123_456, "2025-10-16T02:02:03.456Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (4_102_444_800_000, "2100-01-01T00:00:00.000Z"),
        ] {
            assert_eq!(format(ms), text);
            assert_eq!(parse(text), Some(ms), "{text}");
        }
    }

    #[test]
    fn format_date_is_the_date_part_of_format() {
        for (ms, text) in [
            (0, "1970-01-01"),
            (951_782_400_000, "2000-02-29"),
            (1_790_812_799_999, "2026-09-30"),
            (1_790_812_800_000, "2026-10-01"),
            (-1, "1969-12-31"),
        ] {
            assert_eq!(format_date(ms), text);
            assert_eq!(format(ms).split_once('T').map(|(day, _)| day), Some(text));
        }
    }

    /// The strings the two spellings of "a time in the local time of an offset" wrote before they were one (`stats::core::fmt::local_time` and `recall::cli::out::local`),
    /// for a positive and a negative offset, an offset that is not whole hours, a day boundary and a time before the epoch.
    #[test]
    fn local_minute_is_the_minute_in_the_local_time_of_the_offset() {
        for (utc, offset, local) in [
            ("2026-11-10T20:30:00Z", 540, "2026-11-11 05:30"),
            ("2026-11-10T20:30:59.999Z", 540, "2026-11-11 05:30"),
            ("2026-11-10T03:00:00Z", -300, "2026-11-09 22:00"),
            ("2026-11-10T03:00:00Z", 330, "2026-11-10 08:30"),
            ("2026-11-10T23:59:00Z", 0, "2026-11-10 23:59"),
            ("2026-11-11T00:00:00Z", 0, "2026-11-11 00:00"),
            ("1969-12-31T23:59:00Z", -60, "1969-12-31 22:59"),
        ] {
            assert_eq!(local_minute(parse(utc).unwrap(), offset), local, "{utc} {offset}");
        }
    }

    #[test]
    fn day_start_is_the_local_midnight_that_holds_the_time() {
        let at = |text: &str| parse(text).unwrap();
        // UTC+9: 2026-11-10 21:00 UTC is 2026-11-11 06:00, in the day that starts at 2026-11-10 15:00 UTC.
        assert_eq!(day_start(at("2026-11-10T21:00:00Z"), 540), at("2026-11-10T15:00:00Z"));
        assert_eq!(day_start(at("2026-11-10T15:00:00Z"), 540), at("2026-11-10T15:00:00Z"));
        assert_eq!(
            day_start(at("2026-11-10T14:59:59.999Z"), 540),
            at("2026-11-09T15:00:00Z")
        );
        assert_eq!(day_start(at("2026-11-10T03:00:00Z"), -300), at("2026-11-09T05:00:00Z"));
        assert_eq!(day_start(-1, 0), -DAY_MS);
        assert_eq!(DAY_MS, 24 * 60 * 60 * 1_000);
    }

    #[test]
    fn parse_takes_offsets_and_cuts_fractions() {
        assert_eq!(parse("1970-01-01T09:00:00+09:00"), Some(0));
        assert_eq!(parse("1969-12-31T19:00:00-05:00"), Some(0));
        assert_eq!(parse("1970-01-01T00:00:00.123456Z"), Some(123));
        assert_eq!(parse("1970-01-01T00:00:00.5Z"), Some(500));
    }

    #[test]
    fn parse_reads_the_form_the_clis_write_in_their_records() {
        // Passing examples: the form both CLIs write in a conversation record, with and without the fraction. 2026-10-16T09:00:00Z is 1_792_141_200_000.
        assert_eq!(parse("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse("2026-10-16T09:00:00.000Z"), Some(1_792_141_200_000));
        assert_eq!(parse("2026-10-16T09:00:01.5Z"), Some(1_792_141_201_500));
        assert_eq!(parse("2026-10-16T18:00:00+09:00"), Some(1_792_141_200_000));
    }

    #[test]
    fn parse_rejects_what_is_not_a_time() {
        for text in [
            "",
            "yesterday",
            "2026-10-16",
            "2026-10-16T02:02:03",
            "2026-13-01T00:00:00Z",
            "2026-02-30T00:00:00Z",
            "2026-10-16T24:00:00Z",
            "2026-10-16 02:02:03Z",
            "2026-10-16T02:02:03.Z",
            "2026-10-16T02:02:03+0900",
            "2026-10-16T02:02:03Zjunk",
            "2026-10-16T09:00:00",
            "2026-02-29T00:00:00Z",
            "2026-10-16t09:00:00z",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn round_trips_across_a_range_of_days() {
        // From the year 1 to the year 9999, which the 4-digit form of the year covers.
        for day in (-719_000..2_900_000).step_by(997) {
            let ms = day * 86_400_000 + 12_345_678;
            assert_eq!(parse(&format(ms)), Some(ms), "{ms}");
        }
    }
}
