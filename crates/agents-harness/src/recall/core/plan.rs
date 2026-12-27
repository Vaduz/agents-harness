//! What to read of the host's record next, which files are a kept session's, and which have outlived their time (→ docs/decisions/recall.md#保管は前に読んだ位置より後ろだけを読み書く側の失敗で止めない).
//!
//! Pure: the sizes, the bytes and the times come in as arguments.

use super::item::Mark;
use crate::iso::DAY_MS;

/// Where the next read of the host's record starts.
#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    /// The record has not grown since the mark: nothing to read.
    Nothing,
    /// Read from this offset on.
    From(u64),
    /// The record was replaced or shrunk: read it from the top, and skip the items that are kept already.
    Restart,
}

/// Where to start, given the last mark, the size the record has now, whether the byte before the mark's offset is a line break (a record that was replaced by a larger one is told by that), and the version of the
/// extraction now (`extract::version`). A record read by an older version is read again from the top: what the older version did not take is in the part it has read already.
pub fn start(mark: Option<Mark>, size: u64, before_is_break: bool, version: u32) -> Start {
    match mark {
        None => Start::From(0),
        Some(mark) if mark.ex < version => Start::Restart,
        Some(mark) if mark.off == 0 => Start::From(0),
        Some(mark) if size < mark.off || !before_is_break => Start::Restart,
        Some(mark) if size == mark.off => Start::Nothing,
        Some(mark) => Start::From(mark.off),
    }
}

/// The length of `bytes` up to and including its last line break: what can be taken as whole lines. The host may be in the middle of writing the last line, and that line is left for the next time.
pub fn complete_len(bytes: &[u8]) -> usize {
    bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1)
}

/// Whether a file name is a kept session's: `claude-<id>.jsonl` or `codex-<id>.jsonl`, with an id of hex digits and `-`. The lock files, the marker and the errors file are not.
pub fn is_session_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".jsonl") else {
        return false;
    };
    let Some(id) = stem.strip_prefix("claude-").or_else(|| stem.strip_prefix("codex-")) else {
        return false;
    };
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The files past their time at `now_ms`: a session's file whose last write was `keep_days` days ago or more. `keep_days` of 0 keeps everything. A name that is not a session's is never listed.
pub fn expired(files: &[(String, i64)], now_ms: i64, keep_days: u64) -> Vec<String> {
    if keep_days == 0 {
        return Vec::new();
    }
    let boundary = now_ms.saturating_sub((keep_days as i64).saturating_mul(DAY_MS));
    let mut found: Vec<String> = files
        .iter()
        .filter(|(name, written)| is_session_file(name) && *written <= boundary)
        .map(|(name, _)| name.clone())
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(off: u64) -> Option<Mark> {
        Some(Mark {
            off,
            size: off,
            at: 0,
            ex: 1,
        })
    }

    #[test]
    fn the_read_starts_after_the_mark_and_not_again_when_nothing_grew() {
        assert_eq!(start(None, 100, false, 1), Start::From(0));
        assert_eq!(start(mark(40), 100, true, 1), Start::From(40));
        // Passing: a record that did not grow gives nothing to read.
        assert_eq!(start(mark(100), 100, true, 1), Start::Nothing);
    }

    #[test]
    fn a_record_read_by_an_older_extraction_is_read_again_and_one_read_by_this_version_is_not() {
        // Failing: read by version 1, the extraction is now version 2 — even when the record did not grow.
        assert_eq!(start(mark(100), 100, true, 2), Start::Restart);
        assert_eq!(start(mark(40), 100, true, 2), Start::Restart);
        // Passing: the same version, or a newer one that wrote the mark.
        assert_eq!(start(mark(100), 100, true, 1), Start::Nothing);
        let newer = Some(Mark {
            ex: 3,
            ..mark(100).unwrap()
        });
        assert_eq!(start(newer, 100, true, 2), Start::Nothing);
    }

    #[test]
    fn a_record_that_shrank_or_was_replaced_is_read_from_the_top() {
        // Shrunk, and replaced by a larger one (the byte before the offset is not a line break).
        assert_eq!(start(mark(100), 60, true, 1), Start::Restart);
        assert_eq!(start(mark(40), 100, false, 1), Start::Restart);
        // An empty mark has nothing before it to check.
        assert_eq!(start(mark(0), 100, false, 1), Start::From(0));
    }

    #[test]
    fn only_whole_lines_are_taken_and_a_half_written_last_line_is_left() {
        assert_eq!(complete_len(b"a\nb\n"), 4);
        assert_eq!(complete_len(b"a\nb"), 2);
        assert_eq!(complete_len(b"half"), 0);
        assert_eq!(complete_len(b""), 0);
    }

    #[test]
    fn a_kept_session_is_told_by_its_name() {
        for name in ["claude-0a1b2c3d-1111.jsonl", "codex-01a19a0c-dca0-70f2.jsonl"] {
            assert!(is_session_file(name), "{name}");
        }
        // Failing: the errors file, the marker, a lock file, another agent, a path, and an id that is not hex.
        for name in [
            "errors.jsonl",
            ".sweep",
            "claude-aaaa.lock",
            "gemini-aaaa.jsonl",
            "claude-../aaaa.jsonl",
            "claude-xyz.jsonl",
            "claude-.jsonl",
            "claude-aaaa.jsonl.tmp",
        ] {
            assert!(!is_session_file(name), "{name}");
        }
    }

    #[test]
    fn only_session_files_past_their_time_are_listed_and_zero_keeps_everything() {
        let now = 1000 * DAY_MS;
        let files = vec![
            ("claude-aaaa.jsonl".to_string(), now - 400 * DAY_MS),
            ("codex-bbbb.jsonl".to_string(), now - 364 * DAY_MS),
            ("errors.jsonl".to_string(), now - 900 * DAY_MS),
            (".sweep".to_string(), 0),
            ("notes.txt".to_string(), 0),
        ];
        assert_eq!(expired(&files, now, 365), ["claude-aaaa.jsonl"]);
        // The boundary day itself is past.
        assert_eq!(expired(&files, now, 364), ["claude-aaaa.jsonl", "codex-bbbb.jsonl"]);
        assert!(expired(&files, now, 0).is_empty());
    }
}
