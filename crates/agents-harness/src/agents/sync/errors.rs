//! The string forms of TOML values that sync compares and records (Python's `str()` and `repr()` of a value).
//!
//! The reasons a file cannot be read are in `crate::reasons`, not here.

use crate::pytext;

/// Python's `str()` of a TOML value (used when turning an item of `delivered` in the record into a string).
pub fn toml_str(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        other => toml_repr(other),
    }
}

/// Python's `repr()` of a TOML value (the form inside nested arrays and tables).
///
/// A string (and a table key) goes through `pytext::py_repr_str`, the one place of Python's `repr` of a string. A float
/// keeps its own branch: `pyjson::dump::float_repr` is the JSON spelling (`NaN`, `Infinity`), not `repr`.
fn toml_repr(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => pytext::py_repr_str(text),
        toml::Value::Integer(number) => number.to_string(),
        toml::Value::Float(number) => format!("{number:?}"),
        toml::Value::Boolean(flag) => if *flag { "True" } else { "False" }.to_string(),
        toml::Value::Datetime(when) => when.to_string(),
        toml::Value::Array(items) => format!("[{}]", items.iter().map(toml_repr).collect::<Vec<_>>().join(", ")),
        toml::Value::Table(table) => format!(
            "{{{}}}",
            table
                .iter()
                .map(|(key, value)| format!("{}: {}", toml_repr(&toml::Value::String(key.clone())), toml_repr(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_values_read_like_python_str() {
        let table: toml::Table = "a = [\"x\", 1, true, 1.5, [\"y\"]]".parse().unwrap();
        let items: Vec<String> = table["a"].as_array().unwrap().iter().map(toml_str).collect();
        assert_eq!(items, vec!["x", "1", "True", "1.5", "['y']"]);
    }

    // Failing example: before, a string nested in an array kept a backslash (with `'` and no `"`), a newline, a tab and an
    // unprintable character as they were; now they are escaped as Python's `repr` does. Passing example: floats keep
    // Rust's spelling (`1e16`, `inf`), not the JSON one.
    #[test]
    fn nested_strings_are_escaped_as_python_repr_and_floats_keep_their_branch() {
        let table: toml::Table = "a = [[\"a\\\\b'\", \"x\\ny\\tz\", \"\\u0001\"], [1e16, inf, nan]]"
            .parse()
            .unwrap();
        let items: Vec<String> = table["a"].as_array().unwrap().iter().map(toml_str).collect();
        assert_eq!(items[0], "[\"a\\\\b'\", 'x\\ny\\tz', '\\x01']");
        assert_eq!(items[1], "[1e16, inf, NaN]");
    }
}
