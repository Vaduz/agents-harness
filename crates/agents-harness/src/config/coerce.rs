//! Returning values read from TOML to the type of the default.
//!
//! A key that is not written takes its default (`defaults`), and a value of the wrong type falls back to the default
//! and is reported as a problem (one broken line does not stop a hook).

use std::collections::BTreeSet;

use super::defaults::{self, Defaults};
use super::paths::{TRISTATE_PATHS, dig, paths_for};
use super::value::Value;

/// Returns a value read from TOML to the same type as the default (the failure messages are in the form of
/// Python's errors, such as `'int' object is not iterable`).
fn coerce(value: &toml::Value, default: &Value) -> Result<Value, String> {
    let not_iterable = |value: &toml::Value| {
        let kind = match value {
            toml::Value::Integer(_) => "int",
            toml::Value::Float(_) => "float",
            toml::Value::Boolean(_) => "bool",
            _ => "datetime.datetime",
        };
        format!("'{kind}' object is not iterable")
    };
    // A string is expanded per character, a table per key, and an array per element (how Python's tuple() and
    // frozenset() accept them).
    let items = |value: &toml::Value| -> Result<Vec<Value>, String> {
        match value {
            toml::Value::Array(items) => Ok(items.iter().map(Value::from_toml).collect()),
            toml::Value::String(text) => Ok(text.chars().map(|ch| Value::Str(ch.to_string())).collect()),
            toml::Value::Table(table) => Ok(table.keys().map(|key| Value::Str(key.clone())).collect()),
            other => Err(not_iterable(other)),
        }
    };
    match default {
        Value::Set(_) => {
            let items = items(value)?;
            let mut set = BTreeSet::new();
            for item in items {
                match item {
                    Value::Str(text) => {
                        set.insert(text);
                    }
                    other => return Err(format!("unhashable type: '{}'", other.python_type())),
                }
            }
            Ok(Value::Set(set))
        }
        Value::List(_) => Ok(Value::List(items(value)?)),
        Value::Table(_) if value.is_table() => Ok(Value::from_toml(value)),
        Value::Table(_) => Err(crate::msg!("config.write_table", "表（table）で書く")),
        Value::Bool(_) => value
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| crate::msg!("config.write_bool", "bool で書く")),
        Value::Str(_) => value
            .as_str()
            .map(|text| Value::Str(text.to_string()))
            .ok_or_else(|| crate::msg!("config.write_str", "str で書く")),
        Value::Float(_) => value
            .as_float()
            .map(Value::Float)
            .ok_or_else(|| crate::msg!("config.write_float", "float で書く")),
        Value::Int(_) => value
            .as_integer()
            .map(Value::Int)
            .ok_or_else(|| crate::msg!("config.write_int", "整数で書く")),
    }
}

/// Reduces one table to values keyed by name (the type follows the default). Returns (values, list of problems).
pub fn coerce_table(table: &toml::Table, defaults: &Defaults, section: &str) -> (Vec<(String, Value)>, Vec<String>) {
    let mut out: Vec<(String, Value)> = defaults
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect();
    let mut problems = Vec::new();
    for (path, name) in paths_for(section, defaults) {
        let (Some(slot), Some(default)) = (
            out.iter_mut().find(|(key, _)| *key == name),
            defaults::find(defaults, &name),
        ) else {
            problems.push(crate::msg!(
                "config.unmapped",
                "{key} は defaults に無い（対応表の誤り）",
                key = format!("{section}.{path}")
            ));
            continue;
        };
        let Some(raw) = dig(table, &path) else { continue };
        if TRISTATE_PATHS.contains(&format!("{section}.{path}").as_str()) {
            let text = match raw {
                toml::Value::Boolean(flag) => Some(if *flag { "true" } else { "false" }.to_string()),
                toml::Value::String(text) => Some(text.to_lowercase()),
                _ => None,
            };
            match text {
                Some(text) if ["true", "false", "auto"].contains(&text.as_str()) => slot.1 = Value::Str(text),
                Some(_) => problems.push(crate::msg!(
                    "config.tristate",
                    "{key} は true / false / \"auto\" のどれか",
                    key = format!("{section}.{path}")
                )),
                None => slot.1 = default.clone(),
            }
            continue;
        }
        match coerce(raw, default) {
            Ok(value) => slot.1 = value,
            Err(why) => problems.push(crate::msg!(
                "config.wrong_type",
                "{key} の型が違う（{why}）",
                key = format!("{section}.{path}"),
                why = why
            )),
        }
    }
    (out, problems)
}

