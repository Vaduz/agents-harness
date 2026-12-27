use super::*;
use crate::events::core::record::Body;
use crate::iso;
use crate::tempdir::TempDir;
use std::fs::OpenOptions;
use std::io::Write;

fn at(text: &str) -> i64 {
    iso::parse(text).unwrap()
}

fn alive(at_ms: i64) -> Record {
    Record {
        at_ms,
        body: Body::Alive,
    }
}

fn append(dir: &Path, name: &str, records: &[Record]) {
    std::fs::create_dir_all(dir).unwrap();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(name))
        .unwrap();
    for record in records {
        writeln!(file, "{}", record.encode()).unwrap();
    }
}

fn times(records: &[Record]) -> Vec<i64> {
    records.iter().map(|record| record.at_ms).collect()
}

const MIN: i64 = 60_000;

#[test]
fn the_first_read_goes_back_from_the_end_and_stops_at_the_first_line_older_than_the_look_back() {
    let scratch = TempDir::new("agents-harness-tail-back-").unwrap();
    let dir = scratch.path.join("events");
    let now = at("2026-11-20T12:00:00Z");
    // A line every minute for 20 days; the look-back is a day.
    let lines: Vec<Record> = (0..20 * 24 * 60)
        .map(|n| alive(now - (20 * 24 * 60 - n) * MIN))
        .collect();
    append(&dir, "2026-11.jsonl", &lines);
    let size = std::fs::metadata(dir.join("2026-11.jsonl")).unwrap().len();
    let mut tail = Tail::with_limits(&dir, 24 * 60 * MIN, BUDGET_BYTES);
    let found = times(tail.refresh(now));
    assert_eq!(found.first().copied(), Some(now - 24 * 60 * MIN));
    assert_eq!(found.last().copied(), Some(now - MIN));
    assert_eq!(found.len(), 24 * 60);
    // Passing example: a chunk or two of the file is read, not the whole file.
    assert!(tail.bytes_read() < size / 4, "{} of {size}", tail.bytes_read());
}

#[test]
fn a_later_read_takes_only_what_was_appended_and_never_the_head_again() {
    let scratch = TempDir::new("agents-harness-tail-append-").unwrap();
    let dir = scratch.path.join("events");
    let now = at("2026-11-20T12:00:00Z");
    append(&dir, "2026-11.jsonl", &[alive(now - 10 * MIN), alive(now - 5 * MIN)]);
    let mut tail = Tail::new(&dir);
    assert_eq!(tail.refresh(now).len(), 2);
    let after_first = tail.bytes_read();
    // Nothing appended: nothing is read.
    assert_eq!(tail.refresh(now + MIN).len(), 2);
    assert_eq!(tail.bytes_read(), after_first);
    // Two lines appended: only they are read.
    append(&dir, "2026-11.jsonl", &[alive(now + 2 * MIN), alive(now + 3 * MIN)]);
    let line = alive(now).encode().len() as u64 + 1;
    assert_eq!(tail.refresh(now + 4 * MIN).len(), 4);
    assert_eq!(tail.bytes_read() - after_first, 2 * line);
}

#[test]
fn a_line_the_writer_has_not_finished_is_left_for_the_next_read() {
    let scratch = TempDir::new("agents-harness-tail-partial-").unwrap();
    let dir = scratch.path.join("events");
    let now = at("2026-11-20T12:00:00Z");
    append(&dir, "2026-11.jsonl", &[alive(now - 5 * MIN)]);
    let mut tail = Tail::new(&dir);
    assert_eq!(tail.refresh(now).len(), 1);
    let text = alive(now - MIN).encode();
    let (head, rest) = text.split_at(text.len() / 2);
    let mut file = OpenOptions::new().append(true).open(dir.join("2026-11.jsonl")).unwrap();
    write!(file, "{head}").unwrap();
    // Failing example: half a line is not a line, and is not counted as one that could not be read.
    assert_eq!(tail.refresh(now).len(), 1);
    writeln!(file, "{rest}").unwrap();
    assert_eq!(times(tail.refresh(now)), [now - 5 * MIN, now - MIN]);
}

