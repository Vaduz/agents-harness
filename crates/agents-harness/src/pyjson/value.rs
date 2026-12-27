//! The value that keeps order (`Json`) and how it is handled: building, reading, adding a key, Python truthiness, and Python's `==`. The writer (`dump`) and the reader
//! (`load`) both produce or take this value.
//!
//! - `==` (derive) compares the shape of values as they are. `py_eq` compares the same way as Python's `==` (objects regardless of order, numbers by value).

/// A JSON value that keeps order (when the reader returns it, it corresponds to the types that Python's `json.loads` returns).
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    /// An integer that does not fit in i64 (a Python int has no digit limit, so it is held as a decimal string. Made only by the reader).
    BigInt(String),
    /// A decimal number (written in the same shortest form as Python's float repr. The duration of a check).
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    /// An object (keys in insertion order. A repeated key puts the later value at the earlier position. The same as Python's dict).
    Object(Vec<(String, Json)>),
}

/// A value viewed as a Python number (bool is a kind of int. Used by `py_eq`).
enum Number<'a> {
    Int(i64),
    Big(&'a str),
    Float(f64),
}

impl Json {
    pub fn str(text: &str) -> Json {
        Json::Str(text.to_string())
    }

    /// An object of (key, value) pairs in order.
    pub fn object(entries: Vec<(&str, Json)>) -> Json {
        Json::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    /// An array of strings.
    pub fn strings<S: AsRef<str>>(items: &[S]) -> Json {
        Json::Array(items.iter().map(|item| Json::Str(item.as_ref().to_string())).collect())
    }

    /// An empty object.
    pub fn obj() -> Json {
        Json::Object(Vec::new())
    }

    /// Adds a key to an object (if the key exists, replaces the value and keeps the position. The same as Python's dict). Does nothing if not an object.
    pub fn set(&mut self, key: &str, value: impl Into<Json>) -> &mut Json {
        if let Json::Object(entries) = self {
            insert(entries, key, value.into());
        }
        self
    }

    /// The value of a key of an object (adds an empty object if absent. Python's `setdefault(key, {})`).
    pub fn entry(&mut self, key: &str) -> &mut Json {
        if self.get(key).is_none() {
            self.set(key, Json::obj());
        }
        match self {
            Json::Object(entries) => {
                &mut entries
                    .iter_mut()
                    .find(|(known, _)| known == key)
                    .expect("the added key")
                    .1
            }
            _ => panic!("an entry on a value that is not an object"),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(entries) => entries.iter().find(|(known, _)| known == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The value of a key of an object (Python's `dict.get(key)`). Unlike `get`, it also reads a null value as absent (JSON null becomes Python's
    /// None, and is not distinguished from a missing key). None if not an object.
    pub fn lookup(&self, key: &str) -> Option<&Json> {
        lookup(self.as_object()?, key)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&Vec<(String, Json)>> {
        match self {
            Json::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Python truthiness (an empty string, empty sequence, empty object, 0, null, and false are false).
    pub fn truthy(&self) -> bool {
        match self {
            Json::Null => false,
            Json::Bool(flag) => *flag,
            Json::Int(number) => *number != 0,
            // 0 fits in i64, so it never gets here.
            Json::BigInt(_) => true,
            Json::Float(number) => *number != 0.0,
            Json::Str(text) => !text.is_empty(),
            Json::Array(items) => !items.is_empty(),
            Json::Object(entries) => !entries.is_empty(),
        }
    }

    /// Python's `==` (objects regardless of order. Numbers by value, and bool equals 0 and 1). Derive's `==` compares the shape as it is
    /// (objects with different order, and `1` and `1.0`, are not equal).
    ///
    /// NaN is not equal to NaN. Python's `json.loads` returns the same object for NaN every time, and the comparison of arrays and dicts treats the same object as
    /// equal, so in Python `[NaN] == [NaN]` is true. This does not copy that difference (it keeps sync's way of comparing).
    pub fn py_eq(&self, other: &Json) -> bool {
        match (self, other) {
            (Json::Null, Json::Null) => true,
            (Json::Str(a), Json::Str(b)) => a == b,
            (Json::Array(a), Json::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.py_eq(y)),
            (Json::Object(a), Json::Object(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(key, value)| b.iter().any(|(name, found)| name == key && found.py_eq(value)))
            }
            _ => match (self.number(), other.number()) {
                (Some(Number::Int(a)), Some(Number::Int(b))) => a == b,
                (Some(Number::Big(a)), Some(Number::Big(b))) => a == b,
                (Some(Number::Float(a)), Some(Number::Float(b))) => a == b,
                (Some(Number::Int(a)), Some(Number::Float(b))) | (Some(Number::Float(b)), Some(Number::Int(a))) => {
                    int_equals_float(&a.to_string(), b)
                }
                (Some(Number::Big(a)), Some(Number::Float(b))) | (Some(Number::Float(b)), Some(Number::Big(a))) => {
                    int_equals_float(a, b)
                }
                // An i64 integer and an integer outside i64 are not equal. Non-numbers are not equal if their types differ.
                _ => false,
            },
        }
    }

    fn number(&self) -> Option<Number<'_>> {
        match self {
            Json::Bool(flag) => Some(Number::Int(i64::from(*flag))),
            Json::Int(number) => Some(Number::Int(*number)),
            Json::BigInt(text) => Some(Number::Big(text)),
            Json::Float(number) => Some(Number::Float(*number)),
            _ => None,
        }
    }
}

/// Whether an integer (a decimal string) and a floating-point number have the same value (Python's `1 == 1.0`. Compared without rounding).
fn int_equals_float(int: &str, float: f64) -> bool {
    if !float.is_finite() || float.fract() != 0.0 {
        return false;
    }
    let digits = format!("{float:.0}");
    let digits = if digits == "-0" { "0".to_string() } else { digits };
    digits == int
}

/// Looks up the value of a key from a sequence of object pairs (Python's `dict.get(key)`. null is read as absent).
pub fn lookup<'a>(entries: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    entries
        .iter()
        .find(|(known, _)| known == key)
        .map(|(_, value)| value)
        .filter(|value| !matches!(value, Json::Null))
}

/// Puts a key into a sequence of object pairs (if present, replaces the value at the same position; if absent, appends. Python's `d[key] = value`).
pub fn insert(entries: &mut Vec<(String, Json)>, key: &str, value: Json) {
    match entries.iter_mut().find(|(known, _)| known == key) {
        Some(slot) => slot.1 = value,
        None => entries.push((key.to_string(), value)),
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Json {
        Json::Str(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Json {
        Json::Str(value)
    }
}

impl From<&String> for Json {
    fn from(value: &String) -> Json {
        Json::Str(value.clone())
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Json {
        Json::Bool(value)
    }
}

impl From<i64> for Json {
    fn from(value: i64) -> Json {
        Json::Int(value)
    }
}

impl From<f64> for Json {
    fn from(value: f64) -> Json {
        Json::Float(value)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Json {
        Json::Int(value as i64)
    }
}

impl From<Vec<Json>> for Json {
    fn from(value: Vec<Json>) -> Json {
        Json::Array(value)
    }
}

impl From<Vec<String>> for Json {
    fn from(value: Vec<String>) -> Json {
        Json::Array(value.into_iter().map(Json::Str).collect())
    }
}

impl From<&[&str]> for Json {
    fn from(value: &[&str]) -> Json {
        Json::Array(value.iter().map(|item| Json::Str((*item).to_string())).collect())
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Json {
        value.map_or(Json::Null, Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pyjson::dump::{dumps, dumps_with};
    use crate::pyjson::load::loads;

    #[test]
    fn set_keeps_position() {
        let mut row = Json::obj();
        row.set("a", 1i64).set("b", 2i64).set("a", 3i64);
        assert_eq!(dumps_with(&row, Some(2), false), "{\n  \"a\": 3,\n  \"b\": 2\n}");
        assert!(row.entry("c").set("d", true).truthy());
        assert_eq!(dumps(&row), "{\"a\": 3, \"b\": 2, \"c\": {\"d\": true}}");
    }

    #[test]
    fn py_eq_follows_python() {
        let parse = |text: &str| loads(text).unwrap();
        assert!(
            parse("{\"a\":1,\"b\":2}").py_eq(&parse("{\"b\":2,\"a\":1}")),
            "object order does not matter"
        );
        assert_ne!(
            parse("{\"a\":1,\"b\":2}"),
            parse("{\"b\":2,\"a\":1}"),
            "the derived == also compares order"
        );
        assert!(parse("1").py_eq(&parse("1.0")));
        assert!(parse("[1]").py_eq(&parse("[true]")), "bool equals 0 and 1");
        assert!(parse("0").py_eq(&parse("-0.0")));
        assert!(parse("1e30").py_eq(&parse("1000000000000000019884624838656")));
        assert!(
            !parse("9007199254740993").py_eq(&parse("9007199254740992.0")),
            "compared without rounding"
        );
        assert!(parse("123456789012345678901234567890").py_eq(&parse("123456789012345678901234567890")));
        assert!(!parse("9223372036854775808").py_eq(&parse("9223372036854775807")));
        assert!(!parse("[1,2]").py_eq(&parse("[2,1]")), "arrays also compare order");
        assert!(!parse("\"1\"").py_eq(&parse("1")));
        assert!(!parse("NaN").py_eq(&parse("NaN")));
        assert!(!parse("1.5").py_eq(&parse("1")));
        assert!(!parse("null").py_eq(&parse("false")));
    }

    #[test]
    fn lookup_reads_null_as_missing() {
        let data = loads("{\"a\": null, \"b\": 1}").unwrap();
        assert_eq!(data.get("a"), Some(&Json::Null), "get returns null as a value too");
        assert!(
            data.lookup("a").is_none(),
            "lookup reads null as missing, like Python's dict.get"
        );
        assert_eq!(data.lookup("b"), Some(&Json::Int(1)));
        assert!(Json::Int(1).lookup("a").is_none());
    }
}
