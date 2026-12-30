//! The record of why a commit could not be made (inside the git-dir), and the notice from the previous session.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use super::touched::changed;
use super::{GIT_TIMEOUT, staged_steps};
use crate::i18n::Lang;
use crate::{msg, process};

/// The record of why the commit could not be made (inside the git-dir; looked up with `git rev-parse --git-path`;
/// → docs/decisions/sync.md#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する).
const RECORD: &str = "agents-harness-auto-update.log";
/// The names of the record's fields. They are a format, so they do not change with the language (so that records
/// written by sessions with a different configured language can also be read).
const RECORD_AT: &str = "時刻:";
const RECORD_STEP: &str = "バージョンアップ:";
const RECORD_REASON: &str = "理由:";
/// The field that says the upgrade was put back (written only then; a record without it is an old record, or one whose revert
/// failed, and its files are still staged).
const RECORD_REVERTED: &str = "戻した:";
const REVERTED_YES: &str = "はい";
const RECORD_PATHS: &str = "パス:";
const RECORD_OUTPUT: &str = "出力:";

/// The path of the record of why the commit could not be made (for display from the root of the clone, and for reading
/// and writing). None if it cannot be looked up.
pub(super) fn record_path(root: &Path) -> Option<(String, PathBuf)> {
    let done =
        process::git::git_in(root, &["rev-parse", "--git-path", RECORD], GIT_TIMEOUT).filter(process::Done::success)?;
    let shown = done.stdout.trim().to_string();
    let path = PathBuf::from(&shown);
    Some((shown, if path.is_absolute() { path } else { root.join(path) }))
}

/// The fields of the record of a commit that could not be made. The full text of git's output
/// follows them in the record.
pub(super) struct Record {
    pub(super) at: String,
    pub(super) step: String,
    pub(super) reason: String,
    pub(super) paths: Vec<String>,
    /// The upgrade was put back, so the paths are clean (→ `reverted_for`).
    pub(super) reverted: bool,
}

/// The content of the record. The header note is rendered in the language of the text that stays in the repository
/// (`lang`); the names of the fields do not change with the language.
fn record_text(record: &Record, output: &str, lang: Lang) -> String {
    let header = crate::msg_in!(
        lang,
        "sync.auto_record_header",
        "ハーネスの自動のバージョンアップが commit できずに終わった記録。書くのは、セッションの開始時の自動のバージョンアップ。\n「戻した」の行が無ければ、次のセッションの開始時に、下のパスが clean になっていれば削除する。行があれば（バージョンアップを戻した）、同じバージョンをもう一度試さないために、commit できるまで残す。"
    );
    let mut text = String::new();
    for line in header.lines() {
        let _ = writeln!(text, "# {line}");
    }
    let _ = write!(
        text,
        "{RECORD_AT} {}\n{RECORD_STEP} {}\n{RECORD_REASON} {}\n",
        record.at, record.step, record.reason
    );
    if record.reverted {
        let _ = writeln!(text, "{RECORD_REVERTED} {REVERTED_YES}");
    }
    let _ = writeln!(text, "{RECORD_PATHS}");
    for path in &record.paths {
        let _ = writeln!(text, "  {path}");
    }
    let _ = writeln!(text, "{RECORD_OUTPUT}");
    text.push_str(output);
    if !output.is_empty() && !output.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// Write the record into the git-dir (overwriting; only the last one is kept). Returns the path of the record from the
/// root of the clone (for display). None if it cannot be written.
pub(super) fn write_record(root: &Path, record: &Record, output: &str, lang: Lang) -> Option<String> {
    let (shown, path) = record_path(root)?;
    let text = record_text(record, output, lang);
    fs::write(path, text).ok().map(|()| shown)
}

/// Read the fields of the record. A field that cannot be read stays empty (if the path is empty, the caller deletes the
/// record). It does not depend on the language of the header note.
fn parse_record(text: &str) -> Record {
    let mut record = Record {
        at: String::new(),
        step: String::new(),
        reason: String::new(),
        paths: Vec::new(),
        reverted: false,
    };
    let value_of = |line: &str, name: &str| {
        line.strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(' '))
            .map(str::to_string)
    };
    let mut in_paths = false;
    for line in text.lines() {
        if line == RECORD_OUTPUT {
            break;
        }
        if in_paths && let Some(path) = line.strip_prefix("  ") {
            record.paths.push(path.to_string());
            continue;
        }
        in_paths = line == RECORD_PATHS;
        if let Some(value) = value_of(line, RECORD_AT) {
            record.at = value;
        } else if let Some(value) = value_of(line, RECORD_STEP) {
            record.step = value;
        } else if let Some(value) = value_of(line, RECORD_REASON) {
            record.reason = value;
        } else if let Some(value) = value_of(line, RECORD_REVERTED) {
            record.reverted = value == REVERTED_YES;
        }
    }
    record
}

