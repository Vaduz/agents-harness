//! The shape of the tables of `guard-cases`: reads the decision table file into rows that can be run.

use super::interpolate::{GuardValues, expand};
use super::{BashCase, Cases, DECISIONS, Owner, OwnerCase, OwnerConfig};
use crate::msg;

/// The keys that can be written at the top level of the decision table file.
const TOP_KEYS: &[&str] = &["owner_config", "config", "codex", "owner"];
/// The keys that can be written in a row (`[[config]]`, `[[codex]]` and `[[owner]]`).
const BASH_KEYS: &[&str] = &["expect", "command"];
const OWNER_KEYS: &[&str] = &["expect", "owner", "command", "description", "config"];

/// Checks the shape of the tables and builds them into a form that can be run. If there are errors, all of them are
/// returned together (stopping midway through a run would not show which row is wrong, so they are checked first).
///
/// The checks are these stages, in order (the order of the errors follows it): the keys at the top level
/// (`unknown_top_keys`); `owner_config`; the rows of `[[config]]` and `[[codex]]` (`bash_cases`); the rows of `[[owner]]`
/// (`owner_cases`). A row is kept only when it had no error.
pub(super) fn shape(table: &toml::Table, guard: &GuardValues) -> Result<Cases, Vec<String>> {
    let mut shaper = Shaper::new(table, guard);
    shaper.unknown_top_keys();
    let top = shaper.owner_config();
    let cases = Cases {
        config: shaper.bash_cases("config"),
        codex: shaper.bash_cases("codex"),
        owner: shaper.owner_cases(&top),
    };
    if shaper.problems.is_empty() {
        Ok(cases)
    } else {
        Err(shaper.problems)
    }
}

/// The state of the top-level `owner_config`.
#[derive(Debug, PartialEq)]
enum TopConfig {
    /// Not written.
    Unwritten,
    /// Written, but it has an error (the error is already added).
    Invalid,
    /// Written and read.
    Read(OwnerConfig),
}

impl OwnerConfig {
    /// Replaces the interpolations of `text` and reads its `[guard] db_owner_marker` (empty if missing or not a string).
    /// The errors are turned into messages by `expand_problem` (the interpolation) and `toml_problem` (not TOML).
    fn read(
        text: &str,
        guard: &GuardValues,
        expand_problem: impl FnOnce(String) -> String,
        toml_problem: impl FnOnce(String) -> String,
    ) -> Result<OwnerConfig, String> {
        let toml = expand(text, guard).map_err(expand_problem)?;
        let parsed = toml
            .parse::<toml::Table>()
            .map_err(|err| toml_problem(crate::reasons::toml_error(&err, &toml)))?;
        let marker = parsed
            .get("guard")
            .and_then(|guard| guard.get("db_owner_marker"))
            .and_then(|marker| marker.as_str())
            .unwrap_or_default()
            .to_string();
        Ok(OwnerConfig { toml, marker })
    }
}

/// Shapes one decision table, collecting the errors.
struct Shaper<'a> {
    table: &'a toml::Table,
    guard: &'a GuardValues,
    problems: Vec<String>,
}

impl<'a> Shaper<'a> {
    fn new(table: &'a toml::Table, guard: &'a GuardValues) -> Self {
        Shaper {
            table,
            guard,
            problems: Vec::new(),
        }
    }

    /// The value of a read, or None with the error added.
    fn take<T>(&mut self, read: Result<T, String>) -> Option<T> {
        read.map_err(|problem| self.problems.push(problem)).ok()
    }

    /// Adds an error for each key at the top level that is not one of `TOP_KEYS`.
    fn unknown_top_keys(&mut self) {
        for key in self.table.keys() {
            if !TOP_KEYS.contains(&key.as_str()) {
                self.problems.push(msg!(
                    "guard_cases.unknown_top_key",
                    "{key} は知らないキー（owner_config・config・codex・owner のどれか）",
                    key = key
                ));
            }
        }
    }

    /// The top-level `owner_config` after the interpolations, with its `db_owner_marker`. An error is added when it has
    /// one.
    fn owner_config(&mut self) -> TopConfig {
        let Some(value) = self.table.get("owner_config") else {
            return TopConfig::Unwritten;
        };
        let read = match value {
            toml::Value::String(text) => OwnerConfig::read(
                text,
                self.guard,
                |why| format!("owner_config: {why}"),
                |why| {
                    msg!(
                        "guard_cases.owner_config_not_toml",
                        "owner_config を TOML として読めない: {why}",
                        why = why
                    )
                },
            ),
            other => Err(msg!(
                "guard_cases.owner_config_not_string",
                "owner_config が文字列でない: {value}",
                value = shown(other)
            )),
        };
        match self.take(read) {
            Some(config) => TopConfig::Read(config),
            None => TopConfig::Invalid,
        }
    }

