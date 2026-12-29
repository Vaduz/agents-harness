//! The language guard of Node: whether the Node tools may be run, which runner they run with, and where they live (→
//! src/agents_harness/docs/languages.md#言語ガードとツール).
//!
//! The Node tools (the templates in `src/agents_harness/` and `.config/`) are not run if the target repository does not have that language. If they are
//! run when it is absent, the checkers return "failure" instead of "not applicable", and a repository just created from the template turns fully red. Hooks also
//! use the same decision and pass silently when it is absent. The decision is closed in this one place, so doctor and the hooks never disagree
//! (`enabled`, `runner`).
//!
//! `root` is taken as an argument so that doctor can apply the same decision to a temporary repository (a temporary directory with a package.json placed in it).
//! The settings themselves (`[node] enabled`, `[linters]`) are read from `.config/agent-harness.toml` of the target repository.

use std::path::Path;

use crate::config::{self, defaults, value::Value};
use crate::msg;

/// A mark for each language. When `enabled = "auto"`, if any of these exists, "that language is present".
pub const MARKERS: &[(&str, &[&str])] = &[("node", &["package.json"])];

/// The locations of the tools of that language (relative to the repository root; a trailing `/` means a directory). This list is the source of truth, and the things a
/// derived repository that does not use that language does not have (→ src/agents_harness/docs/languages.md#道具の置き場は消される前提で書く). A reference to a location that has been
/// removed is not required to exist by the document checks. If the location remains, it is required as before, so renaming
/// a file inside it makes the check fail.
pub const PLACES: &[(&str, &[&str])] = &[(
    "node",
    &[
        concat!(crate::data::package_dir!(), "/code/"),
        concat!(crate::data::package_dir!(), "/deps/"),
        concat!(crate::data::package_dir!(), "/_lib/"),
        "tests/package.json",
        "tests/bun.lock",
        concat!(crate::data::package_dir!(), "/package.fragment.json"),
        ".config/eslint.config.mjs",
        ".config/prettier.json",
        ".config/prettierignore",
        "tsconfig.json",
        "bunfig.toml",
    ],
)];

/// lockfile → runner. Looked at from the top in order when `runner = "auto"`.
pub const NODE_LOCKFILES: &[(&str, &str)] = &[
    ("bun.lock", "bun"),
    ("bun.lockb", "bun"),
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("package-lock.json", "npm"),
];
pub const DEFAULT_NODE_RUNNER: &str = "npm";

fn table<'a>(rows: &'a [(&str, &'a [&str])], language: &str) -> &'a [&'a str] {
    rows.iter()
        .find(|(name, _)| *name == language)
        .map_or(&[], |(_, items)| items)
}

/// The settings of that language (only node for now).
pub fn settings(language: &str) -> Result<Vec<(String, Value)>, String> {
    if language != "node" {
        return Err(unknown_language(language));
    }
    Ok(config::section::values("node", &defaults::defaults("node")))
}

fn setting_text(values: &[(String, Value)], name: &str) -> String {
    config::typed::python_text(values, name).to_lowercase()
}

/// How `[node] enabled` is written: `false` is `Off`, `true` is `On` and anything else (`auto`, or a value that is not
/// one of the two) is `Auto`. Compared as Python's `str()` in lower case, so `"FALSE"` is `Off` and `0` is `Auto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Off,
    On,
    Auto,
}

/// How `[<language>] enabled` is written. doctor reads it through here, to tell a language that the setting turns off
/// or forces on from one that `auto` finds absent or present.
pub fn switch(language: &str) -> Result<Switch, String> {
    Ok(switch_of(&settings(language)?))
}

fn switch_of(values: &[(String, Value)]) -> Switch {
    match setting_text(values, "ENABLED").as_str() {
        "false" => Switch::Off,
        "true" => Switch::On,
        _ => Switch::Auto,
    }
}

fn unknown_language(language: &str) -> String {
    msg!("languages.unknown", "知らない言語: {language}", language = language)
}

/// Whether the tools of that language may be run. Returns (allowed or not, reason). The reason is put into evidence by doctor as it is (to show people
/// "why it is not applicable").
pub fn enabled(language: &str, root: &Path) -> Result<(bool, String), String> {
    let switch = switch(language)?;
    if switch == Switch::Off {
        return Ok((
            false,
            msg!(
                "languages.disabled",
                "[{language}] enabled = false（設定で無効）",
                language = language
            ),
        ));
    }
    let markers = table(MARKERS, language);
    let found: Vec<&str> = markers
        .iter()
        .copied()
        .filter(|name| root.join(name).exists())
        .collect();
    if switch == Switch::On {
        return Ok(match found.first() {
            Some(first) => (
                true,
                msg!(
                    "languages.forced_with_marker",
                    "[{language}] enabled = true（{marker} もある）",
                    language = language,
                    marker = first
                ),
            ),
            None => (
                true,
                msg!(
                    "languages.forced_without_marker",
                    "[{language}] enabled = true（{markers} は無い）",
                    language = language,
                    markers = markers.join("/")
                ),
            ),
        });
    }
    Ok(match found.first() {
        Some(first) => (
            true,
            msg!("languages.auto_found", "auto: {marker} がある", marker = first),
        ),
        None => (
            false,
            msg!(
                "languages.auto_missing",
                "auto: {markers} が無い",
                markers = markers.join("/")
            ),
        ),
    })
}

/// The runner of that language. If `auto`, decided by the kind of lockfile.
pub fn runner(language: &str, root: &Path) -> Result<String, String> {
    if language != "node" {
        return Err(unknown_language(language));
    }
    let value = setting_text(&settings(language)?, "RUNNER");
    if !value.is_empty() && value != "auto" {
        return Ok(value);
    }
    Ok(NODE_LOCKFILES
        .iter()
        .find(|(name, _)| root.join(name).exists())
        .map_or(DEFAULT_NODE_RUNNER, |(_, found)| found)
        .to_string())
}

/// The set of checks run inside the language guard.
pub fn checks(language: &str) -> Result<Vec<Value>, String> {
    Ok(match config::typed::get(&settings(language)?, "CHECKS") {
        Some(Value::List(items)) => items.clone(),
        Some(Value::Set(items)) => items.iter().map(|item| Value::Str(item.clone())).collect(),
        _ => Vec::new(),
    })
}

/// The entries of `[node.commands]` as written (check name → value), in the order written. A value that is not a string
/// is returned as it is (doctor's T04 reports it).
pub fn command_entries(language: &str) -> Result<Vec<(String, Value)>, String> {
    Ok(match config::typed::get(&settings(language)?, "COMMANDS") {
        Some(Value::Table(entries)) => entries.clone(),
        _ => Vec::new(),
    })
}

/// The shell command registered for the check `name` of that language. None when nothing is registered, or when the
/// value is not a non-empty string (that is a spelling mistake that doctor reports, not a command).
pub fn command(language: &str, name: &str) -> Option<String> {
    command_entries(language)
        .ok()?
        .into_iter()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| match value {
            Value::Str(text) if !text.trim().is_empty() => Some(text),
            _ => None,
        })
}

