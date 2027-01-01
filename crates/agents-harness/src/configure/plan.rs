//! Deciding what a new value for a key does to the settings file: write the line, remove it, or leave the file as it is.
//!
//! A value that equals what is in effect changes nothing. A key that is not written is not written with its default (the template shows
//! the default in a comment already), except the keys of `ALWAYS_WRITTEN`. A written key that is set to its default is written with that
//! value, so that the intention stays when the default changes; in a clone that declined the settings unit (`config`), where doctor's T09
//! makes a copy of the default a `defect`, its line is removed instead, which reads the same: the key is the default again.

use super::edit::{self, Change};
use super::keys::Key;
use super::value;
use crate::config::coerce::coerce_table;
use crate::config::defaults;
use crate::config::paths::dig;
use crate::config::value::Value;

/// Why the file is left as it is.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Why {
    /// The key is written with this value already.
    SameAsWritten,
    /// The key is not written and this value is its default.
    SameAsDefault,
}

/// What happens to the file.
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    Unchanged(Why),
    /// The new text, and what was done to the key's line.
    Changed {
        text: String,
        how: How,
    },
}

/// What was done to the line of the key.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum How {
    /// The written value was replaced.
    Replaced,
    /// A line was added.
    Added,
    /// The line was removed, so that the key reads as its default.
    Removed,
}

/// The typed value the settings read from `value` for `key`.
fn typed(key: &Key, value: &toml::Value) -> Value {
    let mut section = toml::Table::new();
    value::insert_path(&mut section, &key.path, value.clone());
    let (values, _) = coerce_table(&section, &defaults::defaults(key.section), key.section);
    values
        .into_iter()
        .find(|(name, _)| *name == key.name)
        .map_or_else(|| key.default.clone(), |(_, value)| value)
}

/// The value in effect for `key` in the parsed settings: what is written, or the default.
pub fn effective(table: &toml::Table, key: &Key) -> Value {
    let empty = toml::Table::new();
    let section = table.get(key.section).and_then(toml::Value::as_table).unwrap_or(&empty);
    let (values, _) = coerce_table(section, &defaults::defaults(key.section), key.section);
    values
        .into_iter()
        .find(|(name, _)| *name == key.name)
        .map_or_else(|| key.default.clone(), |(_, value)| value)
}

/// Checks the rules the settings themselves cannot state, as the launcher judges them: the numbers of Workers (`1 <= min_workers <=
/// max_workers`, as `harness start` and `harness workers` judge them), the number of cloud Workers (0 or more) and the port of `harness start --web` (1 to 65535). It looks at the
/// text that would be written.
fn accept(text: &str, key: &Key) -> Result<(), String> {
    let spec = key.spec();
    let checked = [
        "launch.min_workers",
        "launch.max_workers",
        "launch.max_cloud_workers",
        "launch.web_port",
    ];
    if !checked.contains(&spec.as_str()) {
        return Ok(());
    }
    let table: toml::Table = text.parse().map_err(|err| crate::reasons::toml_error(&err, text))?;
    let launch = table
        .get("launch")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let (values, _) = coerce_table(&launch, &defaults::defaults("launch"), "launch");
    if spec == "launch.web_port" {
        let port = crate::config::typed::int(&values, "WEB_PORT");
        return crate::start::web::port_from(port).map(|_| ());
    }
    if spec == "launch.max_cloud_workers" {
        return crate::workers::limits::cloud_limit_from(&values).map(|_| ());
    }
    crate::workers::limits::limits_from(&values).map(|_| ())
}

/// Whether the clone at `root` declined the settings unit (`config`) of the template: its seed record lists it in `declined`. The harness
/// repository never counts as declined. Doctor's T09 reads this function, so there is one decision.
pub fn declined(root: &std::path::Path) -> bool {
    if crate::config::repo_root::declares_harness(root) {
        return false;
    }
    std::fs::read_to_string(root.join(crate::delivery::template_ledger::record::RECORD))
        .ok()
        .and_then(|text| crate::delivery::template_ledger::record::parse_record(&text).ok())
        .is_some_and(|record| record.declined.iter().any(|unit| unit == "config"))
}

/// The value written for `key` in the parsed settings, if any.
pub fn written(table: &toml::Table, key: &Key) -> Option<toml::Value> {
    dig(table.get(key.section)?.as_table()?, &key.path).cloned()
}

/// What setting `key` to `new` does to `text`. Fails with the reason when the file cannot be edited in its shape. `declined` is
/// whether the clone has declined the settings unit (a value equal to the default is then not written).
pub fn plan(text: &str, key: &Key, new: &toml::Value, declined: bool) -> Result<Plan, String> {
    let table: toml::Table = text.parse().map_err(|err| crate::reasons::toml_error(&err, text))?;
    let new_typed = typed(key, new);
    let at_default = new_typed == key.default && !key.always_written();
    let drop_default = at_default && declined;
    let change = |change: Change, how: How| -> Result<Plan, String> {
        let text = edit::apply(text, key, &change)?;
        accept(&text, key)?;
        Ok(Plan::Changed { text, how })
    };
    match written(&table, key) {
        Some(old) if value::check(key, &old).is_ok() => {
            if typed(key, &old) == new_typed {
                Ok(Plan::Unchanged(Why::SameAsWritten))
            } else if drop_default {
                change(Change::Remove, How::Removed)
            } else {
                change(Change::Set(value::literal(new)), How::Replaced)
            }
        }
        // A written value the settings fall back from is replaced (or removed), whatever it was.
        Some(_) if drop_default => change(Change::Remove, How::Removed),
        Some(_) => change(Change::Set(value::literal(new)), How::Replaced),
        None if at_default => Ok(Plan::Unchanged(Why::SameAsDefault)),
        None => change(Change::Set(value::literal(new)), How::Added),
    }
}

#[cfg(test)]
mod tests;