    /// The rows of `[[config]]` or `[[codex]]` (`name`) that had no error. The errors of the other rows are added.
    fn bash_cases(&mut self, name: &str) -> Vec<BashCase> {
        self.cases(name, BASH_KEYS, |shaper, row| {
            let expect = shaper.take(row.expect());
            let command = shaper.take(row.text("command"));
            Some(BashCase {
                expect: expect?,
                command: command?,
            })
        })
    }

    /// The rows of `[[owner]]` that had no error. A row without its own `config` takes the top-level `owner_config`
    /// (`top`; when it was written with an error, the error is already added).
    fn owner_cases(&mut self, top: &TopConfig) -> Vec<OwnerCase> {
        self.cases("owner", OWNER_KEYS, |shaper, row| {
            let expect = shaper.take(row.expect());
            let owner = shaper.take(row.owner());
            let command = shaper.take(row.text("command"));
            let description = shaper.take(row.description());
            let config = shaper.take(row.config(top)).flatten();
            Some(OwnerCase {
                expect: expect?,
                owner: owner?,
                config: config?,
                command: command?,
                description: description?,
            })
        })
    }

    /// The rows of the array of tables `name` that `build` made without any error being added (for each row, the keys
    /// outside `known` are added as errors first).
    fn cases<T>(&mut self, name: &str, known: &[&str], build: impl Fn(&mut Self, &Row<'a>) -> Option<T>) -> Vec<T> {
        let mut cases = Vec::new();
        for (index, table) in self.rows(name) {
            let row = Row {
                table,
                label: format!("{name}[{index}]"),
                guard: self.guard,
            };
            let before = self.problems.len();
            self.problems.extend(row.unknown_keys(known));
            let built = build(self, &row);
            if self.problems.len() == before
                && let Some(case) = built
            {
                cases.push(case);
            }
        }
        cases
    }

    /// Lists the rows of an array of tables (`[[name]]`) as (number, row). If it is not an array of tables, it adds an
    /// error and returns an empty list.
    fn rows(&mut self, name: &str) -> Vec<(usize, &'a toml::Table)> {
        let Some(value) = self.table.get(name) else {
            return Vec::new();
        };
        let Some(items) = value.as_array() else {
            self.problems.push(msg!(
                "guard_cases.not_table_array",
                "{name} が表の配列（[[{name}]]）でない: {value}",
                name = name,
                value = shown(value)
            ));
            return Vec::new();
        };
        let mut out = Vec::new();
        for (index, item) in items.iter().enumerate() {
            match item.as_table() {
                Some(row) => out.push((index, row)),
                None => self.problems.push(msg!(
                    "guard_cases.not_table",
                    "{name}[{index}] が表でない: {value}",
                    name = name,
                    index = index,
                    value = shown(item)
                )),
            }
        }
        out
    }
}

/// One row of an array of tables, with the label that names it in the errors (`config[0]`). Each field is read into its
/// value, or into the error text.
struct Row<'a> {
    table: &'a toml::Table,
    label: String,
    guard: &'a GuardValues,
}

