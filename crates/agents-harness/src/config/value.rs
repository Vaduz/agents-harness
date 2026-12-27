//! The types of configuration values (corresponding to Python's str, bool, int, tuple, frozenset, and dict).
//!
//! Python's tuple is `List`, frozenset is `Set` (a set of strings, held sorted), and dict is `Table` (which keeps
//! order). When written as JSON, a set becomes a sorted array and the keys of a table are sorted (the same as Python's
//! `json.dumps(sort_keys=True)`).

use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Bool(bool),
    Int(i64),
    Float(f64),
    List(Vec<Value>),
    Set(BTreeSet<String>),
    Table(Vec<(String, Value)>),
}

impl Value {
    pub fn str(text: &str) -> Value {
        Value::Str(text.to_string())
    }

    /// A sequence of strings (Python's tuple).
    pub fn strs(items: &[&str]) -> Value {
        Value::List(items.iter().map(|item| Value::str(item)).collect())
    }

    /// Splits the value into items as Python iteration does (a list gives its items, a string one character at a time,
    /// and a table its keys).
    pub fn items(&self) -> Vec<Value> {
        match self {
            Value::List(items) => items.clone(),
            Value::Set(items) => items.iter().map(|item| Value::str(item)).collect(),
            Value::Str(text) => text.chars().map(|ch| Value::Str(ch.to_string())).collect(),
            Value::Table(entries) => entries.iter().map(|(key, _)| Value::str(key)).collect(),
            _ => Vec::new(),
        }
    }

    /// The empty set (Python's frozenset()).
    pub fn empty_set() -> Value {
        Value::Set(BTreeSet::new())
    }

    /// The empty table (Python's {}).
    pub fn empty_table() -> Value {
        Value::Table(Vec::new())
    }

    /// Carries over a value read from TOML as it is (an array becomes List, a table becomes Table).
    pub fn from_toml(value: &toml::Value) -> Value {
        match value {
            toml::Value::String(text) => Value::Str(text.clone()),
            toml::Value::Integer(number) => Value::Int(*number),
            toml::Value::Float(number) => Value::Float(*number),
            toml::Value::Boolean(flag) => Value::Bool(*flag),
            toml::Value::Datetime(when) => Value::Str(when.to_string()),
            toml::Value::Array(items) => Value::List(items.iter().map(Value::from_toml).collect()),
            toml::Value::Table(table) => Value::Table(
                table
                    .iter()
                    .map(|(key, value)| (key.clone(), Value::from_toml(value)))
                    .collect(),
            ),
        }
    }

