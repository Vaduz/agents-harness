//! The bridge to serde_json values: reading in the range `json.loads` accepts into a serde_json value (`loads_value`), and the conversions between a
//! serde_json value and `Json`. A hook's stdin payload and doctor's wiring are read through `loads_value`.
//!
//! - For hook input and doctor wiring, `loads_value` reads the range that Python's `json.loads` accepts and turns it into a serde_json value
//!   (serde_json alone cannot read an unpaired surrogate, NaN, Infinity, a number outside the f64 range, or nesting deeper than 128 → docs/decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す).

use super::dump::float_repr;
use super::error::LoadError;
use super::load::loads;
use super::value::Json;

/// From a serde_json value (keys are in serde_json's order. Use only where reordering is acceptable). A non-integer number becomes a string.
impl From<&serde_json::Value> for Json {
    fn from(value: &serde_json::Value) -> Json {
        match value {
            serde_json::Value::Null => Json::Null,
            serde_json::Value::Bool(flag) => Json::Bool(*flag),
            serde_json::Value::Number(number) => {
                number.as_i64().map_or_else(|| Json::Str(number.to_string()), Json::Int)
            }
            serde_json::Value::String(text) => Json::Str(text.clone()),
            serde_json::Value::Array(items) => Json::Array(items.iter().map(Json::from).collect()),
            serde_json::Value::Object(map) => Json::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), Json::from(value)))
                    .collect(),
            ),
        }
    }
}

/// A serde_json value read in the range that `json.loads(text)` accepts (a hook's stdin payload and doctor's wiring; → docs/decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す).
/// If serde_json can read it, that value; if not, it is re-read with `loads` and converted (ordinary input goes only through the serde_json path).
/// If `loads` cannot read it, the `loads` error (the same message and position as Python's JSONDecodeError).
pub fn loads_value(text: &str) -> Result<serde_json::Value, LoadError> {
    match serde_json::from_str(text) {
        Ok(value) => Ok(value),
        Err(_) => loads(text).map(|value| to_value(&value)),
    }
}

/// Turns a value of `loads` into a serde_json value. Numbers become the same value as when serde_json reads them itself (only `-0` is the integer
/// 0, as in Python. serde_json makes it the floating-point -0.0. Both are false and not strings, so hook decisions do not change), and numbers serde_json cannot hold (NaN,
/// Infinity, -Infinity, outside the f64 range) become strings in Python's notation. If they became null, a value that is truthy in Python would become falsy (a payload whose `tool_name` is NaN
/// must be passed as a non-Bash tool, but with null it would be judged as Bash).
fn to_value(value: &Json) -> serde_json::Value {
    use serde_json::{Number, Value};
    match value {
        Json::Null => Value::Null,
        Json::Bool(flag) => Value::Bool(*flag),
        Json::Int(number) => Value::from(*number),
        // serde_json holds integers outside u64 as f64.
        Json::BigInt(text) => text
            .parse::<u64>()
            .ok()
            .map(Value::from)
            .or_else(|| text.parse().ok().and_then(Number::from_f64).map(Value::Number))
            .unwrap_or_else(|| Value::String(text.clone())),
        Json::Float(number) => {
            Number::from_f64(*number).map_or_else(|| Value::String(float_repr(*number)), Value::Number)
        }
        Json::Str(text) => Value::String(text.clone()),
        Json::Array(items) => Value::Array(items.iter().map(to_value).collect()),
        Json::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(key, item)| (key.clone(), to_value(item)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pyjson::load::MAX_DEPTH;

    // Reads forms serde_json cannot read, in the same range as Python's json.loads.
    #[test]
    fn loads_value_reads_what_python_reads() {
        use serde_json::json;
        // A form serde_json can read is serde_json's value itself.
        let plain = "{\"tool_name\": \"Bash\", \"n\": [1, -2, 1.5, 18446744073709551616, {\"b\": null}]}";
        assert_eq!(
            loads_value(plain),
            Ok(serde_json::from_str::<serde_json::Value>(plain).unwrap())
        );
        // An unpaired surrogate is U+FFFD. A paired surrogate is that character.
        assert_eq!(
            loads_value("{\"a\": \"x\\ud800\", \"b\": \"\\udc00\", \"c\": \"\\ud83d\\ude00\"}"),
            Ok(json!({"a": "x\u{fffd}", "b": "\u{fffd}", "c": "\u{1f600}"}))
        );
        // A number serde_json cannot hold is a string in Python's notation.
        let huge = format!("1{}", "0".repeat(400));
        assert_eq!(
            loads_value(&format!("[NaN, Infinity, -Infinity, 1e400, -1e400, {huge}]")),
            Ok(json!(["NaN", "Infinity", "-Infinity", "Infinity", "-Infinity", huge]))
        );
        // A number it can hold is the same value as when serde_json reads it itself (unchanged on the re-read path too).
        let numbers = "[0, 3, -9223372036854775808, 18446744073709551615, 18446744073709551616, \
                       -9223372036854775809, 1.5, -0.0, 1e300, 2.5e-7, 123456789012345678901234567890]";
        let want: serde_json::Value = serde_json::from_str(numbers).unwrap();
        assert_eq!(to_value(&loads(numbers).unwrap()), want);
        let mixed = format!("[NaN, {}]", &numbers[1..numbers.len() - 1]);
        let mut with_nan = want.as_array().unwrap().clone();
        with_nan.insert(0, json!("NaN"));
        assert_eq!(loads_value(&mixed), Ok(serde_json::Value::Array(with_nan)));
        // Even beyond serde_json's depth limit (128), it reads up to `MAX_DEPTH`.
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert!(serde_json::from_str::<serde_json::Value>(&deep).is_err());
        assert!(loads_value(&deep).is_ok());
        // What cannot be read is a Python error (empty, trailing data, BOM, depth limit).
        assert_eq!(loads_value("").unwrap_err().msg, "Expecting value");
        assert_eq!(loads_value("{} x").unwrap_err().msg, "Extra data");
        assert_eq!(
            loads_value("\u{feff}{}").unwrap_err().msg,
            "Unexpected UTF-8 BOM (decode using utf-8-sig)"
        );
        let too_deep = format!("[NaN, {}{}]", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
        assert!(loads_value(&too_deep).is_err());
    }
}
