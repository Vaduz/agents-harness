//! The two forms of an exception, each with a rule name and a reason: a marker on the line itself, and an entry of
//! `[git.pre_commit] key_check_allow` for a file that cannot hold a comment. Nothing of what is written in either is
//! printed: it can hold the value.

use super::rules;

/// `harness:allow-key <rule>: <reason>`.
pub const MARKER: &str = "harness:allow-key";

/// What a marker on a line says.
#[derive(Debug, PartialEq, Eq)]
pub enum Marker {
    Allows(&'static str),
    UnknownRule,
    NoReason(&'static str),
}

fn known(name: &str) -> Option<&'static str> {
    rules::names().into_iter().find(|rule| *rule == name)
}

/// A reason says something: the closer of a comment alone does not.
fn says_something(reason: &str) -> bool {
    reason.chars().any(char::is_alphanumeric)
}

/// The markers written on `line`.
pub fn markers(line: &str) -> Vec<Marker> {
    let mut parts = line.split(MARKER);
    parts.next();
    parts
        .map(|part| {
            let part = part.trim_start();
            let end = part
                .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
                .unwrap_or(part.len());
            let (name, rest) = part.split_at(end);
            match known(name) {
                None => Marker::UnknownRule,
                Some(rule) => match rest.trim_start().strip_prefix(':') {
                    Some(reason) if says_something(reason) => Marker::Allows(rule),
                    _ => Marker::NoReason(rule),
                },
            }
        })
        .collect()
}

/// An entry of `key_check_allow` that can let a line through.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub rule: &'static str,
}

/// Why an entry of `key_check_allow` cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Not a table of `path`, `rule` and `reason`, or one of them is not a string.
    Form,
    UnknownRule,
    NoReason,
    /// No file of the commit has the path.
    NoFile,
}

fn entry(value: &toml::Value) -> Result<Entry, Fault> {
    let table = value.as_table().ok_or(Fault::Form)?;
    if table
        .keys()
        .any(|key| !["path", "rule", "reason"].contains(&key.as_str()))
    {
        return Err(Fault::Form);
    }
    let text = |key: &str| match table.get(key) {
        None => Ok(""),
        Some(value) => value.as_str().ok_or(Fault::Form),
    };
    let path = text("path")?;
    if path.is_empty() {
        return Err(Fault::Form);
    }
    let rule = known(text("rule")?).ok_or(Fault::UnknownRule)?;
    if !says_something(text("reason")?) {
        return Err(Fault::NoReason);
    }
    Ok(Entry {
        path: path.to_string(),
        rule,
    })
}

/// The entries written in the text of the settings file, each as it can be used or why not. Err if the text is not
/// TOML or the key is not an array.
pub fn entries(settings: &str) -> Result<Vec<Result<Entry, Fault>>, ()> {
    let table: toml::Table = toml::from_str(settings).map_err(|_| ())?;
    let written = table
        .get("git")
        .and_then(|git| git.get("pre_commit"))
        .and_then(|pre_commit| pre_commit.get("key_check_allow"));
    match written {
        None => Ok(Vec::new()),
        Some(value) => Ok(value.as_array().ok_or(())?.iter().map(entry).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_needs_a_known_rule_and_a_reason() {
        let allows = |line: &str| markers(line);
        assert_eq!(
            allows("x # harness:allow-key named-value: a fixed test value"),
            [Marker::Allows("named-value")]
        );
        assert_eq!(
            allows("<!-- harness:allow-key github-token: 文書の例 -->"),
            [Marker::Allows("github-token")]
        );
        for line in [
            "harness:allow-key named-value",
            "harness:allow-key named-value:",
            "<!-- harness:allow-key named-value: -->",
        ] {
            assert_eq!(allows(line), [Marker::NoReason("named-value")], "{line}");
        }
        for line in [
            "harness:allow-key: why",
            "harness:allow-key named: why",
            "harness:allow-key",
        ] {
            assert_eq!(allows(line), [Marker::UnknownRule], "{line}");
        }
        assert!(allows("an ordinary line").is_empty());
    }

    #[test]
    fn an_entry_needs_a_path_a_known_rule_and_a_reason() {
        let read = |text: &str| entries(&format!("[git.pre_commit]\nkey_check_allow = [{text}]\n"));
        assert_eq!(
            read(r#"{ path = "a.json", rule = "named-value", reason = "test data" }"#),
            Ok(vec![Ok(Entry {
                path: "a.json".to_string(),
                rule: "named-value"
            })])
        );
        let fault = |text: &str| read(text).unwrap().pop().unwrap().unwrap_err();
        assert_eq!(fault(r#"{ path = "a", rule = "named-value" }"#), Fault::NoReason);
        assert_eq!(
            fault(r#"{ path = "a", rule = "named-value", reason = " " }"#),
            Fault::NoReason
        );
        assert_eq!(
            fault(r#"{ path = "a", rule = "any", reason = "r" }"#),
            Fault::UnknownRule
        );
        assert_eq!(fault(r#"{ rule = "named-value", reason = "r" }"#), Fault::Form);
        assert_eq!(
            fault(r#"{ path = "a", rule = "named-value", reason = "r", line = 3 }"#),
            Fault::Form
        );
        assert_eq!(fault(r#""a.json""#), Fault::Form);
        assert_eq!(entries(""), Ok(Vec::new()));
        assert_eq!(entries("[git.pre_commit]\nkey_check_allow = 1\n"), Err(()));
        assert_eq!(entries("[git"), Err(()));
    }
}
