//! The words for the copy: one line per name and the reason a name is not copied (→ docs/decisions/restart.md#worker-の-clone-へ-organizer-の追跡しない設定のファイルを写す).
//!
//! A line carries the clone, the name, and the outcome. A reason is a fixed sentence, and an I/O error is only its kind, so no line can carry a value from a file.

use std::io::Write;
use std::path::Path;

use super::{Entry, Outcome, Why, sync};
use crate::msg;

fn why_text(why: &Why) -> String {
    match why {
        Why::BadName => msg!("workers.copy_why_name", "名前が空か、絶対パスか、`..` や `.` を含む"),
        Why::SourceLink => msg!(
            "workers.copy_why_source_link",
            "写し元か、その上のディレクトリが symlink"
        ),
        Why::SourceKind => msg!("workers.copy_why_source_kind", "写し元が通常のファイルでない"),
        Why::DestBlocked => msg!(
            "workers.copy_why_dest_blocked",
            "写し先か、その上のディレクトリが symlink か、ファイルを置けない種類"
        ),
        Why::NotIgnored => msg!(
            "workers.copy_why_not_ignored",
            "写し先がその clone で git に無視されていない（commit に混ざる）"
        ),
        Why::CheckFailed => msg!("workers.copy_why_check_failed", "git check-ignore が答えられなかった"),
        Why::Io(kind) => msg!("workers.copy_why_io", "読み書きに失敗した（{kind}）", kind = kind),
    }
}

/// The line for one entry, or None when nothing is said. `writing` selects the past tense of a real run or the plan of `--check`.
pub fn line(clone: &Path, entry: &Entry, writing: bool) -> Option<String> {
    let (name, clone) = (&entry.name, clone.display());
    let text = match (&entry.outcome, writing) {
        (Outcome::NoSource, _) => return None,
        (Outcome::Pending, _) => msg!(
            "workers.copy_pending",
            "{clone} へ {name} を写す。写し先の判定は clone を用意した後",
            clone = clone,
            name = name
        ),
        (Outcome::Copy, true) => msg!(
            "workers.copy_done",
            "{clone} へ {name} を写した",
            clone = clone,
            name = name
        ),
        (Outcome::Copy, false) => msg!(
            "workers.copy_plan",
            "{clone} へ {name} を写す",
            clone = clone,
            name = name
        ),
        (Outcome::Overwrite, true) => msg!(
            "workers.copy_overwritten",
            "{clone} の {name} を上書きした（中身か権限が違った）",
            clone = clone,
            name = name
        ),
        (Outcome::Overwrite, false) => msg!(
            "workers.copy_overwrite_plan",
            "{clone} の {name} を上書きする（中身か権限が違う）",
            clone = clone,
            name = name
        ),
        (Outcome::Same, true) => msg!(
            "workers.copy_same",
            "{clone} の {name} は同じなので触らなかった",
            clone = clone,
            name = name
        ),
        (Outcome::Same, false) => msg!(
            "workers.copy_same_plan",
            "{clone} の {name} は同じなので触らない",
            clone = clone,
            name = name
        ),
        (Outcome::Skip(why), true) => msg!(
            "workers.copy_skipped",
            "{clone} へ {name} を写さなかった: {why}",
            clone = clone,
            name = name,
            why = why_text(why)
        ),
        (Outcome::Skip(why), false) => msg!(
            "workers.copy_skip_plan",
            "{clone} へ {name} を写さない: {why}",
            clone = clone,
            name = name,
            why = why_text(why)
        ),
    };
    Some(text)
}

/// Copies (or, with `writing` false, only plans) the names into the clone and prints one line per name that has a source. Returns the entries.
pub fn carry(org: &Path, clone: &Path, files: &[String], writing: bool) -> Vec<Entry> {
    let entries = sync(org, clone, files, writing);
    for entry in &entries {
        if let Some(text) = line(clone, entry, writing) {
            println!("{text}");
        }
    }
    let _ = std::io::stdout().flush();
    entries
}
