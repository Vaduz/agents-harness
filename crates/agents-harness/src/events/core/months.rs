//! The month files: which file a time belongs to, and which files are past their time to live. Pure.
//!
//! A file is named `<YYYY>-<MM>.jsonl` and holds the lines of that month in UTC. The watch deletes a file whose whole month is older than the time to live, so a month the boundary falls in is kept whole: the lines in it
//! that are older than the boundary are read as they are, and that costs a month of size at most.

use crate::iso::{self, DAY_MS};

/// The default time to live, in days.
pub const KEEP_DAYS: u64 = 90;

/// The name of the file the time belongs to.
pub fn file_name(at_ms: i64) -> String {
    format!("{}.jsonl", &iso::format_date(at_ms)[..7])
}

/// The year and month of a file name, or None for any other name.
pub fn month_of(name: &str) -> Option<(i64, i64)> {
    let stem = name.strip_suffix(".jsonl")?;
    let (year, month) = stem.split_once('-')?;
    if year.len() != 4 || month.len() != 2 || !year.bytes().chain(month.bytes()).all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (year, month): (i64, i64) = (year.parse().ok()?, month.parse().ok()?);
    (1..=12).contains(&month).then_some((year, month))
}

/// The first instant of the month after the one the name gives (the month's end, exclusive), in epoch milliseconds.
fn month_end_ms(year: i64, month: i64) -> Option<i64> {
    let (year, month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    iso::parse(&format!("{year:04}-{month:02}-01T00:00:00Z"))
}

/// The files that are past their time to live at `now_ms`: those whose month ended at or before `now - keep_days`. A month the boundary falls in is not among them. Other names are never listed.
pub fn expired(names: &[String], now_ms: i64, keep_days: u64) -> Vec<String> {
    let boundary = now_ms.saturating_sub((keep_days as i64).saturating_mul(DAY_MS));
    let mut found: Vec<String> = names
        .iter()
        .filter(|name| {
            month_of(name)
                .and_then(|(year, month)| month_end_ms(year, month))
                .is_some_and(|end| end <= boundary)
        })
        .cloned()
        .collect();
    found.sort();
    found
}

/// The end of the month a file name gives (exclusive), in epoch milliseconds.
pub fn month_end_ms_of(name: &str) -> Option<i64> {
    let (year, month) = month_of(name)?;
    month_end_ms(year, month)
}

/// The start of the month a file name gives.
pub fn month_start_ms(name: &str) -> Option<i64> {
    let (year, month) = month_of(name)?;
    iso::parse(&format!("{year:04}-{month:02}-01T00:00:00Z"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> i64 {
        iso::parse(text).unwrap()
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn a_time_belongs_to_the_file_of_its_utc_month() {
        assert_eq!(file_name(at("2026-11-10T03:00:00Z")), "2026-11.jsonl");
        assert_eq!(file_name(at("2026-11-30T23:59:59.999Z")), "2026-11.jsonl");
        assert_eq!(file_name(at("2026-12-01T00:00:00Z")), "2026-12.jsonl");
        assert_eq!(file_name(at("2027-01-01T00:00:00Z")), "2027-01.jsonl");
    }

    #[test]
    fn only_a_name_of_the_form_year_month_is_a_month_file() {
        assert_eq!(month_of("2026-11.jsonl"), Some((2026, 11)));
        for other in [
            "2026-13.jsonl",
            "2026-00.jsonl",
            "2026-1.jsonl",
            "26-11.jsonl",
            "2026-11.json",
            "writer.lock",
            "2026-11.jsonl.tmp",
        ] {
            assert_eq!(month_of(other), None, "{other}");
        }
    }

    #[test]
    fn a_month_that_ended_before_the_boundary_is_deleted_and_the_month_holding_the_boundary_is_kept() {
        // Now is 2026-11-10; 90 days earlier is 2026-08-12. August ends 2026-09-01, which is after that, so August is kept; July ended 2026-08-01, before it, so July goes.
        let files = names(&[
            "2026-06.jsonl",
            "2026-07.jsonl",
            "2026-08.jsonl",
            "2026-09.jsonl",
            "2026-11.jsonl",
        ]);
        assert_eq!(
            expired(&files, at("2026-11-10T00:00:00Z"), 90),
            ["2026-06.jsonl", "2026-07.jsonl"]
        );
    }

    #[test]
    fn the_boundary_is_exact_to_the_millisecond_of_a_months_end() {
        let files = names(&["2026-08.jsonl"]);
        // The month ends at 2026-09-01T00:00:00Z. With a boundary exactly there it is deleted, and one millisecond earlier it is kept.
        let end = at("2026-09-01T00:00:00Z");
        assert_eq!(expired(&files, end + 90 * DAY_MS, 90), ["2026-08.jsonl"]);
        assert!(expired(&files, end + 90 * DAY_MS - 1, 90).is_empty());
    }

    #[test]
    fn a_name_that_is_not_a_month_file_is_never_deleted() {
        let files = names(&["writer.lock", "notes.txt", "2026-99.jsonl", "2020-01.jsonl.bak"]);
        assert!(expired(&files, at("2030-01-01T00:00:00Z"), 90).is_empty());
    }

    #[test]
    fn december_ends_at_the_start_of_the_next_year() {
        let files = names(&["2025-12.jsonl"]);
        let end = at("2026-01-01T00:00:00Z");
        assert_eq!(expired(&files, end + 30 * DAY_MS, 30), ["2025-12.jsonl"]);
        assert!(expired(&files, end + 30 * DAY_MS - 1, 30).is_empty());
    }
}
