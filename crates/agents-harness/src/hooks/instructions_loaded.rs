//! Records which instruction files the host loaded (InstructionsLoaded → src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! An observe-only hook: Claude Code discards its output and it cannot block the loading, and this one prints nothing and
//! always ends with 0. It is called when a `CLAUDE.md` or `.claude/rules/*.md` file is loaded (at the start of the session,
//! when a file it imports is loaded with `load_reason` `include`, or later when one is loaded lazily). It appends one line
//! per file inside the clone to `<ledger_dir>/<session_id>.instructions`: the time (seconds since the epoch), the path
//! relative to the clone, `load_reason`, and the importing file's path (empty if none), separated by tabs. Files outside
//! the clone (the user's own CLAUDE.md in the home directory) are not recorded.
//!
//! The reader is C01 of doctor: that `CLAUDE.md` was loaded and `AGENTS.md` was loaded through its import is something only the host knows, so
//! the host's own hook leaves it where doctor can read it. When Claude Code reads `AGENTS.md` directly (no `CLAUDE.md`), the
//! event does not fire, so nothing is recorded for that form.

use std::fs;
use std::io::Write;

use super::util;
use crate::{clock, private_dir};

/// The most lines one session's file keeps (the oldest are dropped; one session loads a handful of files, and lazy loads
/// of nested files can add more).
const KEEP_LINES: usize = 100;

/// One line of the record: the time, the path of the loaded file, `load_reason`, and the importing file (relative to the
/// clone; empty if none). The fields are tab-separated in this order. `to_line` writes it and `parse` reads it, so doctor's
/// C01 reads the record with the same definition and the number and order of the fields are not kept in two places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub seconds: i64,
    pub rel: String,
    pub reason: String,
    pub parent: String,
}

impl Record {
    /// The line (without the newline).
    fn to_line(&self) -> String {
        format!("{}\t{}\t{}\t{}", self.seconds, self.rel, self.reason, self.parent)
    }

    /// Reads one line. None unless it has exactly the 4 tab-separated fields and the first is a number.
    pub fn parse(line: &str) -> Option<Record> {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            [seconds, rel, reason, parent] => Some(Record {
                seconds: seconds.parse().ok()?,
                rel: rel.to_string(),
                reason: reason.to_string(),
                parent: parent.to_string(),
            }),
            _ => None,
        }
    }
}

fn line_of(seconds: i64, rel: &str, reason: &str, parent: &str) -> String {
    Record {
        seconds,
        rel: rel.to_string(),
        reason: reason.to_string(),
        parent: parent.to_string(),
    }
    .to_line()
}

/// Appends `line` to `path`, then drops the oldest lines when there are more than `KEEP_LINES` (a failure to write is
/// not reported: the record is an aid for doctor, and never stops the session).
///
/// The line and its newline go out in one `write_all` call, so one `write(2)` on a file opened for append. Claude Code
/// starts the hook for `CLAUDE.md` and for `AGENTS.md` at the same moment, and `writeln!` writes the text and the newline
/// in two calls, between which the other process can write: its line then follows the first line without a newline, and
/// the two newlines are left behind as an empty line. The trimming does not truncate the file in place: a process that
/// appends while another trims would otherwise write into the truncated file and have its line overwritten, so the
/// kept lines go to a new file that is renamed over the record.
fn append_line(path: &std::path::Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut handle) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = handle.write_all(format!("{line}\n").as_bytes());
    }
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > KEEP_LINES * 2 {
        let kept = lines[lines.len() - KEEP_LINES..].join("\n");
        let staging = path.with_extension(format!("instructions.{}.tmp", private_dir::writer_mark()));
        if fs::write(&staging, format!("{kept}\n")).is_err() || fs::rename(&staging, path).is_err() {
            let _ = fs::remove_file(&staging);
        }
    }
}