impl Row<'_> {
    /// The errors for the keys of the row that are not in `known`.
    fn unknown_keys(&self, known: &[&str]) -> Vec<String> {
        self.table
            .keys()
            .filter(|key| !known.contains(&key.as_str()))
            .map(|key| {
                msg!(
                    "guard_cases.unknown_key",
                    "{label} の {key} は知らないキー（{value} のどれか）",
                    label = self.label,
                    key = key,
                    value = known.join(&msg!("guard_cases.list_separator", "・"))
                )
            })
            .collect()
    }

    /// Reads the field `key` with `read`. The error when the field is missing, or the one `read` returns.
    fn field<T>(&self, key: &str, read: impl FnOnce(&toml::Value) -> Result<T, String>) -> Result<T, String> {
        match self.table.get(key) {
            None => Err(msg!(
                "guard_cases.missing_key",
                "{label} に {key} が無い",
                label = self.label,
                key = key
            )),
            Some(value) => read(value),
        }
    }

    /// Reads the string field `key` with `read`. The error when the field is missing or not a string.
    fn string_field<T>(&self, key: &str, read: impl FnOnce(&str) -> Result<T, String>) -> Result<T, String> {
        self.field(key, |value| match value {
            toml::Value::String(text) => read(text),
            other => Err(msg!(
                "guard_cases.key_not_string",
                "{label} の {key} が文字列でない: {value}",
                label = self.label,
                key = key,
                value = shown(other)
            )),
        })
    }

    /// The error of the interpolations in the field `key`.
    fn key_problem(&self, key: &str, why: String) -> String {
        msg!(
            "guard_cases.key_problem",
            "{label} の {key}: {why}",
            label = self.label,
            key = key,
            why = why
        )
    }

    /// Reads a string field and replaces the interpolations.
    fn text(&self, key: &str) -> Result<String, String> {
        self.string_field(key, |text| {
            expand(text, self.guard).map_err(|why| self.key_problem(key, why))
        })
    }

    /// The `expect` of a row: `allow`, `ask` or `deny`.
    fn expect(&self) -> Result<String, String> {
        self.field("expect", |value| match value {
            toml::Value::String(text) if DECISIONS.contains(&text.as_str()) => Ok(text.clone()),
            other => Err(msg!(
                "guard_cases.bad_expect",
                "{label} の expect が allow・ask・deny のどれでもない: {value}",
                label = self.label,
                value = shown(other)
            )),
        })
    }

    /// The `owner` of an owner row: `true`, `false` or `"other"`.
    fn owner(&self) -> Result<Owner, String> {
        self.field("owner", |value| match value {
            toml::Value::Boolean(true) => Ok(Owner::Here),
            toml::Value::Boolean(false) => Ok(Owner::Absent),
            toml::Value::String(text) if text == "other" => Ok(Owner::Other),
            other => Err(msg!(
                "guard_cases.bad_owner",
                "{label} の owner が true・false・\"other\" のどれでもない: {value}",
                label = self.label,
                value = shown(other)
            )),
        })
    }

    /// The `description` of an owner row (a string, not replaced).
    fn description(&self) -> Result<String, String> {
        self.field("description", |value| match value {
            toml::Value::String(text) => Ok(text.clone()),
            other => Err(msg!(
                "guard_cases.description_not_string",
                "{label} の description が文字列でない: {value}",
                label = self.label,
                value = shown(other)
            )),
        })
    }

    /// The TOML placed in the temporary repository of an owner row: the row's own `config` if written, otherwise the
    /// top-level `owner_config` (`top`). `Ok(None)` when `owner_config` was written with an error (it is already added,
    /// so no error is added for the row).
    fn config(&self, top: &TopConfig) -> Result<Option<OwnerConfig>, String> {
        if self.table.contains_key("config") {
            return self
                .string_field("config", |text| {
                    OwnerConfig::read(
                        text,
                        self.guard,
                        |why| self.key_problem("config", why),
                        |why| {
                            msg!(
                                "guard_cases.config_not_toml",
                                "{label} の config を TOML として読めない: {why}",
                                label = self.label,
                                why = why
                            )
                        },
                    )
                })
                .map(Some);
        }
        match top {
            TopConfig::Read(config) => Ok(Some(config.clone())),
            TopConfig::Invalid => Ok(None),
            TopConfig::Unwritten => Err(msg!(
                "guard_cases.no_config",
                "{label} に config が無く、owner_config も無い",
                label = self.label
            )),
        }
    }
}

