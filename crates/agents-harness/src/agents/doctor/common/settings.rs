//! The configuration values an item reads, and the section of the configuration file it writes in evidence.

use crate::config::{self, value::Value};
use crate::msg;
use crate::pyjson::value::Json as J;

/// The `configPath` of an item's evidence: the section of the configuration file that the item reads.
pub fn config_section(section: &str) -> String {
    msg!(
        "doctor.config_section",
        "{path} の [{section}]",
        path = config::load::CONFIG_REL,
        section = section
    )
}

/// The reason of a `disabled` item that reads `[docs]`: `[docs] enabled = false`.
pub fn docs_disabled_reason() -> String {
    msg!("doctor.docs_disabled", "[docs] enabled = false（設定で無効）")
}

/// Turns configuration values into the form of evidence (a table is in the order read).
pub fn value_json(value: &crate::config::value::Value) -> J {
    use crate::config::value::Value;
    match value {
        Value::Str(text) => J::Str(text.clone()),
        Value::Bool(flag) => J::Bool(*flag),
        Value::Int(number) => J::Int(*number),
        Value::Float(number) => J::Str(number.to_string()),
        Value::List(items) => J::Array(items.iter().map(value_json).collect()),
        Value::Set(items) => J::Array(items.iter().map(|item| J::Str(item.clone())).collect()),
        Value::Table(pairs) => J::Object(
            pairs
                .iter()
                .map(|(key, value)| (key.clone(), value_json(value)))
                .collect(),
        ),
    }
}

/// The configuration values of `[docs]`.
pub fn docs_settings() -> Vec<(String, crate::config::value::Value)> {
    config::section::values("docs", &config::defaults::defaults("docs"))
}

/// A value in a section of the settings.
pub fn section(name: &str) -> Vec<(String, Value)> {
    config::section::values(name, &config::defaults::defaults(name))
}
