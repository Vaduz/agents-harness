//! Typed reads of the values of a section (the `Vec<(String, Value)>` that `section::values` returns).
//!
//! A value of another type (or a name that is not there) reads as empty (false / 0 / ""), never as an error: the loader
//! has already put a wrong type back to the default, and a hook must not stop on one broken line. The reads take no
//! default of their own: the values of a section already hold the default of every key (`section::values`), and the
//! table in `defaults` is the only place that writes one, so a caller cannot read a key with a value that differs from
//! it. A table that passes values directly builds them with `test_support::values_of`, so that a key it does not write reads
//! as the default there too. Where the callers accepted different shapes, the reads are separate functions (`flag` /
//! `truthy`, `strings` / `texts`) so that each caller keeps what it accepted.

use super::value::Value;

/// Takes one from a section's values.
pub fn get<'a>(values: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    values.iter().find(|(key, _)| key == name).map(|(_, value)| value)
}

/// The value of a key that has a default in the table (`flag` / `truthy` / `int` / `python_text` read nothing else). In a run an absent key reads as empty, because a hook must not stop on it. In the unit tests it panics: values
/// filled from the table (`section::values`, `test_support::values_of`) hold every key of the section, so an absent key is a name the table does not have (a misspelling, or another section's key) or values that were not
/// filled from it, and either would otherwise read empty without a word now that the caller passes no default.
fn read<'a>(values: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    let found = get(values, name);
    #[cfg(test)]
    if found.is_none() && !table_check::off() {
        panic!(
            "typed read of `{name}`: not in the values (a name the table of defaults does not have, or values not filled from it)"
        );
    }
    found
}

/// The unit-test switch of the check in `read`: a test that shows how an absent key reads (and the test of the check itself) turns it off for its own thread.
#[cfg(test)]
pub mod table_check {
    use std::cell::Cell;

    thread_local! {
        static OFF: Cell<bool> = const { Cell::new(false) };
    }

    pub fn off() -> bool {
        OFF.with(Cell::get)
    }

    /// Runs `body` with the check off.
    pub fn without<R>(body: impl FnOnce() -> R) -> R {
        let before = OFF.with(|cell| cell.replace(true));
        let out = body();
        OFF.with(|cell| cell.set(before));
        out
    }
}

/// A bool. False if absent or not a `Bool` (an `Int` or a `Str` is not read as a bool).
pub fn flag(values: &[(String, Value)], name: &str) -> bool {
    matches!(read(values, name), Some(Value::Bool(true)))
}

/// Whether the value is true as Python reads it (`Value::truthy`: a non-empty string, a non-zero number and a
/// non-empty list all count). False if absent. Unlike [`flag`], a value of any type is read.
pub fn truthy(values: &[(String, Value)], name: &str) -> bool {
    read(values, name).is_some_and(Value::truthy)
}

/// A string. Empty if absent or not a `Str`.
pub fn text(values: &[(String, Value)], name: &str) -> String {
    match get(values, name) {
        Some(Value::Str(text)) => text.clone(),
        _ => String::new(),
    }
}

/// The value as Python's `str()` writes it, whatever its type. Empty if absent. Unlike [`text`], which reads a
/// `Str` only, an `Int` or a list is turned into text too.
pub fn python_text(values: &[(String, Value)], name: &str) -> String {
    read(values, name).map_or_else(String::new, Value::python_str)
}

/// The value itself, or an empty `Str` if absent.
pub fn value_or_empty(values: &[(String, Value)], name: &str) -> Value {
    get(values, name).cloned().unwrap_or_else(|| Value::str(""))
}

/// An integer. 0 if absent or not an `Int`.
pub fn int(values: &[(String, Value)], name: &str) -> i64 {
    match read(values, name) {
        Some(Value::Int(number)) => *number,
        _ => 0,
    }
}

/// The strings of a list. An item that is not a `Str` is dropped, and anything but a `List` (a `Set` too) reads as
/// empty.
pub fn strings(values: &[(String, Value)], name: &str) -> Vec<String> {
    match get(values, name) {
        Some(value) => list_strings(value),
        None => Vec::new(),
    }
}