#[test]
fn the_byte_budget_stops_the_first_read_and_what_was_not_read_is_not_made_up() {
    let scratch = TempDir::new("agents-harness-tail-budget-").unwrap();
    let dir = scratch.path.join("events");
    let now = at("2026-11-20T12:00:00Z");
    let lines: Vec<Record> = (0..1000).map(|n| alive(now - (1000 - n) * MIN)).collect();
    append(&dir, "2026-11.jsonl", &lines);
    let line = alive(now).encode().len() as u64 + 1;
    // A budget of 100 lines, with the look-back far wider than the 1000 lines.
    let mut tail = Tail::with_limits(&dir, 10_000 * MIN, 100 * line);
    let found = times(tail.refresh(now));
    assert!(tail.bytes_read() <= 100 * line);
    assert!(found.len() <= 100 && found.len() >= 90, "{}", found.len());
    assert_eq!(found.last().copied(), Some(now - MIN));
    // The lines it did read are the newest ones, and the ones after are still picked up.
    append(&dir, "2026-11.jsonl", &[alive(now + MIN)]);
    assert_eq!(
        tail.refresh(now + 2 * MIN).last().map(|record| record.at_ms),
        Some(now + MIN)
    );
}

#[test]
fn the_month_before_is_read_when_the_newest_file_begins_inside_the_look_back_and_not_otherwise() {
    let scratch = TempDir::new("agents-harness-tail-months-").unwrap();
    let dir = scratch.path.join("events");
    let now = at("2026-12-02T00:00:00Z");
    append(
        &dir,
        "2026-11.jsonl",
        &[
            alive(at("2026-11-20T00:00:00Z")),
            alive(at("2026-11-29T00:00:00Z")),
            alive(at("2026-11-30T23:00:00Z")),
        ],
    );
    append(&dir, "2026-12.jsonl", &[alive(at("2026-12-01T10:00:00Z"))]);
    // Seven days back from the 2nd: the 29th and 30th of November count, the 20th does not.
    let mut tail = Tail::with_limits(&dir, 7 * 24 * 60 * MIN, BUDGET_BYTES);
    assert_eq!(
        times(tail.refresh(now)),
        [
            at("2026-11-29T00:00:00Z"),
            at("2026-11-30T23:00:00Z"),
            at("2026-12-01T10:00:00Z")
        ]
    );
    // Failing example: with only the new month's file, a short look-back does not open the old one.
    let mut short = Tail::with_limits(&dir, 12 * 60 * MIN, BUDGET_BYTES);
    let before = short.bytes_read();
    assert_eq!(
        times(short.refresh(at("2026-12-01T20:00:00Z"))),
        [at("2026-12-01T10:00:00Z")]
    );
    assert!(short.bytes_read() - before < 200);
    // A directory with no month files is an empty log, and nothing is created.
    let none = scratch.path.join("none");
    assert!(Tail::new(&none).refresh(now).is_empty());
    assert!(!none.exists());
}

#[test]
fn a_file_that_became_smaller_is_read_again_from_its_end() {
    let scratch = TempDir::new("agents-harness-tail-shrink-").unwrap();
    let dir = scratch.path.join("events");
    let now = at("2026-11-20T12:00:00Z");
    append(
        &dir,
        "2026-11.jsonl",
        &[alive(now - 30 * MIN), alive(now - 20 * MIN), alive(now - 10 * MIN)],
    );
    let mut tail = Tail::new(&dir);
    assert_eq!(tail.refresh(now).len(), 3);
    std::fs::remove_file(dir.join("2026-11.jsonl")).unwrap();
    append(&dir, "2026-11.jsonl", &[alive(now - 5 * MIN)]);
    assert_eq!(times(tail.refresh(now)), [now - 5 * MIN]);
}

#[test]
fn lines_that_fall_out_of_the_look_back_are_dropped_as_time_passes() {
    let scratch = TempDir::new("agents-harness-tail-drop-").unwrap();
    let dir = scratch.path.join("events");
    let now = at("2026-11-20T12:00:00Z");
    append(&dir, "2026-11.jsonl", &[alive(now - 50 * MIN), alive(now - 10 * MIN)]);
    let mut tail = Tail::with_limits(&dir, 60 * MIN, BUDGET_BYTES);
    assert_eq!(tail.refresh(now).len(), 2);
    assert_eq!(times(tail.refresh(now + 20 * MIN)), [now - 10 * MIN]);
}
