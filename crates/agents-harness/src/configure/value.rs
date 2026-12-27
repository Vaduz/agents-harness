//! Reading the value given for a key, and checking it against the key's type.
//!
//! The value is read as TOML (`true`, `6`, `"ja"`, `[".env"]`). A key whose default is a string also takes a bare word (`opus`, or a
//! whole command line such as `--model sonnet --effort high`), which is read as the string. The type check is the reading rule of the
//! settings itself (`config::coerce`), so a value that is accepted here is one the settings read back as written, and a value they would
//! fall back from is refused here with the reason.

use super::keys::Key;
use crate::config::coerce::coerce_table;
use crate::config::defaults;
use crate::config::value::Value;
use crate::msg;

/// Reads `text` as the value of `key`. Fails with the reason when the text is not a value of the key's type.
pub fn parse(key: &Key, text: &str) -> Result<toml::Value, String> {
    if matches!(key.default, Value::Table(_)) {
        return Err(msg!(
            "configure.table_key",
            "{spec} は表のキーで、この下位コマンドでは書けない。設定のファイルを手で編集する",
            spec = key.spec()
        ));
    }
    let read = toml::from_str::<toml::Table>(&format!("x = {text}"))
        .ok()
        .and_then(|mut table| table.remove("x"));
    let value = match (read, &key.default) {
        // A string key takes the text as it is when it is not a quoted string (a bare word, or a number or a word of TOML such as
        // `true` that is meant as text).
        (Some(toml::Value::String(text)), Value::Str(_)) => toml::Value::String(text),
        (Some(other), Value::Str(_)) if is_tristate(key) => other,
        (_, Value::Str(_)) => toml::Value::String(text.to_string()),
        (Some(value), _) => value,
        (None, default) => {
            return Err(msg!(
                "configure.not_toml",
                "{spec} の値 {text} を TOML の値として読めない（{kind}で書く）",
                spec = key.spec(),
                text = text,
                kind = kind(default)
            ));
        }
    };
    check(key, &value)?;
    Ok(value)
}

/// How a value of the type of `default` is written.
fn kind(default: &Value) -> String {
    match default {
        Value::Bool(_) => msg!("configure.kind_bool", "true か false"),
        Value::Int(_) => msg!("configure.kind_int", "整数"),
        Value::Float(_) => msg!("configure.kind_float", "小数"),
        Value::List(_) | Value::Set(_) => msg!("configure.kind_array", "配列（[\"a\", \"b\"] の形）"),
        Value::Str(_) | Value::Table(_) => msg!("configure.kind_str", "引用符で囲んだ文字列"),
    }
}

/// Whether the key takes `true` / `false` / `"auto"` (`node.enabled`): the only string key that also takes a bool.
fn is_tristate(key: &Key) -> bool {
    crate::config::paths::TRISTATE_PATHS.contains(&key.spec().as_str())
}

/// Checks that the settings would read `value` as the key's type, with the reading rule of `config::coerce`. A list or a set must be
/// written as an array: the settings turn a string into its characters, which is never what is meant here.
pub fn check(key: &Key, value: &toml::Value) -> Result<(), String> {
    if matches!(key.default, Value::List(_) | Value::Set(_)) && !value.is_array() {
        return Err(msg!(
            "configure.need_array",
            "{spec} は一覧のキー。[\"a\", \"b\"] の形で書く",
            spec = key.spec()
        ));
    }
    let mut section = toml::Table::new();
    insert_path(&mut section, &key.path, value.clone());
    let (_, problems) = coerce_table(&section, &defaults::defaults(key.section), key.section);
    if !problems.is_empty() {
        return Err(problems.join(&msg!("config.list_separator", "・")));
    }
    languages(key, value)
}

/// The language of the repository is one of the languages the harness has (`Lang::ALL`); the settings read any string, and an unknown
/// language would be passed over without a word.
fn languages(key: &Key, value: &toml::Value) -> Result<(), String> {
    let codes: Vec<&str> = crate::i18n::Lang::ALL.iter().map(|lang| lang.code()).collect();
    match value.as_str() {
        Some(text) if key.spec() == "language.repository" && !codes.contains(&text) => Err(msg!(
            "configure.one_of",
            "{spec} は {choices} のどれか",
            spec = key.spec(),
            choices = codes.join(&msg!("config.list_separator", "・"))
        )),
        _ => Ok(()),
    }
}

/// Puts `value` at `path` (`a.b`) in `table`, making the tables in between.
pub fn insert_path(table: &mut toml::Table, path: &str, value: toml::Value) {
    match path.split_once('.') {
        Some((head, rest)) => {
            let inner = table
                .entry(head.to_string())
                .or_insert_with(|| toml::Value::Table(toml::Table::new()));
            if let toml::Value::Table(inner) = inner {
                insert_path(inner, rest, value);
            }
        }
        None => {
            table.insert(path.to_string(), value);
        }
    }
}