    /// The JSON value (a set becomes a sorted array, and the keys of a table are sorted).
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Value::Str(text) => serde_json::Value::String(text.clone()),
            Value::Bool(flag) => serde_json::Value::Bool(*flag),
            Value::Int(number) => serde_json::Value::from(*number),
            Value::Float(number) => serde_json::Value::from(*number),
            Value::List(items) => serde_json::Value::Array(items.iter().map(Value::to_json).collect()),
            Value::Set(items) => serde_json::Value::Array(items.iter().map(|item| item.clone().into()).collect()),
            Value::Table(entries) => {
                let mut map = serde_json::Map::new();
                for (key, value) in entries {
                    map.insert(key.clone(), value.to_json());
                }
                serde_json::Value::Object(map)
            }
        }
    }

    /// The TOML value written in the configuration template. A string is written the same way as a JSON string, and a
    /// set is sorted. A table does not appear as a template value (only the section heading is written).
    pub fn toml_literal(&self) -> String {
        self.toml(false)
    }

    /// The TOML notation of a value as `toml_literal` writes it, except that a table is written as an inline table (an
    /// array of tables too).
    pub fn toml_inline(&self) -> String {
        self.toml(true)
    }

    fn toml(&self, inline_tables: bool) -> String {
        match self {
            Value::Str(text) => serde_json::to_string(text).unwrap_or_default(),
            Value::Bool(flag) => if *flag { "true" } else { "false" }.to_string(),
            Value::Int(number) => number.to_string(),
            Value::Float(number) => number.to_string(),
            Value::List(items) => format!(
                "[{}]",
                items
                    .iter()
                    .map(|item| item.toml(inline_tables))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Value::Set(items) => format!(
                "[{}]",
                items
                    .iter()
                    .map(|item| serde_json::to_string(item).unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Value::Table(_) if !inline_tables => String::new(),
            Value::Table(entries) => format!(
                "{{{}}}",
                entries
                    .iter()
                    .map(|(key, value)| format!(
                        "{} = {}",
                        serde_json::to_string(key).unwrap_or_default(),
                        value.toml(true)
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    /// The form of Python's `str()` (used when a configuration value is used in messages and for matching. Booleans are
    /// `True` and `False`).
    pub fn python_str(&self) -> String {
        let repr = |value: &Value| match value {
            Value::Str(text) => format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'")),
            other => other.python_str(),
        };
        match self {
            Value::Str(text) => text.clone(),
            Value::Bool(flag) => if *flag { "True" } else { "False" }.to_string(),
            Value::Int(number) => number.to_string(),
            Value::Float(number) => format!("{number:?}"),
            Value::List(items) => {
                let inner: Vec<String> = items.iter().map(repr).collect();
                if inner.len() == 1 {
                    format!("({},)", inner[0])
                } else {
                    format!("({})", inner.join(", "))
                }
            }
            Value::Set(items) => {
                let inner: Vec<String> = items.iter().map(|item| repr(&Value::Str(item.clone()))).collect();
                if inner.is_empty() {
                    "frozenset()".to_string()
                } else {
                    format!("frozenset({{{}}})", inner.join(", "))
                }
            }
            Value::Table(entries) => {
                let inner: Vec<String> = entries
                    .iter()
                    .map(|(key, value)| format!("'{key}': {}", repr(value)))
                    .collect();
                format!("{{{}}}", inner.join(", "))
            }
        }
    }

    /// Python's truthiness (empty, 0, and false are false).
    pub fn truthy(&self) -> bool {
        match self {
            Value::Str(text) => !text.is_empty(),
            Value::Bool(flag) => *flag,
            Value::Int(number) => *number != 0,
            Value::Float(number) => *number != 0.0,
            Value::List(items) => !items.is_empty(),
            Value::Set(items) => !items.is_empty(),
            Value::Table(entries) => !entries.is_empty(),
        }
    }

    /// The name of Python's type (put in the message when the type is wrong).
    pub fn python_type(&self) -> &'static str {
        match self {
            Value::Str(_) => "str",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::List(_) => "list",
            Value::Set(_) => "frozenset",
            Value::Table(_) => "dict",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_inline_writes_tables_inline_where_toml_literal_leaves_them_empty() {
        let table = Value::Table(vec![
            ("a".to_string(), Value::List(vec![Value::str("x"), Value::Int(1)])),
            ("b".to_string(), Value::Bool(true)),
        ]);
        let list = Value::List(vec![table.clone(), Value::str("y")]);
        assert_eq!(table.toml_inline(), "{\"a\" = [\"x\", 1], \"b\" = true}");
        assert_eq!(list.toml_inline(), "[{\"a\" = [\"x\", 1], \"b\" = true}, \"y\"]");
        assert_eq!(table.toml_literal(), "");
        assert_eq!(list.toml_literal(), "[, \"y\"]");
        assert_eq!(
            Value::strs(&["p", "q"]).toml_inline(),
            Value::strs(&["p", "q"]).toml_literal()
        );
    }

    fn set(items: &[&str]) -> Value {
        Value::Set(items.iter().map(ToString::to_string).collect())
    }

    fn table() -> Value {
        Value::Table(vec![
            ("z".to_string(), Value::str("it's")),
            ("a".to_string(), Value::Int(2)),
        ])
    }

    #[test]
    fn items_split_a_collection_as_python_iterates_it_and_a_scalar_has_none() {
        assert_eq!(set(&["b", "a"]).items(), vec![Value::str("a"), Value::str("b")]);
        assert_eq!(
            table().items(),
            vec![Value::str("z"), Value::str("a")],
            "a table gives its keys, in order"
        );
        assert_eq!(Value::str("ab").items(), vec![Value::str("a"), Value::str("b")]);
        assert_eq!(Value::strs(&["x"]).items(), vec![Value::str("x")]);
        // Not iterable in Python either.
        assert_eq!(Value::Int(3).items(), Vec::<Value>::new());
        assert_eq!(Value::Bool(true).items(), Vec::<Value>::new());
        assert_eq!(Value::Float(1.5).items(), Vec::<Value>::new());
    }

    #[test]
    fn from_toml_carries_floats_and_datetimes_over_and_a_datetime_becomes_its_text() {
        let parsed: toml::Table = "f = 2.5\nd = 1979-05-27T07:32:00Z\ni = 7\n".parse().expect("toml");
        assert_eq!(Value::from_toml(&parsed["f"]), Value::Float(2.5));
        assert_eq!(Value::from_toml(&parsed["d"]), Value::str("1979-05-27T07:32:00Z"));
        assert_eq!(
            Value::from_toml(&parsed["i"]),
            Value::Int(7),
            "an integer stays an integer, not a float"
        );
    }

    #[test]
    fn a_float_is_written_as_json_and_toml_and_python_text() {
        assert_eq!(Value::Float(2.5).to_json(), serde_json::json!(2.5));
        assert_eq!(Value::Float(2.5).toml_literal(), "2.5");
        assert_eq!(Value::Float(2.5).python_str(), "2.5");
        // Python prints a whole float with its point, which the debug form keeps; the TOML form of the same number has none.
        assert_eq!(Value::Float(2.0).python_str(), "2.0");
        assert_eq!(Value::Float(2.0).toml_literal(), "2");
    }

    #[test]
    fn python_str_writes_a_list_a_set_and_a_table_the_way_python_prints_them() {
        // A list with one item keeps the trailing comma; two items do not; quotes and backslashes inside a string are escaped.
        assert_eq!(Value::strs(&["a"]).python_str(), "('a',)");
        assert_eq!(Value::strs(&["a", "b"]).python_str(), "('a', 'b')");
        assert_eq!(Value::strs(&["it's", "c\\d"]).python_str(), "('it\\'s', 'c\\\\d')");
        assert_eq!(
            Value::List(vec![Value::Int(1), Value::Bool(true)]).python_str(),
            "(1, True)"
        );
        assert_eq!(Value::List(Vec::new()).python_str(), "()");
        assert_eq!(
            set(&["b", "a"]).python_str(),
            "frozenset({'a', 'b'})",
            "a set is printed sorted"
        );
        assert_eq!(Value::empty_set().python_str(), "frozenset()");
        assert_eq!(table().python_str(), "{'z': 'it\\'s', 'a': 2}");
        assert_eq!(Value::empty_table().python_str(), "{}");
        assert_eq!(Value::Bool(false).python_str(), "False");
    }

    #[test]
    fn truthy_is_false_for_empty_and_zero_and_true_for_the_rest() {
        let falsy = [
            Value::str(""),
            Value::Bool(false),
            Value::Int(0),
            Value::Float(0.0),
            Value::List(Vec::new()),
            Value::empty_set(),
            Value::empty_table(),
        ];
        for value in &falsy {
            assert!(!value.truthy(), "{value:?}");
        }
        let truthy = [
            Value::str("x"),
            Value::Bool(true),
            Value::Int(-1),
            Value::Float(0.5),
            Value::strs(&["x"]),
            set(&["x"]),
            table(),
        ];
        for value in &truthy {
            assert!(value.truthy(), "{value:?}");
        }
    }

    #[test]
    fn python_type_names_each_kind_as_python_does() {
        let named = [
            (Value::str("x"), "str"),
            (Value::Bool(true), "bool"),
            (Value::Int(1), "int"),
            (Value::Float(1.0), "float"),
            (Value::strs(&[]), "list"),
            (Value::empty_set(), "frozenset"),
            (Value::empty_table(), "dict"),
        ];
        for (value, name) in named {
            assert_eq!(value.python_type(), name);
        }
    }

    #[test]
    fn a_set_and_a_table_are_written_as_json_and_toml() {
        assert_eq!(set(&["b", "a"]).to_json(), serde_json::json!(["a", "b"]));
        assert_eq!(table().to_json(), serde_json::json!({"a": 2, "z": "it's"}));
        assert_eq!(set(&["b", "a"]).toml_literal(), "[\"a\", \"b\"]");
        assert_eq!(table().toml_inline(), "{\"z\" = \"it's\", \"a\" = 2}");
    }
}
