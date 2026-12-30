//! Reading the settings file (`.config/agent-harness.toml`) once, and the problems found while reading.
//!
//! It is read only once (the root is decided from the cwd). When the file is missing or broken, the table is empty
//! and the reason is left in `warning()`. The hook that was called shows it to the person as a `systemMessage`. It
//! does not deny (the blocking decision does not change with whether the settings exist = the rules are not made to
//! loosen when the settings are deleted). A value of the wrong type is added to `warning()` by the readers in
//! `section` (`add_warning`). A subcommand says that the file cannot be read through `notice`.
//!
//! The file is read while the display language is being decided (the language is in it), so what is kept here is what
//! went wrong, not a sentence about it: the sentences are made when they are read out.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use super::repo_root::root;

/// The settings file (relative to the root).
pub const CONFIG_REL: &str = ".config/agent-harness.toml";

struct Loaded {
    table: toml::Table,
    /// Problems in reading.
    issue: LoadIssue,
    /// Problems added after reading (values of the wrong type, and so on).
    extra: Mutex<Extra>,
}

/// The problems added after reading: the text shown, and each problem already in it (the same problem is not added
/// twice, even when a section is read twice).
#[derive(Default)]
struct Extra {
    text: String,
    seen: Vec<String>,
}

/// Problems in reading the settings file.
enum LoadIssue {
    None,
    /// The file is missing (path).
    Missing(String),
    /// It exists but cannot be read (the error, path).
    Unreadable(std::io::Error, PathBuf),
    /// It cannot be read as TOML (path, the error, the text the error is about).
    Broken(PathBuf, toml::de::Error, String),
}

impl LoadIssue {
    /// One line for the reason it cannot be read (empty for missing and for read successfully).
    fn broken(&self) -> String {
        match self {
            LoadIssue::Unreadable(err, path) => crate::reasons::os_error(err, path),
            LoadIssue::Broken(path, err, text) => crate::msg!(
                "config.unreadable",
                "{path} を読めない（{why}）",
                path = path.display(),
                why = crate::reasons::toml_error(err, text)
            ),
            _ => String::new(),
        }
    }

    /// One line to show to a person (empty if there is no problem).
    fn warning(&self) -> String {
        match self {
            LoadIssue::None => String::new(),
            LoadIssue::Missing(path) => crate::msg!(
                "config.missing",
                "{path} が無いので、エージェントの設定は既定値を使っている（リポジトリ固有の規則は適用されない）。",
                path = path
            ),
            LoadIssue::Unreadable(..) | LoadIssue::Broken(..) => crate::msg!(
                "config.defaults_in_use",
                "{why}。エージェント設定は既定値で動いている。",
                why = self.broken()
            ),
        }
    }
}

pub(super) fn config_path() -> PathBuf {
    root().join(CONFIG_REL)
}

fn loaded() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    LOADED.get_or_init(|| {
        let path = config_path();
        let (table, issue) = match fs::read_to_string(&path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                (toml::Table::new(), LoadIssue::Missing(path.display().to_string()))
            }
            Err(err) => (toml::Table::new(), LoadIssue::Unreadable(err, path)),
            Ok(text) => match text.parse::<toml::Table>() {
                Ok(table) => (table, LoadIssue::None),
                Err(err) => (toml::Table::new(), LoadIssue::Broken(path, err, text)),
            },
        };
        Loaded {
            table,
            issue,
            extra: Mutex::new(Extra::default()),
        }
    })
}

/// The whole table as written (empty if the file is missing or broken).
pub(super) fn table() -> &'static toml::Table {
    &loaded().table
}

/// The table of that section as written. None if the section is not written or is not a table.
pub(super) fn section_table(section: &str) -> Option<&'static toml::Table> {
    table().get(section)?.as_table()
}

/// One line for the reason the file cannot be read (empty if it is missing or was read successfully).
pub(super) fn broken() -> String {
    loaded().issue.broken()
}

/// One line for when the settings could not be read or a value was of the wrong type (empty if none).
pub fn warning() -> String {
    let loaded = loaded();
    let extra = loaded.extra.lock().map_or_default(|extra| extra.text.clone());
    join_warning(loaded.issue.warning(), extra)
}

/// One line for the state of the file alone (missing or unreadable; empty if it was read successfully). Unlike `warning()`
/// it does not depend on which sections have been read so far.
pub(super) fn issue_warning() -> String {
    loaded().issue.warning()
}

/// `issue_warning()` for a file that is there and cannot be read; empty for a missing file, which is a normal state.
pub(super) fn unreadable_warning() -> String {
    match &loaded().issue {
        LoadIssue::None | LoadIssue::Missing(_) => String::new(),
        issue => issue.warning(),
    }
}

/// The separator of a list of problems (in the display language).
pub(super) fn list_separator() -> String {
    crate::msg!("config.list_separator", "・")
}

impl Extra {
    /// Adds the problems of one section: those not yet in `seen`, each once in the given order, joined by the list
    /// separator, and separated from the text so far by one space.
    fn add(&mut self, problems: &[String]) {
        let mut fresh = Vec::new();
        for problem in problems {
            if !self.seen.contains(problem) {
                self.seen.push(problem.clone());
                fresh.push(problem.as_str());
            }
        }
        if fresh.is_empty() {
            return;
        }
        let joined = fresh.join(&list_separator());
        self.text = if self.text.is_empty() {
            joined
        } else {
            format!("{} {joined}", self.text)
        };
    }
}

/// The problems of the values of every section, in the form `warning()` takes: within a section the problems are joined by
/// the list separator, between sections by a space, and a problem that appeared once is not named again.
pub(super) fn problems_warning(by_section: &[Vec<String>]) -> String {
    let mut extra = Extra::default();
    for problems in by_section {
        extra.add(problems);
    }
    extra.text
}

/// The text of the file's state followed by the text of the problems of the values, with one space between when both exist.
pub(super) fn join_warning(base: String, extra: String) -> String {
    match (base.is_empty(), extra.is_empty()) {
        (_, true) => base,
        (true, false) => extra,
        (false, false) => format!("{base} {extra}"),
    }
}

/// Adds problems to `warning()`. A problem that is already there is not added again.
pub(super) fn add_warning(problems: &[String]) {
    let Ok(mut extra) = loaded().extra.lock() else { return };
    extra.add(problems);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A problem that is already in `warning()` is not added again, even when the same section is read twice. A
    /// different problem is still added (the pair of the failing example).
    #[test]
    fn a_problem_already_in_the_warning_is_not_added_again() {
        let first = "dup.test_a の型が違う（x）".to_string();
        let second = "dup.test_b の型が違う（x）".to_string();
        add_warning(std::slice::from_ref(&first));
        add_warning(std::slice::from_ref(&first));
        add_warning(&[first.clone(), second.clone()]);
        let text = warning();
        assert_eq!(text.matches(&first).count(), 1, "{text}");
        assert_eq!(text.matches(&second).count(), 1, "{text}");
    }
}