/// If the automatic upgrade of the previous session ended without being able to commit, its notice. Even if a record
/// exists, when none of the paths listed in it has changes (for example after a manual commit), delete the record and
/// return None.
pub(super) fn pending(root: &Path) -> Option<String> {
    let (shown, path) = record_path(root)?;
    let text = fs::read_to_string(&path).ok()?;
    let record = parse_record(&text);
    // A record of an upgrade that was put back has clean paths by design: it is not stale, and `reverted_for` reads it.
    if record.reverted {
        return None;
    }
    if changed(root, &record.paths).is_empty() {
        let _ = fs::remove_file(&path);
        return None;
    }
    Some(msg!(
        "sync.auto.pending",
        "前のセッションの自動のバージョンアップ（{step}。{at}）が commit できずに終わっている（{reason}）。{steps}。次に、ステージしたファイルを git diff --cached で確認してから commit する（git add と commit は単独のコマンドで実行する。理由の全文は {shown}）",
        step = record.step,
        at = record.at,
        reason = record.reason,
        steps = staged_steps(),
        shown = shown
    ))
}

/// The record of an upgrade that was put back, when it is for `step` (`<fixed> → <latest>`: the same version from the same pin).
/// With it, the session does not try the same upgrade again, and tells it. A record for another step (a newer Release, or another pin) is
/// not returned, and stays until the next failure overwrites it or a commit deletes it. Returns the record and its place (for display).
pub(super) fn reverted_for(root: &Path, step: &str) -> Option<(Record, String)> {
    let (shown, path) = record_path(root)?;
    let record = parse_record(&fs::read_to_string(path).ok()?);
    (record.reverted && record.step == step).then_some((record, shown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin;

    #[test]
    fn record_fields_do_not_follow_the_language() {
        // Only the header note of the record changes with the repository's language, and the names of the fields do not
        // change. A record written in either language is read into the same fields.
        let record = Record {
            at: "2026-10-04 12:00:00".to_string(),
            step: "v0.0.1 → v0.0.2".to_string(),
            reason: "commit できなかった（検査が落ちた）".to_string(),
            paths: vec![pin::CONF_D.to_string(), "x.txt".to_string()],
            reverted: false,
        };
        let fields = format!(
            "時刻: 2026-10-04 12:00:00\nバージョンアップ: v0.0.1 → v0.0.2\n理由: commit できなかった（検査が落ちた）\n\
             パス:\n  {}\n  x.txt\n出力:\n落ちた\n",
            pin::CONF_D
        );
        let ja = record_text(&record, "落ちた", Lang::Ja);
        let en = record_text(&record, "落ちた", Lang::En);
        assert_eq!(
            ja,
            format!(
                "# ハーネスの自動のバージョンアップが commit できずに終わった記録。書くのは、セッションの開始時の自動のバージョンアップ。\n# 「戻した」の行が無ければ、次のセッションの開始時に、下のパスが clean になっていれば削除する。行があれば（バージョンアップを戻した）、同じバージョンをもう一度試さないために、commit できるまで残す。\n{fields}"
            )
        );
        assert!(
            en.starts_with("# Record of an automatic harness update that ended without a commit")
                && en.ends_with(&fields),
            "{en}"
        );
        assert_ne!(ja, en);
        for text in [&ja, &en] {
            let read = parse_record(text);
            assert_eq!(
                (read.at, read.step, read.reason, read.paths),
                (
                    record.at.clone(),
                    record.step.clone(),
                    record.reason.clone(),
                    record.paths.clone()
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn record_step_is_read_only_under_the_current_field_name() {
        // Falls: a line under a name other than `バージョンアップ:` (`上げ:`) is not read as the step, so the step stays empty.
        // Does not fall: a record under `バージョンアップ:` reads the step, and a line inside the output is not read.
        for (name, step) in [("上げ:", ""), ("バージョンアップ:", "v0.0.1 → v0.0.2")] {
            let text = format!(
                "時刻: 2026-10-04 12:00:00\n{name} v0.0.1 → v0.0.2\n理由: commit できなかった（検査が落ちた）\n\
                 パス:\n  x.txt\n出力:\nバージョンアップ: 出力の中の行は読まない\n"
            );
            let read = parse_record(&text);
            assert_eq!(read.step, step, "{name}");
            assert_eq!(
                (read.at, read.reason, read.paths),
                (
                    "2026-10-04 12:00:00".to_string(),
                    "commit できなかった（検査が落ちた）".to_string(),
                    vec!["x.txt".to_string()]
                ),
                "{name}"
            );
        }
    }
}
