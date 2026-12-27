//! Reading git's output. Pure; running git belongs to `io`.
//!
//! Three things are read: `git status --porcelain -z` (local uncommitted changes), `git log --format=...` (the commits that arrived), and
//! `git diff --shortstat` (how big the change was). All three are **values to display**, never input to the decision in `crates/agents-harness/src/watch/core/plan.rs`, which is why a malformed
//! line is dropped rather than raised.

use crate::external_text;

/// The paths out of `git status --porcelain -z`. A rename yields the new side.
pub fn parse_porcelain(out: &str) -> Vec<String> {
    crate::git_status::parse_nul(out)
        .into_iter()
        .map(|entry| entry.path)
        .collect()
}

/// The separators of `git log --format=...`. **A subject can contain spaces and any punctuation**, so neither a space nor a `|` can be the delimiter; git is
/// asked to emit these control characters (`%x1f` and `%x1e`).
const FIELD_SEPARATOR: char = '\u{1f}';
const RECORD_SEPARATOR: char = '\u{1e}';

/// The `--format` passed to `git log`. Read this together with `parse_commit_log`.
pub const COMMIT_LOG_FORMAT: &str = "--format=%H%x1f%s%x1f%an%x1f%at%x1e";

/// One commit that arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub author: String,
    /// When it was committed (epoch ms).
    pub at_ms: i64,
}

/// Reads the commits, dropping any malformed record: these are for display only.
pub fn parse_commit_log(out: &str) -> Vec<Commit> {
    out.split(RECORD_SEPARATOR)
        .filter_map(|record| {
            let record = record.strip_prefix('\n').unwrap_or(record);
            let fields: Vec<&str> = record.split(FIELD_SEPARATOR).collect();
            if fields.len() < 4 || fields[0].is_empty() {
                return None;
            }
            // An unreadable time becomes 0 rather than dropping the commit.
            Some(Commit {
                sha: fields[0].to_string(),
                subject: external_text::one_line(fields[1]),
                author: external_text::one_line(fields[2]),
                at_ms: fields[3].trim().parse::<i64>().unwrap_or(0).saturating_mul(1_000),
            })
        })
        .collect()
}

/// What `git diff --shortstat` said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffStat {
    pub files: u32,
    pub insertions: u32,
    pub deletions: u32,
}

/// The number written before `<word>` in `text` (`240` before `insertions(+)`), or 0.
fn number_before(text: &str, words: &[&str]) -> u32 {
    for word in words {
        let Some(at) = text.find(word) else { continue };
        let digits: String = text[..at]
            .trim_end()
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if let Ok(number) = digits.parse() {
            return number;
        }
    }
    0
}

/// Reads ` 12 files changed, 240 insertions(+), 33 deletions(-)`. An unreadable field is 0.
pub fn parse_shortstat(out: &str) -> DiffStat {
    DiffStat {
        files: number_before(out, &[" files changed", " file changed"]),
        insertions: number_before(out, &[" insertions(+)", " insertion(+)"]),
        deletions: number_before(out, &[" deletions(-)", " deletion(-)"]),
    }
}

