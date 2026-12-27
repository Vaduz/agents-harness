//! Turning an array of TOML or JSON into a list of strings. Placed outside doctor so that delivery, doc, and devtools can
//! call it without depending on doctor.
//!
//! - `toml_text`, `toml_strings`: a TOML array whose non-string items are kept as their TOML text.
//! - `toml_strings_only`, `json_strings_only`: a TOML or JSON array whose non-string items are dropped.

/// A TOML value as a string: a string as it is, anything else as its TOML text (`to_string`).
fn toml_text(value: &toml::Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// An array of TOML as a list of strings. An item that is not a string is kept as its TOML text (`toml_text`), so the
/// count of items does not change. A missing value or a value that is not an array is an empty list.
pub fn toml_strings(value: Option<&toml::Value>) -> Vec<String> {
    value
        .and_then(toml::Value::as_array)
        .map_or_default(|items| items.iter().map(toml_text).collect())
}

/// An array of TOML as a list of strings, dropping the items that are not strings. A missing value or a value that is
/// not an array is an empty list.
pub fn toml_strings_only(value: Option<&toml::Value>) -> Vec<String> {
    value
        .and_then(toml::Value::as_array)
        .map_or_default(|items| only_strings(items, toml::Value::as_str))
}

/// An array of JSON as a list of strings, dropping the items that are not strings. A missing value or a value that is
/// not an array is an empty list.
pub fn json_strings_only(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(serde_json::Value::as_array)
        .map_or_default(|items| only_strings(items, serde_json::Value::as_str))
}

/// The items that `as_str` reads as a string, as a list of strings (`toml_strings_only` and `json_strings_only` differ only in the value type).
fn only_strings<T>(items: &[T], as_str: fn(&T) -> Option<&str>) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| as_str(item).map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toml_array(text: &str) -> toml::Value {
        text.parse::<toml::Table>().unwrap().remove("a").unwrap()
    }

    // Passing example: strings are returned as they are. Failing example: a non-string item is kept as its TOML text
    // by `toml_strings`, and dropped by `toml_strings_only`.
    #[test]
    fn toml_arrays_keep_or_drop_non_strings() {
        let array = toml_array("a = [\"x\", 1, true, \"y\"]");
        assert_eq!(toml_strings(Some(&array)), ["x", "1", "true", "y"]);
        assert_eq!(toml_strings_only(Some(&array)), ["x", "y"]);
        assert_eq!(toml_strings_only(Some(&toml_array("a = [\"only\"]"))), ["only"]);
    }

    // A missing value and a value that is not an array are an empty list.
    #[test]
    fn toml_non_arrays_are_empty() {
        let scalar = toml_array("a = \"x\"");
        assert!(toml_strings(None).is_empty());
        assert!(toml_strings(Some(&scalar)).is_empty());
        assert!(toml_strings_only(None).is_empty());
        assert!(toml_strings_only(Some(&scalar)).is_empty());
    }

    #[test]
    fn json_arrays_drop_non_strings() {
        let array: serde_json::Value = serde_json::from_str("[\"x\", 1, null, \"y\"]").unwrap();
        assert_eq!(json_strings_only(Some(&array)), ["x", "y"]);
        let object: serde_json::Value = serde_json::from_str("{\"x\": \"y\"}").unwrap();
        assert!(json_strings_only(Some(&object)).is_empty());
        assert!(json_strings_only(None).is_empty());
    }
}
