//! Reading the values of one section from the settings that were read.
//!
//! The source of truth for the list of keys and the values when not written is `defaults`.

use super::coerce::coerce_table;
use super::defaults::Defaults;
use super::load::{add_warning, broken, list_separator, section_table};
use super::value::Value;

/// The values of that section as written, reduced to the type of `defaults`. Returns (values, list of problems).
fn coerce_section(section: &str, defaults: &Defaults) -> (Vec<(String, Value)>, Vec<String>) {
    let empty = toml::Table::new();
    coerce_table(section_table(section).unwrap_or(&empty), defaults, section)
}

/// The values of that section (name → value). A key that is not written takes its default. A value of the wrong type
/// falls back to the default and is added to `warning()`.
pub fn values(section: &str, defaults: &Defaults) -> Vec<(String, Value)> {
    let (out, problems) = coerce_section(section, defaults);
    add_warning(&problems);
    out
}

/// Reads the values of that section without falling back to defaults. When the settings file exists but cannot be read,
/// or that section has a value of the wrong type, the reason is returned as Err. This is so that a tool that chooses
/// behavior by a setting value (`restart --closed`) does not silently read a broken line as the
/// default. Something that keeps running without stopping, such as a hook, uses `values`.
pub fn values_strict(section: &str, defaults: &Defaults) -> Result<Vec<(String, Value)>, String> {
    let broken = broken();
    if !broken.is_empty() {
        return Err(broken);
    }
    let (out, problems) = coerce_section(section, defaults);
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems.join(&list_separator()))
    }
}

/// Whether that section is written even once in the repository's TOML.
pub fn section_written(section: &str) -> bool {
    section_table(section).is_some_and(|table| !table.is_empty())
}

/// If one key of a section (a section without nesting) is written in the repository's TOML, its value (regardless of
/// type). None if not written. Used by what divides its behavior by "whether it was written" without falling back to
/// defaults (deciding the language; `crates/agents-harness/src/i18n/language.rs`).
pub fn written_value(section: &str, key: &str) -> Option<toml::Value> {
    section_table(section)?.get(key).cloned()
}
