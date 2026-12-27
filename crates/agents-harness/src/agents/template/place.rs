//! The locations under `tmp/` that the template writes to, and the date in their names.

use crate::iso;

/// Parent of the location where conflict results are written (relative to the repository).
pub(super) const SEED_MERGE_ROOT: &str = "tmp";
/// Name of the location (after the date) where conflict results and the bundled current version of files with no base
/// are written. The location from the previous run is deleted and recreated.
pub(super) const SEED_MERGE_NAME: &str = "harness-seed-merge";
/// Name of the location (after the date) where the local content that an overwrite would delete is saved. It is not
/// deleted, because it may be the only copy of the local change.
pub(super) const OVERWRITTEN_NAME: &str = "harness-seed-overwritten";

/// Today's date (local time; `YYYY-MM-DD`).
///
/// Local time is looked up by `crate::clock::local`, the one place that calls `localtime_r`. If it
/// cannot be looked up, this falls back to the UTC date (the number of seconds is returned as is).
pub(super) fn today() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let stamp = crate::clock::local(seconds, ' ');
    match stamp.split_once(' ') {
        Some((day, _)) if day.len() == 10 => day.to_string(),
        _ => utc_date(seconds),
    }
}

/// UTC date `YYYY-MM-DD` (a substitute when local time cannot be looked up; the calendar conversion is `iso`'s).
fn utc_date(seconds: i64) -> String {
    iso::format_date(seconds.saturating_mul(1_000))
}

/// The location where conflict results are written (relative to the repository; separated by the date of that day).
pub fn seed_merge_rel() -> String {
    format!("{SEED_MERGE_ROOT}/{}-{SEED_MERGE_NAME}", today())
}

/// The location where the saved content of an overwrite is written (relative to the repository; separated by the date
/// of that day).
pub(super) fn overwritten_rel() -> String {
    format!("{SEED_MERGE_ROOT}/{}-{OVERWRITTEN_NAME}", today())
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    #[test]
    fn utc_date_counts_days() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400), "2000-02-29");
        assert_eq!(utc_date(1_790_812_800), "2026-10-01");
    }

    #[test]
    fn today_has_the_iso_shape() {
        let text = today();
        let pattern = Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap();
        assert!(pattern.is_match(&text), "{text}");
    }

    #[test]
    fn work_places_have_the_dated_shape() {
        // The work directories under tmp/ use the dated form (tmp/<YYYY-MM-DD>-<work name>/) for things whose owner is
        // not a single one (-> the tmp-workspace skill). The location for saved content has a different name from the
        // conflict location, so it is not among the things deleted from the previous run.
        let pattern = Regex::new(r"^tmp/\d{4}-\d{2}-\d{2}-harness-seed-(merge|overwritten)$").unwrap();
        assert!(pattern.is_match(&seed_merge_rel()), "{}", seed_merge_rel());
        assert!(pattern.is_match(&overwritten_rel()), "{}", overwritten_rel());
        assert_ne!(seed_merge_rel(), overwritten_rel());
    }
}