/// What has arrived on the remote and is not in HEAD yet, read before the merge (afterwards there is nothing left to read).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    /// The remote's commit, which is also the key for not repeating a message.
    pub sha: String,
    /// HEAD before the pull, so the report can say from where to where.
    pub from_sha: String,
    /// Commits that exist only on the remote. Zero means nothing has arrived.
    pub behind: u32,
    /// Paths that changed only on the remote.
    pub paths: Vec<String>,
    /// The incoming commits, newest first.
    pub commits: Vec<Commit>,
    pub stat: DiffStat,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_gives_the_paths_and_the_new_side_of_a_rename() {
        assert_eq!(
            parse_porcelain(" M src/main.rs\0?? notes/メモ 1.md\0"),
            ["src/main.rs", "notes/メモ 1.md"]
        );
        assert_eq!(parse_porcelain("R  lib/new.ts\0lib/old.ts\0"), ["lib/new.ts"]);
        // Failing example: a line too short to hold a status and a path is dropped.
        assert!(parse_porcelain("\0 M\0").is_empty());
    }

    fn log() -> String {
        let (fs, rs) = (FIELD_SEPARATOR, RECORD_SEPARATOR);
        format!(
            "a1b2c3d{fs}feat(api): mark a removed item (step 2){fs}Sample Author{fs}1787134995{rs}\ne4f5a6b{fs}docs: add a row to the table (step 3){fs}Sample Author{fs}1787131395{rs}\n"
        )
    }

    #[test]
    fn a_subject_with_spaces_and_brackets_is_split_by_the_control_characters() {
        let commits = parse_commit_log(&log());
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].sha, "a1b2c3d");
        assert_eq!(commits[0].subject, "feat(api): mark a removed item (step 2)");
        assert_eq!(commits[0].author, "Sample Author");
        assert_eq!(commits[0].at_ms, 1_787_134_995_000);
        assert_eq!(commits[1].sha, "e4f5a6b");
    }

    #[test]
    fn a_subject_or_an_author_carries_nothing_a_terminal_would_act_on() {
        let (fs, rs) = (FIELD_SEPARATOR, RECORD_SEPARATOR);
        let record = |subject: &str, author: &str| parse_commit_log(&format!("abc{fs}{subject}{fs}{author}{fs}1{rs}"));
        // Failing examples: ESC, CSI, OSC, BEL and C1.
        for (text, want) in [
            ("a\u{1b}b", "ab"),
            ("a\u{1b}[2Jb", "ab"),
            ("a\u{1b}]0;title\u{7}b", "ab"),
            ("a\u{7}b", "ab"),
            ("a\u{9b}31mb\u{85}", "a31mb"),
        ] {
            let commit = &record(text, text)[0];
            assert_eq!(
                (commit.subject.as_str(), commit.author.as_str()),
                (want, want),
                "{text:?}"
            );
        }
        // Passing example: Japanese and emoji stay as they are.
        let commit = &record("fix: 端末の確認 🚀", "山田 👩\u{200d}💻")[0];
        assert_eq!(commit.subject, "fix: 端末の確認 🚀");
        assert_eq!(commit.author, "山田 👩\u{200d}💻");
    }

    #[test]
    fn an_incomplete_record_is_dropped_because_these_are_for_display() {
        assert!(parse_commit_log(&format!("sha-only{RECORD_SEPARATOR}")).is_empty());
        assert!(parse_commit_log("").is_empty());
        // A record with no sha is dropped, and a record whose time cannot be read keeps its commit with a time of 0.
        let (fs, rs) = (FIELD_SEPARATOR, RECORD_SEPARATOR);
        assert!(parse_commit_log(&format!("{fs}s{fs}a{fs}1{rs}")).is_empty());
        assert_eq!(parse_commit_log(&format!("abc{fs}s{fs}a{fs}x{rs}"))[0].at_ms, 0);
    }

    #[test]
    fn shortstat_reads_the_file_count_and_the_two_totals() {
        assert_eq!(
            parse_shortstat(" 12 files changed, 240 insertions(+), 33 deletions(-)"),
            DiffStat {
                files: 12,
                insertions: 240,
                deletions: 33
            }
        );
        // The singular form and a one-sided change.
        assert_eq!(
            parse_shortstat(" 1 file changed, 2 insertions(+)"),
            DiffStat {
                files: 1,
                insertions: 2,
                deletions: 0
            }
        );
        assert_eq!(
            parse_shortstat(" 1 file changed, 1 insertion(+), 1 deletion(-)"),
            DiffStat {
                files: 1,
                insertions: 1,
                deletions: 1
            }
        );
        // Falls back to zero, which only makes the display say zero.
        assert_eq!(parse_shortstat(""), DiffStat::default());
    }
}
