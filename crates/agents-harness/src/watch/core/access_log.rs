//! Reading access rows out of a dev server's log. Pure; nothing touches the disk.
//!
//! A dev server's stdout collects in one file, and it writes requests into it as ` GET /easy/ 200 in 741ms (next.js: 53ms, ...)`. The dashboard shows the tail of
//! that file in a pane per server. When there is not a single access row, **the raw tail is shown instead**: a server running in production mode writes no
//! request lines at all, and a pane that is always empty is a pane nobody looks at; the startup and error lines are worth more there.

use std::sync::OnceLock;

use regex::Regex;

use super::types::clone::AccessRow;

/// The request line a dev server writes. Only the `GET /easy/ 200 in 741ms` shape is picked up.
fn request_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"^\s*(GET|HEAD|POST|PUT|PATCH|DELETE|OPTIONS)\s+(\S+)\s+(\d{3})\s+in\s+([\d.]+)(ms|s)\b").unwrap()
    })
}

/// Startup decoration of a dev server's banner. Worth nothing even in the raw view, so it is dropped there too.
fn noise_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"^\s*(- (Local|Network|Environments):|▲ Next\.js|✓ Ready|✓ Compiled|✓ Running next\.config)")
            .unwrap()
    })
}

/// Reads one line. None when it is not a request line. The caller attaches the time: the line carries none.
pub fn parse_access_line(line: &str, at_ms: Option<i64>) -> Option<AccessRow> {
    let found = request_pattern().captures(line)?;
    let value: f64 = found[4].parse().ok()?;
    let ms = if value.is_finite() {
        let ms = if &found[5] == "s" { value * 1_000.0 } else { value };
        Some(ms.round() as u64)
    } else {
        None
    };
    Some(AccessRow {
        at_ms,
        method: Some(found[1].to_string()),
        target: found[2].to_string(),
        status: found[3].parse().ok(),
        ms,
    })
}

/// Folds an unparsed line into a row.
fn raw_row(line: &str, at_ms: Option<i64>) -> AccessRow {
    AccessRow {
        at_ms,
        method: None,
        target: line.trim().to_string(),
        status: None,
        ms: None,
    }
}

/// The last `limit` rows from the tail of a log, **oldest first**. Access rows win if there are any; otherwise the raw lines (minus the decoration) are used.
pub fn access_rows(text: &str, limit: usize, at_ms: Option<i64>) -> Vec<AccessRow> {
    if limit == 0 {
        return Vec::new();
    }
    let lines: Vec<&str> = text.split('\n').filter(|line| !line.trim().is_empty()).collect();
    let requests: Vec<AccessRow> = lines.iter().filter_map(|line| parse_access_line(line, at_ms)).collect();
    if !requests.is_empty() {
        return tail(requests, limit);
    }
    let raw: Vec<AccessRow> = lines
        .iter()
        .filter(|line| !noise_pattern().is_match(line))
        .map(|line| raw_row(line, at_ms))
        .collect();
    tail(raw, limit)
}

fn tail(mut rows: Vec<AccessRow>, limit: usize) -> Vec<AccessRow> {
    let excess = rows.len().saturating_sub(limit);
    rows.drain(..excess);
    rows
}

/// The class of an HTTP status. Choosing a colour for it is the view's job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessClass {
    Ok,
    Redirect,
    ClientError,
    ServerError,
    Unknown,
}

pub fn access_class(status: Option<u16>) -> AccessClass {
    match status {
        None => AccessClass::Unknown,
        Some(status) if status >= 500 => AccessClass::ServerError,
        Some(status) if status >= 400 => AccessClass::ClientError,
        Some(status) if status >= 300 => AccessClass::Redirect,
        Some(_) => AccessClass::Ok,
    }
}

/// A duration for display (`741ms`, `2.5s`).
pub fn format_ms(ms: Option<u64>) -> String {
    match ms {
        None => String::new(),
        Some(ms) if ms >= 1_000 => format!("{:.1}s", ms as f64 / 1_000.0),
        Some(ms) => format!("{ms}ms"),
    }
}

/// Attaches the **one timestamp that can be known** to a backlog read (rows that were in the file before watching started). The lines carry no time of their own, so
/// when a backlogged row happened is unknowable. The one fact available is the file's mtime, which is when **the last line** was written, so only that row gets it. If the file's
/// final line is decoration, or otherwise does not match the last row being shown, nothing is stamped: no row is made to claim another row's time.
pub fn stamp_final_line(rows: &[AccessRow], text: &str, at_ms: i64) -> Vec<AccessRow> {
    let last = text.split('\n').rfind(|line| !line.trim().is_empty());
    let (Some(last), Some(row)) = (last, rows.last()) else {
        return rows.to_vec();
    };
    if !is_final_line(row, last) {
        return rows.to_vec();
    }
    let mut stamped = rows.to_vec();
    if let Some(slot) = stamped.last_mut() {
        slot.at_ms = Some(at_ms);
    }
    stamped
}

