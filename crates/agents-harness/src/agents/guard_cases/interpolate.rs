//! The interpolation of `guard-cases`: the `[guard]` values of this clone and the replacement of `${guard.<key>}`.

use crate::config::{self, defaults, value::Value};
use crate::msg;

/// The values of `[guard]` of this clone (the default values if not written), and the mapping from TOML keys to names.
/// Interpolation looks values up through it.
pub(super) struct GuardValues {
    paths: Vec<(String, String)>,
    values: Vec<(String, Value)>,
}

impl GuardValues {
    pub(super) fn load() -> Self {
        let defaults = defaults::defaults("guard");
        GuardValues {
            paths: config::paths::paths_for("guard", &defaults),
            values: config::section::values("guard", &defaults),
        }
    }

    /// Whether the value of `[guard]` named `name` is true as Python reads it (false if absent).
    pub(super) fn truthy(&self, name: &str) -> bool {
        config::typed::truthy(&self.values, name)
    }

    /// Looks up a value from a key as written in `[guard]` (`db_paths` → the value of `DB_PATHS`). None for an unknown key.
    fn by_key(&self, key: &str) -> Option<&Value> {
        let (_, name) = self.paths.iter().find(|(path, _)| path == key)?;
        config::typed::get(&self.values, name)
    }
}

/// Replaces `${guard.<key>}` and `${guard.<key>[<index>]}` with the values of `[guard]` of this clone. `$${` is a literal
/// `${`. Any other `${…}` (including an unclosed one) is an error (to write a shell `${VAR}`, write `$${VAR}`).
pub(super) fn expand(text: &str, guard: &GuardValues) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix("$${") {
            out.push_str("${");
            rest = after;
            continue;
        }
        let Some(after) = tail.strip_prefix("${") else {
            out.push('$');
            rest = &tail[1..];
            continue;
        };
        let Some(end) = after.find('}') else {
            return Err(msg!(
                "guard_cases.unclosed",
                "${{ の後に }} が無い（文字どおりの ${{ は $${{ と書く）"
            ));
        };
        out.push_str(&resolve(&after[..end], guard)?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The content of an interpolation read as a reference to a `[guard]` value: the key, and the index when the reference
/// takes an element of an array. `whole` is the interpolation as written, for the error messages.
struct Placeholder<'a> {
    whole: String,
    key: &'a str,
    index: Option<usize>,
}

/// Reads the content of an interpolation (`guard.<key>` or `guard.<key>[<index>]`).
fn parse_placeholder(inner: &str) -> Result<Placeholder<'_>, String> {
    let whole = format!("${{{inner}}}");
    let Some(reference) = inner.strip_prefix("guard.") else {
        return Err(msg!(
            "guard_cases.bad_placeholder",
            "{whole} は差し込みの形でない（${{guard.<キー>}} か ${{guard.<キー>[<番号>]}}。文字どおりの ${{ は $${{ と書く）",
            whole = whole
        ));
    };
    let (key, index) = match reference.strip_suffix(']').and_then(|head| head.split_once('[')) {
        Some((key, number)) => (key, Some(parse_index(number, &whole)?)),
        None => (reference, None),
    };
    Ok(Placeholder { whole, key, index })
}

/// Reads the `<index>` of an interpolation: an integer of 0 or more that fits in `usize`.
fn parse_index(number: &str, whole: &str) -> Result<usize, String> {
    if number.is_empty() || !number.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(msg!(
            "guard_cases.bad_index",
            "{whole} の番号が 0 以上の整数でない",
            whole = whole
        ));
    }
    number.parse::<usize>().map_err(|_| {
        msg!(
            "guard_cases.index_out_of_range",
            "{whole} の番号が範囲の外",
            whole = whole
        )
    })
}

/// Turns the content of an interpolation into the string of the value.
fn resolve(inner: &str, guard: &GuardValues) -> Result<String, String> {
    let placeholder = parse_placeholder(inner)?;
    let Some(value) = guard.by_key(placeholder.key) else {
        return Err(msg!(
            "guard_cases.not_guard_key",
            "{whole} の {key} は [guard] のキーでない",
            whole = placeholder.whole,
            key = placeholder.key
        ));
    };
    match placeholder.index {
        None => Ok(match value {
            Value::Str(text) => text.clone(),
            other => other.toml_inline(),
        }),
        Some(index) => element(value, &placeholder, index),
    }
}