/// InstructionsLoaded: records the loaded file when it is inside the clone. Always 0.
pub fn main() -> i32 {
    let Some(util::Start {
        advisory,
        payload,
        root,
        session,
    }) = util::start()
    else {
        return 0;
    };
    let Some(rel) = util::relative_to_root(&root, &util::text(&payload, "file_path")) else {
        return 0;
    };
    let parent = util::relative_to_root(&root, &util::text(&payload, "parent_file_path")).unwrap_or_default();
    let line = line_of(clock::now(), &rel, &util::text(&payload, "load_reason"), &parent);
    append_line(&advisory.ledger_file(&root, &session, ".instructions"), &line);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    // A line has the 4 fields in a fixed order, tab-separated, with an empty last field when nothing imported the file.
    #[test]
    fn a_line_has_four_tab_separated_fields() {
        assert_eq!(
            line_of(10, "AGENTS.md", "include", "CLAUDE.md"),
            "10\tAGENTS.md\tinclude\tCLAUDE.md"
        );
        assert_eq!(
            line_of(10, "CLAUDE.md", "session_start", ""),
            "10\tCLAUDE.md\tsession_start\t"
        );
    }

    // What `to_line` writes, `parse` reads back as the same record, for a line with and without the importing file. A line
    // with 3 or 5 fields, or with a first field that is not a number, is not read (doctor's C01 counts it as unreadable).
    #[test]
    fn a_written_line_is_read_back_and_other_shapes_are_not() {
        for (rel, reason, parent) in [
            ("AGENTS.md", "include", "CLAUDE.md"),
            ("CLAUDE.md", "session_start", ""),
        ] {
            let line = line_of(10, rel, reason, parent);
            assert_eq!(
                Record::parse(&line),
                Some(Record {
                    seconds: 10,
                    rel: rel.to_string(),
                    reason: reason.to_string(),
                    parent: parent.to_string(),
                })
            );
        }
        assert_eq!(Record::parse("10\tCLAUDE.md\tsession_start"), None);
        assert_eq!(Record::parse("10\ta\tb\tc\td"), None);
        assert_eq!(Record::parse("x\tCLAUDE.md\tsession_start\t"), None);
    }

    // A file keeps its lines until it passes twice the limit, then only the newest `KEEP_LINES` stay (the newest line
    // is never the one dropped).
    #[test]
    fn the_oldest_lines_are_dropped_past_twice_the_limit() {
        let dir = crate::tempdir::TempDir::new("instructions-trim").expect("temp directory");
        let path = dir.path.join("log/agent/s.instructions");
        for index in 0..KEEP_LINES * 2 {
            append_line(&path, &line_of(index as i64, "a.md", "include", ""));
        }
        assert_eq!(fs::read_to_string(&path).expect("read").lines().count(), KEEP_LINES * 2);
        append_line(&path, &line_of(9999, "last.md", "include", ""));
        let text = fs::read_to_string(&path).expect("read");
        assert_eq!(text.lines().count(), KEEP_LINES);
        assert!(text.lines().last().is_some_and(|line| line.starts_with("9999\t")));
    }

    // Hooks started at the same moment (Claude Code starts the one for CLAUDE.md and the one for AGENTS.md together) append
    // to one file without mixing: every line is whole, none is lost. The pair is a write in two calls (`writeln!`), which
    // mixed lines in the record of versions up to 2.14.1. Past twice the limit the trimming reads and replaces the file,
    // so a line appended in between can be lost (only after 200 lines in a session, which one session does not reach);
    // the lines that stay are whole all the same.
    #[test]
    fn lines_appended_at_the_same_moment_do_not_mix() {
        const WRITERS: usize = 8;
        let append_all = |each: usize| {
            let dir = crate::tempdir::TempDir::new("instructions-concurrent").expect("temp directory");
            let path = dir.path.join("log/agent/s.instructions");
            let gate = std::sync::Arc::new(std::sync::Barrier::new(WRITERS));
            let threads: Vec<_> = (0..WRITERS)
                .map(|writer| {
                    let (path, gate) = (path.clone(), gate.clone());
                    std::thread::spawn(move || {
                        gate.wait();
                        for index in 0..each {
                            let rel = if writer % 2 == 0 { "CLAUDE.md" } else { "AGENTS.md" };
                            append_line(
                                &path,
                                &line_of((writer * each + index) as i64, rel, "include", "CLAUDE.md"),
                            );
                        }
                    })
                })
                .collect();
            for thread in threads {
                thread.join().expect("writer");
            }
            let text = fs::read_to_string(&path).expect("read");
            let mut seen: Vec<i64> = Vec::new();
            for line in text.lines() {
                let fields: Vec<&str> = line.split('\t').collect();
                assert_eq!(fields.len(), 4, "mixed line: {line:?}");
                seen.push(fields[0].parse().expect("the first field is a number"));
            }
            seen.sort_unstable();
            seen
        };
        let each = KEEP_LINES * 2 / WRITERS;
        assert_eq!(append_all(each), (0..(WRITERS * each) as i64).collect::<Vec<_>>());
        assert!(!append_all(each * 3).is_empty());
    }
}