/// Whether the line is the very row being shown last.
fn is_final_line(row: &AccessRow, line: &str) -> bool {
    match parse_access_line(line, None) {
        None => row.method.is_none() && row.target == line.trim(),
        Some(parsed) => parsed.method == row.method && parsed.target == row.target && parsed.status == row.status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Copied from a real dev server log (2026-08-20).
    const WEB_LOG: &str = " ▲ Next.js 16.3.1\n - Local:         http://localhost:3000\n ✓ Ready in 318ms\n\n GET / 200 in 2.5s (next.js: 1718ms, application-code: 738ms)\n GET /easy/ 200 in 741ms (next.js: 53ms, application-code: 688ms)\n GET /missing/ 404 in 12ms";

    fn targets(rows: &[AccessRow]) -> Vec<&str> {
        rows.iter().map(|row| row.target.as_str()).collect()
    }

    #[test]
    fn a_request_line_gives_method_path_status_and_duration() {
        assert_eq!(
            parse_access_line(" GET /easy/ 200 in 741ms (next.js: 53ms)", None),
            Some(AccessRow {
                at_ms: None,
                method: Some("GET".to_string()),
                target: "/easy/".to_string(),
                status: Some(200),
                ms: Some(741)
            })
        );
        // The time comes from the caller, a duration in seconds becomes milliseconds, and methods other than GET are picked up.
        assert_eq!(
            parse_access_line(" GET / 200 in 5ms", Some(1_700_000)).unwrap().at_ms,
            Some(1_700_000)
        );
        assert_eq!(parse_access_line(" GET / 200 in 2.5s", None).unwrap().ms, Some(2_500));
        assert_eq!(
            parse_access_line(" POST /api/tasks 500 in 30ms", None).unwrap().status,
            Some(500)
        );
    }

    #[test]
    fn a_line_that_is_not_a_request_is_none() {
        // Failing examples: the banner, the ready line, and a start marker.
        for line in [
            " ✓ Ready in 318ms",
            "▲ Next.js 16.3.1",
            "--- start 2026-08-19T17:29:59.290Z port=4321 ---",
        ] {
            assert_eq!(parse_access_line(line, None), None, "{line}");
        }
    }

    #[test]
    fn only_the_access_rows_come_back_oldest_first_and_cut_from_the_newest_end() {
        assert_eq!(targets(&access_rows(WEB_LOG, 10, None)), ["/", "/easy/", "/missing/"]);
        assert_eq!(targets(&access_rows(WEB_LOG, 2, None)), ["/easy/", "/missing/"]);
        assert!(access_rows(WEB_LOG, 0, None).is_empty());
        assert!(access_rows("", 5, None).is_empty());
    }

    #[test]
    fn the_raw_log_is_shown_when_there_is_not_a_single_access_row() {
        // A server in production mode writes no request lines, so a pane that insisted on them would always be empty. The banner decoration is dropped from the raw view.
        let raw = "✓ Ready in 75ms\n--- start 2026-08-19T18:15:22.286Z port=4321 ---";
        let rows = access_rows(raw, 5, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].method, None);
        assert!(rows[0].target.contains("start 2026-08-19"));
    }

    #[test]
    fn the_status_falls_into_five_classes() {
        let cases = [
            (Some(200), AccessClass::Ok),
            (Some(304), AccessClass::Redirect),
            (Some(404), AccessClass::ClientError),
            (Some(500), AccessClass::ServerError),
            (None, AccessClass::Unknown),
        ];
        for (status, class) in cases {
            assert_eq!(access_class(status), class, "{status:?}");
        }
    }

    #[test]
    fn a_duration_switches_to_seconds_at_one_second() {
        assert_eq!(format_ms(Some(741)), "741ms");
        assert_eq!(format_ms(Some(2_500)), "2.5s");
        assert_eq!(format_ms(None), "");
    }

    /// Builds an access line. **Read this together with `parse_access_line`**: the two are a contract. A server in production mode writes no request lines, so an
    /// application that wants its requests to show up in the pane emits this exact shape itself, and then one parser reads both.
    fn format_access_line(method: &str, target: &str, status: u16, ms: u64) -> String {
        format!(" {method} {target} {status} in {ms}ms")
    }

    #[test]
    fn a_formatted_line_is_read_back_by_the_parser() {
        let line = format_access_line("GET", "/a", 200, 12);
        let row = parse_access_line(&line, None).unwrap();
        assert_eq!((row.target.as_str(), row.status, row.ms), ("/a", Some(200), Some(12)));
    }

    fn rows_of(text: &str) -> Vec<AccessRow> {
        access_rows(text, 10, None)
    }

    #[test]
    fn only_the_last_row_is_stamped_with_the_mtime() {
        let text = " GET /a/ 200 in 5ms\n GET /b/ 200 in 7ms\n";
        let stamped = stamp_final_line(&rows_of(text), text, 9_000);
        assert_eq!(
            stamped
                .iter()
                .map(|row| (row.target.as_str(), row.at_ms))
                .collect::<Vec<_>>(),
            [("/a/", None), ("/b/", Some(9_000))]
        );
    }

    #[test]
    fn nothing_is_stamped_when_the_file_ends_in_decoration_that_is_not_the_last_row_shown() {
        let text = " GET /a/ 200 in 5ms\n ✓ Compiled /easy in 120ms\n";
        let stamped = stamp_final_line(&rows_of(text), text, 9_000);
        assert_eq!(stamped.iter().map(|row| row.at_ms).collect::<Vec<_>>(), [None]);
    }

    #[test]
    fn the_last_row_of_the_raw_fallback_is_stamped_too_and_no_rows_means_nothing() {
        let text = "--- start 2026-08-20T02:00:00.000Z port=4321 ---\n";
        assert_eq!(
            stamp_final_line(&rows_of(text), text, 9_000)
                .iter()
                .map(|row| row.at_ms)
                .collect::<Vec<_>>(),
            [Some(9_000)]
        );
        assert!(stamp_final_line(&[], "", 9_000).is_empty());
    }
}