/// The tool locations that have been removed. If `language` is omitted, all languages are looked at.
///
/// The trigger is a fact about the clone, not the settings (`enabled`). The harness repository places no `package.json` at its root, so
/// `enabled = "auto"` falls to the false side, but all the tools are present. Deciding by the settings would treat tools that exist as
/// "absent" (→ src/agents_harness/docs/languages.md#道具の置き場は消される前提で書く).
pub fn missing_places(root: &Path, language: Option<&str>) -> Vec<&'static str> {
    PLACES
        .iter()
        .filter(|(name, _)| language.is_none_or(|language| *name == language))
        .flat_map(|(_, places)| places.iter().copied())
        .filter(|place| !root.join(place.trim_end_matches('/')).exists())
        .collect()
}

/// Whether a path relative to the repository root belongs to any of the given locations (a directory is looked at by prefix, a file by exact match.
/// The forms of matching are not increased).
pub fn is_under(places: &[&str], token: &str) -> bool {
    places.iter().any(|place| {
        if place.ends_with('/') {
            token.starts_with(place)
        } else {
            token == *place
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_under_uses_prefix_for_dirs() {
        assert!(is_under(&["a/"], "a/b"));
        assert!(!is_under(&["a"], "a/b"));
        assert!(is_under(&["a"], "a"));
    }

    /// `[node] enabled` is compared as Python's `str()` in lower case: `false` / `"FALSE"` is `Off`, `true` / `"True"`
    /// is `On`, and a value that is neither (`0`, `"x"`, a list) or no value is `Auto`.
    #[test]
    fn switch_of_reads_the_written_value_as_lower_case_text() {
        let of = |value: Option<Value>| {
            let entries: Vec<(&str, Value)> = value.map(|value| ("ENABLED", value)).into_iter().collect();
            switch_of(&crate::test_support::values_of("node", &entries))
        };
        assert_eq!(of(Some(Value::Bool(false))), Switch::Off);
        assert_eq!(of(Some(Value::str("FALSE"))), Switch::Off);
        assert_eq!(of(Some(Value::Bool(true))), Switch::On);
        assert_eq!(of(Some(Value::str("True"))), Switch::On);
        assert_eq!(of(Some(Value::Int(0))), Switch::Auto);
        assert_eq!(of(Some(Value::str("x"))), Switch::Auto);
        assert_eq!(of(Some(Value::List(vec![Value::str("a")]))), Switch::Auto);
        assert_eq!(of(None), Switch::Auto);
    }
}