/// A value shown in an error message (a string is quoted in JSON notation).
fn shown(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => serde_json::to_string(text).unwrap_or_default(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::interpolate::tests::guard;
    use super::*;

    fn table(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    /// A row named `owner[0]` made of `text`.
    fn row<'a>(table: &'a toml::Table, values: &'a GuardValues) -> Row<'a> {
        Row {
            table,
            label: "owner[0]".to_string(),
            guard: values,
        }
    }

    /// Asserts that `read` is exactly one error that contains `part`.
    fn assert_problem<T: std::fmt::Debug>(read: Result<T, String>, part: &str, what: &str) {
        assert!(read.as_ref().is_err_and(|why| why.contains(part)), "{what}: {read:?}");
    }

    #[test]
    fn unknown_top_keys_reports_only_the_keys_outside_the_list() {
        let values = guard("");
        let known = table("owner_config = \"\"\nconfig = []\ncodex = []\nowner = []\n");
        let mut shaper = Shaper::new(&known, &values);
        shaper.unknown_top_keys();
        assert!(shaper.problems.is_empty(), "{:?}", shaper.problems);
        let stray = table("stray = 1\n");
        let mut shaper = Shaper::new(&stray, &values);
        shaper.unknown_top_keys();
        assert_eq!(shaper.problems.len(), 1, "{:?}", shaper.problems);
        assert!(shaper.problems[0].contains("stray"), "{:?}", shaper.problems);
    }

    #[test]
    fn owner_config_reads_a_toml_string_and_reports_the_rest() {
        let values = guard("");
        let empty = table("");
        let mut shaper = Shaper::new(&empty, &values);
        assert_eq!(shaper.owner_config(), TopConfig::Unwritten);
        assert!(shaper.problems.is_empty(), "{:?}", shaper.problems);
        let text = table("owner_config = \"[guard]\\ndb_owner_marker = 'm.json'\\n\"\n");
        let mut shaper = Shaper::new(&text, &values);
        assert_eq!(
            shaper.owner_config(),
            TopConfig::Read(OwnerConfig {
                toml: "[guard]\ndb_owner_marker = 'm.json'\n".to_string(),
                marker: "m.json".to_string()
            })
        );
        assert!(shaper.problems.is_empty(), "{:?}", shaper.problems);
        for (text, part) in [
            ("owner_config = 1\n", "文字列でない"),
            ("owner_config = \"[guard\"\n", "TOML として読めない"),
            ("owner_config = \"${guard.no_such_key}\"\n", "owner_config: "),
        ] {
            let parsed = table(text);
            let mut shaper = Shaper::new(&parsed, &values);
            assert_eq!(shaper.owner_config(), TopConfig::Invalid, "{text}");
            assert!(
                shaper.problems.len() == 1 && shaper.problems[0].contains(part),
                "{text}: {:?}",
                shaper.problems
            );
        }
    }

    #[test]
    fn bash_cases_keeps_the_rows_without_errors_only() {
        let values = guard("irreversible_scripts = [\"deploy\"]\n");
        let good = table("[[config]]\nexpect = \"ask\"\ncommand = \"run ${guard.irreversible_scripts[0]}\"\n");
        let mut shaper = Shaper::new(&good, &values);
        let cases = shaper.bash_cases("config");
        assert!(shaper.problems.is_empty(), "{:?}", shaper.problems);
        assert_eq!(cases.len(), 1);
        assert_eq!(
            (cases[0].expect.as_str(), cases[0].command.as_str()),
            ("ask", "run deploy")
        );
        // The other name is not read, and a row with an error is not kept (the second row has two errors).
        let mixed = table(
            "[[config]]\nexpect = \"ask\"\ncommand = \"x\"\n[[config]]\nexpect = \"maybe\"\nstray = 1\n[[codex]]\nexpect = \"deny\"\ncommand = \"y\"\n",
        );
        let mut shaper = Shaper::new(&mixed, &values);
        let cases = shaper.bash_cases("config");
        assert_eq!(cases.len(), 1);
        assert_eq!(shaper.problems.len(), 3, "{:?}", shaper.problems);
        assert!(
            shaper.problems.iter().all(|line| line.contains("config[1]")),
            "{:?}",
            shaper.problems
        );
    }

    #[test]
    fn owner_accepts_true_false_and_other_only() {
        let values = guard("");
        for (text, expected) in [
            ("owner = true\n", Owner::Here),
            ("owner = false\n", Owner::Absent),
            ("owner = \"other\"\n", Owner::Other),
        ] {
            let parsed = table(text);
            assert_eq!(row(&parsed, &values).owner(), Ok(expected), "{text}");
        }
        for (text, part) in [
            ("", "owner が無い"),
            ("owner = \"here\"\n", "\"here\""),
            ("owner = 1\n", "のどれでもない: 1"),
        ] {
            let parsed = table(text);
            assert_problem(row(&parsed, &values).owner(), part, text);
        }
    }

    #[test]
    fn description_requires_a_string_and_keeps_it_as_written() {
        let values = guard("");
        let parsed = table("description = \"${guard.name}\"\n");
        assert_eq!(row(&parsed, &values).description(), Ok("${guard.name}".to_string()));
        for (text, part) in [("", "description が無い"), ("description = 1\n", "文字列でない")] {
            let parsed = table(text);
            assert_problem(row(&parsed, &values).description(), part, text);
        }
    }

    #[test]
    fn config_takes_the_row_then_the_top_level_and_otherwise_reports() {
        let values = guard("");
        let top = OwnerConfig {
            toml: "[guard]\n".to_string(),
            marker: String::new(),
        };
        let own = table("config = \"[guard]\\ndb_owner_marker = 'a'\\n\"\n");
        assert_eq!(
            row(&own, &values).config(&TopConfig::Read(top.clone())),
            Ok(Some(OwnerConfig {
                toml: "[guard]\ndb_owner_marker = 'a'\n".to_string(),
                marker: "a".to_string()
            }))
        );
        let none = table("");
        assert_eq!(
            row(&none, &values).config(&TopConfig::Read(top.clone())),
            Ok(Some(top.clone()))
        );
        // owner_config was written but had an error: no second error is added for the row.
        assert_eq!(row(&none, &values).config(&TopConfig::Invalid), Ok(None));
        let cases = [
            (table(""), TopConfig::Unwritten, "owner_config も無い"),
            (table("config = 1\n"), TopConfig::Read(top.clone()), "文字列でない"),
            (
                table("config = \"[guard\"\n"),
                TopConfig::Read(top.clone()),
                "TOML として読めない",
            ),
        ];
        for (parsed, top, part) in cases {
            assert_problem(row(&parsed, &values).config(&top), part, &parsed.to_string());
        }
    }
}
