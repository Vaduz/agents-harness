//! Reading the fields of `[watch]`: a text, the rows of an array of tables, and the typed fields of one row. What the servers and the afterPull commands share.

use crate::config::{self, value::Value};
use crate::msg;

/// A trimmed text, or `fallback` when the key is missing, not a string, or blank.
pub(super) fn text(values: &[(String, Value)], key: &str, fallback: &str) -> String {
    match config::typed::get(values, key) {
        Some(Value::Str(text)) if !text.trim().is_empty() => text.trim().to_string(),
        _ => fallback.to_string(),
    }
}

/// Reads each row of the array of tables `key` with `parse`, which is given the row and what was accepted before it. A row that is not a table, or that `parse` refuses, is left out and
/// one line says why (`bad` builds it from the row's number, counted from 1, and the reason).
pub(super) fn read_rows<T>(
    values: &[(String, Value)],
    key: &str,
    mut parse: impl FnMut(&[(String, Value)], &[T]) -> Result<T, String>,
    bad: impl Fn(usize, String) -> String,
    problems: &mut Vec<String>,
) -> Vec<T> {
    let rows = match config::typed::get(values, key) {
        Some(Value::List(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut accepted = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let parsed = match row {
            Value::Table(fields) => parse(fields, &accepted),
            _ => Err(msg!("watch.tree.not_a_table", "テーブル（[[…]]）で書く")),
        };
        match parsed {
            Ok(item) => accepted.push(item),
            Err(reason) => problems.push(bad(index + 1, reason)),
        }
    }
    accepted
}

/// The keys a row of the array of tables `path` may have: the one list T02 also checks the file against (`config::audit::ROW_KEYS`), so the two cannot disagree.
fn known_keys(path: &str) -> &'static [&'static str] {
    crate::config::audit::ROW_KEYS
        .iter()
        .find(|(known, _)| *known == path)
        .map_or(&[], |(_, keys)| *keys)
}

/// Err when the row has a key the array of tables `path` does not know.
pub(super) fn reject_unknown_keys(row: &[(String, Value)], path: &str) -> Result<(), String> {
    match row.iter().find(|(name, _)| !known_keys(path).contains(&name.as_str())) {
        Some((unknown, _)) => Err(msg!("watch.tree.unknown_key", "知らないキー {key}", key = unknown)),
        None => Ok(()),
    }
}

/// One field of a row: Ok(None) when it is missing, what `read` makes of it when it is there, and Err with `mismatch` when `read` takes it for the wrong type (None).
fn field<T>(
    row: &[(String, Value)],
    key: &str,
    read: impl FnOnce(&Value) -> Option<Result<T, String>>,
    mismatch: impl FnOnce() -> String,
) -> Result<Option<T>, String> {
    match config::typed::get(row, key) {
        None => Ok(None),
        Some(value) => match read(value) {
            Some(read) => read.map(Some),
            None => Err(mismatch()),
        },
    }
}

/// A string field. Err when it is present but not a string, or blank.
pub(super) fn string_field(row: &[(String, Value)], key: &str) -> Result<Option<String>, String> {
    field(
        row,
        key,
        |value| match value {
            Value::Str(text) if text.trim().is_empty() => {
                Some(Err(msg!("watch.tree.empty_field", "{key} が空", key = key)))
            }
            Value::Str(text) => Some(Ok(text.trim().to_string())),
            _ => None,
        },
        || msg!("watch.tree.not_string", "{key} は文字列で書く", key = key),
    )
}

/// A list of strings. Err when it is present but not a list of strings.
pub(super) fn list_field(row: &[(String, Value)], key: &str) -> Result<Option<Vec<String>>, String> {
    field(
        row,
        key,
        |value| match value {
            Value::List(items) if items.iter().all(|item| matches!(item, Value::Str(_))) => {
                Some(Ok(config::typed::list_strings(value)))
            }
            _ => None,
        },
        || msg!("watch.tree.not_string_list", "{key} は文字列の並びで書く", key = key),
    )
}

/// A boolean field. Err when it is present but not true or false.
pub(super) fn bool_field(row: &[(String, Value)], key: &str) -> Result<Option<bool>, String> {
    field(
        row,
        key,
        |value| match value {
            Value::Bool(flag) => Some(Ok(*flag)),
            _ => None,
        },
        || msg!("watch.tree.not_bool", "{key} は true か false で書く", key = key),
    )
}
