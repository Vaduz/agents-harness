//! The one reader of the tables of `[docs]` that ask for a reason: the exemption tables and the declaration tables (→
//! src/agents_harness/docs/configuration.md#docs-の節). An entry whose reason is empty, or only spaces, does not apply,
//! and `notes` says so in one line for each. The checks reach these tables only through this module, so no table can
//! treat an empty reason differently.

use crate::config::value::Value;
use crate::msg;
use crate::pytext;

/// Every table of `[docs]` that asks for a reason, with the depth of its entries: 1 for `entry = reason`, 2 for
/// `[docs.<table>."<file>"]` with `entry = reason`. A test fails when a table of the defaults is not listed here.
pub const TABLES: &[(&str, usize)] = &[
    ("EXEMPT", 1),
    ("EXEMPT_DIRS", 1),
    ("PATH_PLACEHOLDERS", 1),
    ("SCRIPT_PLACEHOLDERS", 2),
    ("IDENTIFIER_PLACEHOLDERS", 1),
    ("CLAIMS_EXEMPT", 1),
    ("CLAIMS_EXEMPT_DIRS", 1),
    ("MARKUP_EXEMPT", 1),
    ("MARKUP_EXEMPT_DIRS", 1),
    ("TERMS_EXEMPT", 1),
    ("TERMS_EXEMPT_DIRS", 1),
];

/// The entries of one table: the keys of each entry from the table down, split by whether it has a reason.
#[derive(Default)]
struct Entries {
    given: Vec<Vec<String>>,
    empty: Vec<Vec<String>>,
}

fn read(values: &[(String, Value)], name: &str) -> Entries {
    let depth = TABLES
        .iter()
        .find(|(table, _)| *table == name)
        .map_or(1, |(_, depth)| *depth);
    let mut entries = Entries::default();
    if let Some(Value::Table(rows)) = crate::config::typed::get(values, name) {
        walk(rows, depth, &mut Vec::new(), &mut entries);
    }
    entries
}

fn walk(rows: &[(String, Value)], depth: usize, above: &mut Vec<String>, entries: &mut Entries) {
    for (key, value) in rows {
        above.push(key.clone());
        if depth > 1 {
            // An entry of an outer level that is not a table declares nothing.
            if let Value::Table(inner) = value {
                walk(inner, depth - 1, above, entries);
            }
        } else if pytext::strip(&value.python_str()).is_empty() {
            entries.empty.push(above.clone());
        } else {
            entries.given.push(above.clone());
        }
        above.pop();
    }
}

/// The entries with a reason of a table of `entry = reason`, in the order of the TOML reader.
pub fn keys(values: &[(String, Value)], name: &str) -> Vec<String> {
    read(values, name)
        .given
        .into_iter()
        .filter_map(|mut keys| keys.pop())
        .collect()
}

/// The `(file, entry)` pairs with a reason of a table of tables (`SCRIPT_PLACEHOLDERS`).
pub fn pairs(values: &[(String, Value)], name: &str) -> Vec<(String, String)> {
    read(values, name)
        .given
        .into_iter()
        .filter_map(|keys| match <[String; 2]>::try_from(keys) {
            Ok([file, entry]) => Some((file, entry)),
            Err(_) => None,
        })
        .collect()
}

/// One line for each entry without a reason of the tables `names` (the tables that the caller applies).
pub fn notes(values: &[(String, Value)], names: &[&str]) -> Vec<String> {
    let mut lines = Vec::new();
    for name in names {
        for mut keys in read(values, name).empty {
            let Some(entry) = keys.pop() else { continue };
            let mut table = name.to_ascii_lowercase();
            for outer in keys {
                table = format!("{table}.\"{outer}\"");
            }
            lines.push(msg!(
                "docs.empty_reason",
                "[docs.{table}] の「{entry}」は理由が空なので適用しない。\"{entry}\" = \"理由\" の形で理由を書く",
                table = table,
                entry = entry
            ));
        }
    }
    lines
}

/// The tables that leave documents out of every check that reads the common set of documents.
pub const LEFT_OUT: [&str; 2] = ["EXEMPT", "EXEMPT_DIRS"];

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Value {
        Value::Str(value.to_string())
    }

    /// A `[docs]` with one entry of `name` whose reason is `why`.
    fn one(name: &str, depth: usize, why: &str) -> Vec<(String, Value)> {
        let mut table = Value::Table(vec![("x".to_string(), text(why))]);
        if depth == 2 {
            table = Value::Table(vec![("f.md".to_string(), table)]);
        }
        vec![(name.to_string(), table)]
    }

    #[test]
    fn every_table_of_the_defaults_is_read_here() {
        let mut declared: Vec<String> = crate::config::defaults::defaults("docs")
            .into_iter()
            .filter(|(_, value)| matches!(value, Value::Table(_)))
            .map(|(name, _)| name.to_string())
            .collect();
        let mut listed: Vec<String> = TABLES.iter().map(|(name, _)| (*name).to_string()).collect();
        declared.sort();
        listed.sort();
        assert_eq!(listed, declared);
    }

    #[test]
    fn a_reason_applies_and_an_empty_one_is_named() {
        for &(name, depth) in TABLES {
            for (why, applies) in [("why", true), ("", false), ("  ", false), ("\u{3000}", false)] {
                let values = one(name, depth, why);
                let given = if depth == 1 {
                    keys(&values, name).len()
                } else {
                    pairs(&values, name).len()
                };
                assert_eq!(given, usize::from(applies), "{name} {why:?}");
                let lines = notes(&values, &[name]);
                assert_eq!(lines.len(), usize::from(!applies), "{name} {why:?}");
                let header = if depth == 1 { "" } else { ".\"f.md\"" };
                let named = format!("[docs.{}{header}]", name.to_ascii_lowercase());
                assert!(
                    lines
                        .iter()
                        .all(|line| line.contains(&named) && line.contains("\"x\" = ")),
                    "{lines:?}"
                );
            }
        }
    }
}
