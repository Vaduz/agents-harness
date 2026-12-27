//! What the host recorded about loading the instruction files, and what C01 reads from it.
//!
//! The record is written by the hook `instructions-loaded` (`crate::hooks::instructions_loaded`), one file per session
//! under the ledger directory, so the host itself tells whether `CLAUDE.md` was loaded and `AGENTS.md` was loaded through
//! its import. This module reads those files and decides; it does not start the host.

use std::path::Path;

/// One line of a record: the time (seconds since the epoch), the path of the loaded file relative to the clone, and
/// `load_reason`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Line {
    pub at: i64,
    pub rel: String,
    pub reason: String,
}

/// One session's record: the lines that can be read, and whether any line could not be (so the lines say what was loaded
/// at least, and not what was not).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Session {
    pub lines: Vec<Line>,
    pub unreadable: bool,
}

/// Reads the text of one session's record. A line is read only when it has exactly the 4 tab-separated fields the hook
/// writes and the first is a number. Any other line that is not empty is not guessed at and is not used: two hooks that
/// started at the same moment could write their lines into one (versions up to 2.14.1 did), and such a line cannot be split
/// back into the two records for certain (the 4th field of the first runs into the time of the second). It sets
/// `unreadable`, so `decide` does not take the absence of a line from that session as a fact. An empty line is what the
/// two newlines of such a mix leave, and says nothing.
pub(super) fn parse(text: &str) -> Session {
    let mut session = Session::default();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        match crate::hooks::instructions_loaded::Record::parse(line) {
            Some(record) => session.lines.push(Line {
                at: record.seconds,
                rel: record.rel,
                reason: record.reason,
            }),
            None => session.unreadable = true,
        }
    }
    session
}

/// Why the invocation cell is not checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    /// No session has left a record (the hook is wired but no session has started in this clone, or log/ is new).
    NoRecord,
    /// Sessions left records, but none loaded `CLAUDE.md` at its start (the form where the host reads `AGENTS.md`
    /// directly, for which the event does not fire).
    NoClaudeMd,
    /// The latest session started before `CLAUDE.md` or `AGENTS.md` was last changed, so it says nothing of the files now.
    Stale,
    /// The session that decides has a line that could not be read, so it is not known whether `AGENTS.md` was loaded.
    Unreadable,
}

/// What the latest session that loaded `CLAUDE.md` shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    /// `AGENTS.md` was loaded (through the import of `CLAUDE.md`).
    Loaded,
    /// `CLAUDE.md` was loaded and `AGENTS.md` was not: the import does not take effect.
    NotLoaded,
    /// Nothing can be said (→ `Why`).
    Unchecked(Why),
}

/// Decides from the sessions' records, newest session first (`sessions`), and the time `CLAUDE.md` or `AGENTS.md` was last
/// changed (`changed`, seconds since the epoch). The session looked at is the newest one that loaded `CLAUDE.md` at its
/// start; if it started before `changed`, it is not used. A newer session that has a line that could not be read and
/// shows no such start decides nothing either (the line may have been the start): the answer is `Unreadable`, and an older
/// session is not asked in its place. `NotLoaded` is said only of a session with no unreadable line.
pub(super) fn decide(sessions: &[Session], changed: i64) -> Seen {
    if sessions.is_empty() {
        return Seen::Unchecked(Why::NoRecord);
    }
    let started = |session: &Session| {
        session
            .lines
            .iter()
            .find(|line| line.rel == "CLAUDE.md" && line.reason == "session_start")
            .map(|line| line.at)
    };
    let Some((session, at)) = sessions.iter().find_map(|session| match started(session) {
        Some(at) => Some((session, Some(at))),
        None if session.unreadable => Some((session, None)),
        None => None,
    }) else {
        return Seen::Unchecked(Why::NoClaudeMd);
    };
    let Some(at) = at else {
        return Seen::Unchecked(Why::Unreadable);
    };
    if at < changed {
        return Seen::Unchecked(Why::Stale);
    }
    if session.lines.iter().any(|line| line.rel == "AGENTS.md") {
        Seen::Loaded
    } else if session.unreadable {
        Seen::Unchecked(Why::Unreadable)
    } else {
        Seen::NotLoaded
    }
}