/// [`strings`] for a value already taken (`get` or a row's field).
pub fn list_strings(value: &Value) -> Vec<String> {
    match value {
        Value::List(items) => items
            .iter()
            .filter_map(|item| match item {
                Value::Str(text) => Some(text.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The items of a list or a set as text (Python's tuple, list and frozenset). An item that is not a `Str` is turned
/// into the text of Python's `str()` and kept, where [`strings`] drops it. Empty for anything else.
pub fn texts(values: &[(String, Value)], name: &str) -> Vec<String> {
    match get(values, name) {
        Some(Value::List(items)) => items.iter().map(Value::python_str).collect(),
        Some(Value::Set(items)) => items.iter().cloned().collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(value: Value) -> Vec<(String, Value)> {
        vec![("K".to_string(), value)]
    }

    /// `flag` reads only a `Bool`, and `truthy` reads Python truthiness of any type. The same `Int(1)` is false for
    /// the first and true for the second, and a name that is not there is false for both.
    #[test]
    fn flag_reads_only_a_bool_and_truthy_reads_any_type() {
        let none: Vec<(String, Value)> = Vec::new();
        for (value, flag_want, truthy_want) in [
            (Value::Bool(true), true, true),
            (Value::Bool(false), false, false),
            (Value::Int(1), false, true),
            (Value::str("x"), false, true),
            (Value::str(""), false, false),
        ] {
            let values = entry(value.clone());
            assert_eq!(flag(&values, "K"), flag_want, "flag {value:?}");
            assert_eq!(truthy(&values, "K"), truthy_want, "truthy {value:?}");
        }
        table_check::without(|| {
            assert!(!flag(&none, "K"));
            assert!(!truthy(&none, "K"));
        });
    }

    /// A key that is not written reads as the table in `defaults` says, for every key of every section, when the values
    /// are filled as a run fills them (`test_support::values_of`); the same key in a bare vec reads empty (false / 0 /
    /// ""). A caller has no default of its own to pass, so the table is the only value a read can give: this is the
    /// pair of the two, the table's value and the empty one.
    #[test]
    fn a_key_that_is_not_written_reads_as_the_table_says_and_a_bare_vec_reads_empty() {
        let bare: Vec<(String, Value)> = Vec::new();
        let mut checked = 0;
        table_check::without(|| {
            for (section, table) in crate::config::defaults::section_defaults() {
                let filled = crate::test_support::values_of(section, &[]);
                for (name, default) in &table {
                    match default {
                        Value::Bool(want) => {
                            assert_eq!(flag(&filled, name), *want, "[{section}] {name}");
                            assert_eq!(truthy(&filled, name), *want, "[{section}] {name}");
                            assert!(!flag(&bare, name) && !truthy(&bare, name), "[{section}] {name} bare");
                        }
                        Value::Int(want) => {
                            assert_eq!(int(&filled, name), *want, "[{section}] {name}");
                            assert_eq!(int(&bare, name), 0, "[{section}] {name} bare");
                        }
                        Value::Str(want) => {
                            assert_eq!(python_text(&filled, name), *want, "[{section}] {name}");
                            assert_eq!(python_text(&bare, name), "", "[{section}] {name} bare");
                        }
                        _ => continue,
                    }
                    checked += 1;
                }
            }
        });
        assert!(checked > 50, "{checked}");
    }

    /// The check of the names, in a unit test: a name that the table of the section has reads (passing example); a
    /// misspelling, another section's key and a bare vec each stop the test (failing examples), and with the check
    /// off the same reads give empty, which is what a run does.
    #[test]
    fn a_name_the_table_does_not_have_stops_the_unit_test() {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        let watch = crate::test_support::values_of("watch", &[]);
        let stops = |read: &dyn Fn() -> bool| catch_unwind(AssertUnwindSafe(read)).is_err();
        assert!(!stops(&|| flag(&watch, "QUOTA") || !flag(&watch, "QUOTA")));
        assert!(stops(&|| flag(&watch, "QUOTAA")));
        assert!(stops(&|| truthy(&watch, "INDEX")));
        assert!(stops(&|| int(&watch, "SESSION_TICK_MINUTE") == 0));
        assert!(stops(&|| python_text(&[], "INDEX").is_empty()));
        table_check::without(|| {
            assert!(!flag(&watch, "QUOTAA"));
            assert_eq!(int(&watch, "SESSION_TICK_MINUTE"), 0);
        });
    }

    /// `text` and `int` read their own type only; any other type, and a name that is not there, give empty / 0.
    #[test]
    fn text_and_int_read_their_own_type_only() {
        assert_eq!(text(&entry(Value::str("a")), "K"), "a");
        assert_eq!(text(&entry(Value::Int(3)), "K"), "");
        assert_eq!(text(&entry(Value::str("a")), "OTHER"), "");
        assert_eq!(int(&entry(Value::Int(3)), "K"), 3);
        assert_eq!(int(&entry(Value::str("3")), "K"), 0);
        table_check::without(|| assert_eq!(int(&entry(Value::Int(3)), "OTHER"), 0));
    }

    /// `python_text` turns a value of any type into its Python `str()` and gives empty for a name that is not
    /// there, where `text` gives empty for a type other than `Str`. `value_or_empty` keeps the type.
    #[test]
    fn python_text_reads_any_type_where_text_reads_a_str_only() {
        for (value, python_want) in [
            (Value::str("a"), "a"),
            (Value::Int(0), "0"),
            (Value::Bool(false), "False"),
            (Value::List(vec![Value::str("a")]), "('a',)"),
        ] {
            let values = entry(value.clone());
            assert_eq!(python_text(&values, "K"), python_want, "{value:?}");
        }
        assert_eq!(text(&entry(Value::Int(0)), "K"), "");
        table_check::without(|| assert_eq!(python_text(&entry(Value::Int(0)), "OTHER"), ""));
        assert_eq!(value_or_empty(&entry(Value::Int(0)), "K"), Value::Int(0));
        assert_eq!(value_or_empty(&entry(Value::Int(0)), "OTHER"), Value::str(""));
    }

    /// `strings` drops an item that is not a `Str` and ignores a `Set`; `texts` keeps such an item as its Python
    /// `str()` and reads a `Set` too.
    #[test]
    fn strings_drops_what_texts_keeps() {
        let mixed = entry(Value::List(vec![Value::str("a"), Value::Int(2), Value::Bool(true)]));
        assert_eq!(strings(&mixed, "K"), ["a"]);
        assert_eq!(texts(&mixed, "K"), ["a", "2", "True"]);
        let set = entry(Value::Set(["b".to_string(), "a".to_string()].into()));
        assert!(strings(&set, "K").is_empty());
        assert_eq!(texts(&set, "K"), ["a", "b"]);
        assert!(strings(&entry(Value::str("a")), "K").is_empty());
        assert!(texts(&entry(Value::str("a")), "K").is_empty());
    }
}