/// Removes the value at `path` from `table`, if there is one.
pub fn remove_path(table: &mut toml::Table, path: &str) {
    match path.split_once('.') {
        Some((head, rest)) => {
            if let Some(toml::Value::Table(inner)) = table.get_mut(head) {
                remove_path(inner, rest);
            }
        }
        None => {
            table.remove(path);
        }
    }
}

/// The TOML text of a value, in the form the template writes (a string like a JSON string, a list on one line).
pub fn literal(value: &toml::Value) -> String {
    Value::from_toml(value).toml_inline()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configure::keys::resolve;

    fn parsed(spec: &str, text: &str) -> Result<toml::Value, String> {
        parse(&resolve(spec).unwrap(), text)
    }

    // A value of the key's type is read; a value the settings would fall back from is refused. Each failing example is paired with
    // the passing one of the same key.
    #[test]
    fn values_follow_the_type_of_the_key() {
        assert_eq!(parsed("launch.max_workers", "6"), Ok(toml::Value::Integer(6)));
        let why = parsed("launch.max_workers", "abc").unwrap_err();
        assert!(why.contains("launch.max_workers") && why.contains("整数"), "{why}");
        assert!(parsed("launch.max_workers", "true").is_err());
        assert_eq!(parsed("harness.auto_update", "false"), Ok(toml::Value::Boolean(false)));
        assert!(parsed("harness.auto_update", "no").unwrap_err().contains("TOML"));
        assert!(parsed("harness.auto_update", "1").is_err());
        assert_eq!(
            parsed("language.repository", "ja"),
            Ok(toml::Value::String("ja".to_string()))
        );
        assert_eq!(
            parsed("language.repository", "\"en\""),
            Ok(toml::Value::String("en".to_string()))
        );
        // The language is one the harness has: the failing example is a language it does not have.
        let why = parsed("language.repository", "fr").unwrap_err();
        assert!(why.contains("ja") && why.contains("en"), "{why}");
    }

    #[test]
    fn a_string_key_takes_a_command_line_as_text() {
        let flags = "--model sonnet --effort high";
        assert_eq!(
            parsed("launch.worker_flags", flags),
            Ok(toml::Value::String(flags.to_string()))
        );
        // A word that TOML would read as another type is still text for a string key; the failing example is the same word for a bool key.
        assert_eq!(
            parsed("launch.worker_flags", "true"),
            Ok(toml::Value::String("true".to_string()))
        );
        assert_eq!(
            parsed("launch.worker_flags", "42"),
            Ok(toml::Value::String("42".to_string()))
        );
        assert!(parsed("harness.auto_update", "yes").is_err());
    }

    #[test]
    fn a_list_key_needs_an_array() {
        assert_eq!(
            parsed("launch.worker_copy_files", "[\".env\", \".env.local\"]"),
            Ok(toml::Value::Array(vec![
                toml::Value::String(".env".to_string()),
                toml::Value::String(".env.local".to_string())
            ]))
        );
        assert!(
            parsed("launch.worker_copy_files", "\".env\"")
                .unwrap_err()
                .contains("一覧")
        );
    }

    #[test]
    fn a_tristate_key_takes_a_bool_or_auto() {
        assert_eq!(parsed("node.enabled", "true"), Ok(toml::Value::Boolean(true)));
        assert_eq!(
            parsed("node.enabled", "auto"),
            Ok(toml::Value::String("auto".to_string()))
        );
        assert!(parsed("node.enabled", "maybe").is_err());
    }

    #[test]
    fn a_table_key_is_refused() {
        let why = parsed("guard.docs", "{ a = 1 }").unwrap_err();
        assert!(why.contains("guard.docs"), "{why}");
    }

    #[test]
    fn literals_are_written_as_the_template_writes_them() {
        assert_eq!(literal(&toml::Value::Integer(6)), "6");
        assert_eq!(literal(&toml::Value::Boolean(false)), "false");
        assert_eq!(literal(&toml::Value::String("a \"b\"".to_string())), "\"a \\\"b\\\"\"");
        assert_eq!(
            literal(&toml::Value::Array(vec![toml::Value::String(".env".to_string())])),
            "[\".env\"]"
        );
    }

    #[test]
    fn paths_are_put_and_removed_through_nested_tables() {
        let mut table = toml::Table::new();
        insert_path(&mut table, "pre_commit.enabled", toml::Value::Boolean(true));
        assert_eq!(table["pre_commit"]["enabled"], toml::Value::Boolean(true));
        remove_path(&mut table, "pre_commit.enabled");
        assert!(table["pre_commit"].as_table().unwrap().is_empty());
        // The failing example: removing what is not there changes nothing.
        remove_path(&mut table, "other.key");
        assert_eq!(table.len(), 1);
    }
}