/// The records of the sessions in `dir` (`*.instructions`), newest file first, at most `limit` of them. Empty if the
/// directory cannot be read.
pub(super) fn read_sessions(dir: &Path, limit: usize) -> Vec<Session> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "instructions"))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    files
        .into_iter()
        .take(limit)
        .filter_map(|(_, path)| std::fs::read_to_string(path).ok())
        .map(|text| parse(&text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: i64, rel: &str, reason: &str) -> Line {
        Line {
            at,
            rel: rel.to_string(),
            reason: reason.to_string(),
        }
    }

    fn session(lines: Vec<Line>) -> Session {
        Session {
            lines,
            unreadable: false,
        }
    }

    // A line is read only with exactly 4 tab-separated fields and a number first; any other line that is not empty is
    // not used and sets `unreadable`. The 4th field (the importing file) is not read. An empty line sets nothing.
    #[test]
    fn parse_reads_only_the_lines_of_the_four_fields() {
        let read = parse("10\tCLAUDE.md\tsession_start\t\n11\tAGENTS.md\tinclude\tCLAUDE.md\n\n");
        assert_eq!(
            read,
            session(vec![
                line(10, "CLAUDE.md", "session_start"),
                line(11, "AGENTS.md", "include")
            ])
        );
        for text in [
            "not a record\n",
            "x\ty\tz\t\n",
            "12\tonly-two\n",
            "12\ta\tb\n",
            "12\ta\tb\tc\td\n",
        ] {
            assert_eq!(
                parse(text),
                Session {
                    lines: Vec::new(),
                    unreadable: true
                },
                "{text:?}"
            );
        }
    }

    // The two forms in which up to 2.14.1 mixed two records into one line (the same second, CLAUDE.md and AGENTS.md), and
    // the same two records on separate lines. Form X: the CLAUDE.md line, then the AGENTS.md line, then an empty line.
    // Form Y: the AGENTS.md line whose last field runs into the CLAUDE.md line, then an empty line. Neither is split back
    // into records (the lines are not used and `unreadable` is set); the separate lines are read as 2 records.
    #[test]
    fn parse_does_not_split_a_line_that_two_records_were_mixed_into() {
        let form_x = "1792588862\tCLAUDE.md\tsession_start\t1792588862\tAGENTS.md\tinclude\tCLAUDE.md\n\n";
        let form_y = "1792554023\tAGENTS.md\tinclude\tCLAUDE.md1792554023\tCLAUDE.md\tsession_start\t\n\n";
        let apart = "1792588862\tCLAUDE.md\tsession_start\t\n1792588862\tAGENTS.md\tinclude\tCLAUDE.md\n";
        for text in [form_x, form_y] {
            assert_eq!(
                parse(text),
                Session {
                    lines: Vec::new(),
                    unreadable: true
                },
                "{text:?}"
            );
        }
        assert_eq!(
            parse(apart),
            session(vec![
                line(1_792_588_862, "CLAUDE.md", "session_start"),
                line(1_792_588_862, "AGENTS.md", "include")
            ])
        );
    }

    // The 4 results. A pair on the same session: it loaded AGENTS.md (through the import) → loaded; it loaded CLAUDE.md
    // only → the import does not take effect. And the three ways in which nothing can be said.
    #[test]
    fn decide_by_the_latest_session_that_loaded_claude_md() {
        let loaded = session(vec![
            line(100, "CLAUDE.md", "session_start"),
            line(100, "AGENTS.md", "include"),
        ]);
        let only_claude = session(vec![line(100, "CLAUDE.md", "session_start")]);
        assert_eq!(decide(std::slice::from_ref(&loaded), 50), Seen::Loaded);
        assert_eq!(decide(std::slice::from_ref(&only_claude), 50), Seen::NotLoaded);
        // The newest session decides, not an older one: an older session that loaded it does not hide a newer one that
        // did not.
        assert_eq!(decide(&[only_claude.clone(), loaded.clone()], 50), Seen::NotLoaded);
        assert_eq!(decide(&[loaded.clone(), only_claude], 50), Seen::Loaded);
        assert_eq!(decide(&[], 50), Seen::Unchecked(Why::NoRecord));
        // Records exist but none loaded CLAUDE.md at its start (a nested rule file, or a lazy load). The first of those that
        // did decides; one that loaded only AGENTS.md or only other files is skipped over.
        let other = session(vec![line(100, ".claude/rules/a.md", "session_start")]);
        assert_eq!(
            decide(std::slice::from_ref(&other), 50),
            Seen::Unchecked(Why::NoClaudeMd)
        );
        assert_eq!(decide(&[other, loaded.clone()], 50), Seen::Loaded);
        // A session that started before the files were last changed says nothing of them now.
        assert_eq!(decide(&[loaded], 101), Seen::Unchecked(Why::Stale));
    }

    // A session with a line that could not be read cannot be said to have not loaded AGENTS.md (the pair is the same record
    // without the unreadable line: not loaded). A session that has the line of AGENTS.md says loaded still. A newer session
    // that has an unreadable line and no start of CLAUDE.md decides nothing, and an older one does not decide for it. An
    // older session with an unreadable line is not asked when a newer one decides.
    #[test]
    fn decide_does_not_read_an_unreadable_line_as_an_absent_one() {
        let broken = |lines: Vec<Line>| Session {
            lines,
            unreadable: true,
        };
        let loaded = session(vec![
            line(100, "CLAUDE.md", "session_start"),
            line(100, "AGENTS.md", "include"),
        ]);
        let only_claude = vec![line(100, "CLAUDE.md", "session_start")];
        assert_eq!(decide(&[session(only_claude.clone())], 50), Seen::NotLoaded);
        assert_eq!(decide(&[broken(only_claude)], 50), Seen::Unchecked(Why::Unreadable));
        let mut with_agents = loaded.lines.clone();
        with_agents.push(line(100, ".claude/rules/a.md", "include"));
        assert_eq!(decide(&[broken(with_agents)], 50), Seen::Loaded);
        let nothing_readable = broken(Vec::new());
        assert_eq!(
            decide(&[nothing_readable.clone(), loaded.clone()], 50),
            Seen::Unchecked(Why::Unreadable)
        );
        assert_eq!(
            decide(std::slice::from_ref(&nothing_readable), 50),
            Seen::Unchecked(Why::Unreadable)
        );
        assert_eq!(decide(&[loaded.clone(), nothing_readable], 50), Seen::Loaded);
        // The same record without the unreadable line, for the pair of the first.
        assert_eq!(decide(&[session(Vec::new()), loaded], 50), Seen::Loaded);
    }

    // The files of a directory are read newest first and only the `.instructions` ones; a directory that is not there gives
    // none.
    #[test]
    fn sessions_are_read_newest_file_first_and_only_the_record_files() {
        let dir = crate::tempdir::TempDir::new("c01-sessions").expect("temp directory");
        let write = |name: &str, body: &str| std::fs::write(dir.path.join(name), body).expect("write");
        write("old.instructions", "1\tCLAUDE.md\tsession_start\t\n");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        write("new.instructions", "2\tCLAUDE.md\tsession_start\t\n");
        write("a.paths", "x.rs\n");
        let sessions = read_sessions(&dir.path, 10);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].lines[0].at, 2);
        assert_eq!(read_sessions(&dir.path, 1).len(), 1);
        assert!(read_sessions(&dir.path.join("none"), 10).is_empty());
    }
}
