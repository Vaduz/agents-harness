//! The words doctor prints: the names of cells, the marks and severity words, and the separators of lists.

use crate::i18n::Lang;
use crate::{msg, msg_in};

use super::row::State;

/// The human-readable name of a cell.
pub fn cell_name(cell: &str) -> String {
    cell_name_in(crate::i18n::language::current(), cell)
}

/// `cell_name` in a given language.
pub fn cell_name_in(lang: Lang, cell: &str) -> String {
    match cell {
        "configured" => msg_in!(lang, "doctor.cell.configured", "設定"),
        "installed" => msg_in!(lang, "doctor.cell.installed", "実体"),
        "invocation" => msg_in!(lang, "doctor.cell.invocation", "動作"),
        other => other.to_string(),
    }
}

/// Joins names (with the list separator of the display language).
pub fn list<S: AsRef<str>>(items: &[S]) -> String {
    joined(items, &msg!("doctor.list_separator", "・"))
}

/// Joins remediations or problem sentences (with the list separator of the display language).
pub fn notes<S: AsRef<str>>(items: &[S]) -> String {
    joined(items, &msg!("doctor.note_separator", "。"))
}

/// Joins sentences (with the sentence separator of the display language).
pub fn sentences<S: AsRef<str>>(items: &[S]) -> String {
    joined(items, &msg!("doctor.sentence_separator", "。"))
}

fn joined<S: AsRef<str>>(items: &[S], separator: &str) -> String {
    items.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(separator)
}

/// The word that shows a severity on a line: required for 1, high for 2, medium for 3, and low for 4 (`-` for a value
/// that is not a level, which only a test row that is not in `TREE` has).
pub fn severity_word(severity: u8) -> String {
    severity_word_in(crate::i18n::language::current(), severity)
}

/// `severity_word` in a given language.
pub fn severity_word_in(lang: Lang, severity: u8) -> String {
    match severity {
        1 => msg_in!(lang, "doctor.severity.required", "必須"),
        2 => msg_in!(lang, "doctor.severity.high", "高"),
        3 => msg_in!(lang, "doctor.severity.medium", "中"),
        4 => msg_in!(lang, "doctor.severity.low", "低"),
        _ => "-".to_string(),
    }
}

/// The mark that shows a state on a line: `✓` for `implemented` and `✗` for `defect` (the same as `harness check`), `?` for
/// `partial` (the same as the one init uses for "the user chooses or looks"), `○` for `missing`, `⊘` for `disabled`, and
/// `—` for `skipped` (the same character as the stage `harness check` did not start).
pub fn state_mark(state: State) -> &'static str {
    match state {
        State::Implemented => "✓",
        State::Defect => "✗",
        State::Partial => "?",
        State::Missing => "○",
        State::Disabled => "⊘",
        State::Skipped => "—",
    }
}