/// The element `index` of an array value (a string). An error when the value is not an array, the index is out of range,
/// or the element is not a string.
fn element(value: &Value, placeholder: &Placeholder, index: usize) -> Result<String, String> {
    let (count, item) = match value {
        Value::List(items) => (items.len(), items.get(index).cloned()),
        Value::Set(items) => (items.len(), items.iter().nth(index).cloned().map(Value::Str)),
        _ => {
            return Err(msg!(
                "guard_cases.not_array",
                "{whole} の {key} は配列でない（[<番号>] を付けられない）",
                whole = placeholder.whole,
                key = placeholder.key
            ));
        }
    };
    match item {
        Some(Value::Str(text)) => Ok(text),
        Some(_) => Err(msg!(
            "guard_cases.element_not_string",
            "{whole} の要素が文字列でない",
            whole = placeholder.whole
        )),
        None => Err(msg!(
            "guard_cases.index_out_of_range_count",
            "{whole} の番号が範囲の外（{key} は {count} 個）",
            whole = placeholder.whole,
            key = placeholder.key,
            count = count
        )),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::agents::guard_cases) fn guard(text: &str) -> GuardValues {
        let defaults = defaults::defaults("guard");
        let table: toml::Table = toml::from_str(text).unwrap();
        let (values, problems) = config::coerce::coerce_table(&table, &defaults, "guard");
        assert!(problems.is_empty(), "{problems:?}");
        GuardValues {
            paths: config::paths::paths_for("guard", &defaults),
            values,
        }
    }

    #[test]
    fn expand_inserts_strings_as_is_and_arrays_as_literals() {
        let values = guard("name = \"probe\"\ndb_paths = [\"db/x.sqlite3\", \"data/\\\"q\\\"\"]\n");
        assert_eq!(expand("n=${guard.name}", &values), Ok("n=probe".to_string()));
        assert_eq!(
            expand("p = ${guard.db_paths}", &values),
            Ok("p = [\"db/x.sqlite3\", \"data/\\\"q\\\"\"]".to_string())
        );
        assert_eq!(expand("${guard.db_paths[1]}", &values), Ok("data/\"q\"".to_string()));
        // Keys that are not written take the default values (an empty array, an empty string and 0).
        assert_eq!(expand("${guard.scratch_dirs}", &values), Ok("[]".to_string()));
        assert_eq!(expand("[${guard.db_owner_marker}]", &values), Ok("[]".to_string()));
        assert_eq!(expand("${guard.max_items}", &values), Ok("0".to_string()));
        assert_eq!(expand("${guard.docs}", &values), Ok("{}".to_string()));
    }

    #[test]
    fn expand_escapes_and_rejects() {
        let values = guard("irreversible_scripts = [\"deploy\"]\n");
        assert_eq!(
            expand("echo $${HOME} $$ $x", &values),
            Ok("echo ${HOME} $$ $x".to_string())
        );
        // It is read from the left. `$$${` is a literal `$` followed by a literal `${`.
        assert_eq!(expand("$$${guard.name}", &values), Ok("$${guard.name}".to_string()));
        for (text, part) in [
            ("echo ${HOME}", "差し込みの形でない"),
            ("${guard.name", "} が無い"),
            ("${guard.no_such_key}", "no_such_key は [guard] のキーでない"),
            ("${guard.IRREVERSIBLE_SCRIPTS}", "は [guard] のキーでない"),
            (
                "${guard.irreversible_scripts[1]}",
                "範囲の外（irreversible_scripts は 1 個）",
            ),
            ("${guard.irreversible_scripts[+0]}", "0 以上の整数でない"),
            ("${guard.irreversible_scripts[]}", "0 以上の整数でない"),
            ("${guard.name[0]}", "配列でない"),
            ("${guard.docs[0]}", "配列でない"),
        ] {
            let got = expand(text, &values);
            assert!(got.as_ref().is_err_and(|why| why.contains(part)), "{text}: {got:?}");
        }
        assert_eq!(
            expand("${guard.irreversible_scripts[0]}", &values),
            Ok("deploy".to_string())
        );
    }

    /// A table in an array is written as an inline table (`toml_inline`), not left empty as the template writes it.
    #[test]
    fn expand_writes_the_tables_of_an_array_inline() {
        let element = Value::Table(vec![("k".to_string(), Value::str("v"))]);
        let values = GuardValues {
            paths: vec![("mixed".to_string(), "MIXED".to_string())],
            values: vec![("MIXED".to_string(), Value::List(vec![element, Value::str("s")]))],
        };
        assert_eq!(
            expand("${guard.mixed}", &values),
            Ok("[{\"k\" = \"v\"}, \"s\"]".to_string())
        );
        assert_eq!(
            expand("${guard.mixed[0]}", &values).err(),
            Some("${guard.mixed[0]} の要素が文字列でない".to_string())
        );
    }
}