#[cfg(test)]
mod tests {
    use super::super::typed::get;
    use super::*;

    fn parse(text: &str) -> toml::Value {
        toml::from_str::<toml::Table>(&format!("x = {text}")).unwrap()["x"].clone()
    }

    /// A table is held in the written order (toml's preserve_order). Checked
    /// with 2 inputs whose written order differs.
    #[test]
    fn tables_keep_the_written_order() {
        for (text, want) in [
            ("{ z = 1, m = 2, a = 3 }", ["z", "m", "a"]),
            ("{ a = 3, m = 2, z = 1 }", ["a", "m", "z"]),
        ] {
            let Ok(Value::Table(entries)) = coerce(&parse(text), &Value::empty_table()) else {
                panic!("cannot be read as a table: {text}");
            };
            let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
            assert_eq!(keys, want, "{text}");
        }
    }

    #[test]
    fn coerce_follows_the_default_type() {
        assert_eq!(
            coerce(&parse("[\"a\", \"b\"]"), &Value::List(vec![])),
            Ok(Value::strs(&["a", "b"]))
        );
        assert_eq!(
            coerce(&parse("\"ab\""), &Value::List(vec![])),
            Ok(Value::strs(&["a", "b"]))
        );
        assert_eq!(
            coerce(&parse("[\"b\", \"a\", \"b\"]"), &Value::empty_set()),
            Ok(Value::Set(
                ["a", "b"].iter().map(std::string::ToString::to_string).collect()
            ))
        );
        assert_eq!(
            coerce(&parse("3"), &Value::List(vec![])),
            Err("'int' object is not iterable".to_string())
        );
        assert_eq!(coerce(&parse("true"), &Value::Int(0)), Err("整数で書く".to_string()));
        assert_eq!(coerce(&parse("1"), &Value::Bool(true)), Err("bool で書く".to_string()));
        assert_eq!(coerce(&parse("1"), &Value::str("")), Err("str で書く".to_string()));
        assert_eq!(
            coerce(&parse("\"x\""), &Value::empty_table()),
            Err("表（table）で書く".to_string())
        );
    }

    #[test]
    fn tristate_and_problems() {
        let table: toml::Table = toml::from_str("enabled = true\nrunner = 3\n").unwrap();
        let (out, problems) = coerce_table(&table, &defaults::defaults("node"), "node");
        assert_eq!(get(&out, "ENABLED"), Some(&Value::str("true")));
        assert_eq!(problems, vec!["node.runner の型が違う（str で書く）".to_string()]);
        let bad: toml::Table = toml::from_str("enabled = \"maybe\"\n").unwrap();
        let (out, problems) = coerce_table(&bad, &defaults::defaults("node"), "node");
        assert_eq!(get(&out, "ENABLED"), Some(&Value::str("auto")));
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn nested_paths_read_inner_tables() {
        let table: toml::Table = toml::from_str("[pre_commit]\nsteps = [\"x\"]\n").unwrap();
        let (out, problems) = coerce_table(&table, &defaults::defaults("git"), "git");
        assert!(problems.is_empty());
        assert_eq!(get(&out, "PRE_COMMIT_STEPS"), Some(&Value::strs(&["x"])));
    }
}
