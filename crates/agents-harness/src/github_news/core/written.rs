//! The record of a body an agent of this machine sent to GitHub: a digest and a time, kept as the name of an empty file, and when it covers what is read back.

use crate::sha256;

/// How long before the time of a record a comment may have been made: the clocks of this machine and of GitHub differ.
pub const EARLY_MS: i64 = 5 * 60 * 1000;

/// How long after it: the guard runs before the permission prompt, which a person may answer much later.
pub const LATE_MS: i64 = 24 * 60 * 60 * 1000;

/// How long a record is kept. Longer than `LATE_MS`, for a watch that was not running: it compares the times of GitHub, not the time it reads them.
pub const KEEP_MS: i64 = 14 * 24 * 60 * 60 * 1000;

/// One record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub digest: String,
    pub at_ms: i64,
    /// What makes two records of one body at one time two files.
    pub mark: String,
}

/// The digest of a body as both sides see it: no CR, no trailing space, no blank line. None for a body with nothing in it.
pub fn digest(body: &str) -> Option<String> {
    let lines: Vec<&str> = body
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    (!lines.is_empty()).then(|| sha256::hex(lines.join("\n").as_bytes()))
}

impl Record {
    pub fn name(&self) -> String {
        format!("{}.{}.{}", self.at_ms, self.digest, self.mark)
    }

    /// The record a file name holds. None for any other file.
    pub fn of(name: &str) -> Option<Record> {
        let mut parts = name.splitn(3, '.');
        let at_ms = parts.next()?.parse().ok()?;
        let digest = parts.next()?;
        let mark = parts.next()?;
        (digest.len() == 64).then(|| Record {
            digest: digest.to_string(),
            at_ms,
            mark: mark.to_string(),
        })
    }

    /// Whether this record is the one of a body with `digest` made at `created_ms`.
    fn covers(&self, digest: &str, created_ms: i64) -> bool {
        self.digest == digest && (self.at_ms - EARLY_MS..=self.at_ms + LATE_MS).contains(&created_ms)
    }

    pub fn expired(&self, now_ms: i64) -> bool {
        now_ms - self.at_ms > KEEP_MS
    }
}

/// Takes the one record that covers a body out of `records`, the oldest first, so that one record hides one comment. None: nobody here wrote it.
pub fn take(records: &mut Vec<Record>, body: &str, created_ms: i64) -> Option<Record> {
    let digest = digest(body)?;
    let at = records
        .iter()
        .enumerate()
        .filter(|(_, record)| record.covers(&digest, created_ms))
        .min_by_key(|(_, record)| record.at_ms)
        .map(|(at, _)| at)?;
    Some(records.remove(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(body: &str, at_ms: i64, mark: &str) -> Record {
        Record {
            digest: digest(body).unwrap(),
            at_ms,
            mark: mark.to_string(),
        }
    }

    #[test]
    fn the_digest_ignores_what_github_and_a_browser_change_and_nothing_else() {
        assert_eq!(digest("a\nb\n"), digest("a  \r\n\r\nb"));
        assert_ne!(digest("a\nb"), digest("a\n b"));
        assert_eq!(digest(" \r\n\n"), None);
    }

    #[test]
    fn a_record_is_read_back_from_its_name_and_other_files_are_not_records() {
        let one = record("text", 12, "7-0");
        assert_eq!(Record::of(&one.name()), Some(one));
        assert_eq!(Record::of(".12.tmp"), None);
        assert_eq!(Record::of("12.short.7"), None);
    }

    #[test]
    fn one_record_hides_one_comment_of_the_same_text() {
        // The Organizer posts one text on the pull request and on the Issue: two commands, two records. The owner writes it once more in the browser: that one is told.
        let mut records = vec![record("Accepted.", 1_000, "a"), record("Accepted.", 2_000, "b")];
        assert_eq!(take(&mut records, "Accepted.", 1_500).map(|r| r.mark), Some("a".into()));
        assert_eq!(take(&mut records, "Accepted.", 2_500).map(|r| r.mark), Some("b".into()));
        assert_eq!(take(&mut records, "Accepted.", 3_000), None);
        // Another text is nobody's.
        let mut records = vec![record("Accepted.", 1_000, "a")];
        assert_eq!(take(&mut records, "Rejected.", 1_500), None);
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn a_record_covers_a_comment_made_up_to_a_day_after_it_and_a_little_before() {
        let at = 10 * LATE_MS;
        let hit = |created| take(&mut vec![record("x", at, "a")], "x", created).is_some();
        assert!(hit(at - EARLY_MS) && hit(at) && hit(at + LATE_MS));
        assert!(!hit(at - EARLY_MS - 1) && !hit(at + LATE_MS + 1));
        assert!(!record("x", at, "a").expired(at + KEEP_MS));
        assert!(record("x", at, "a").expired(at + KEEP_MS + 1));
    }
}
