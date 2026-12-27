//! Code size: which languages have their code size measured, and the limits it is judged by (the size of a file, the
//! length of a function, the number of arguments of a function).

use std::path::Path;

use crate::config::{self, defaults, typed, value::Value};

/// One row of the size table.
pub struct Size {
    pub name: &'static str,
    /// How the language is found to be present.
    pub presence: Presence,
    /// Extensions of the source files that are measured.
    pub extensions: &'static [&'static str],
}

/// How a language is found to be present in a repository.
pub enum Presence {
    /// A tracked file has one of these names (at any depth).
    Markers(&'static [&'static str]),
    /// The language guard of Node says the Node tools may be run (`languages::node::enabled`), so that the decision is the one
    /// the other Node checks use (→ src/agents_harness/docs/languages.md#判定は-1-か所).
    Node,
}

/// Language → which files are measured. This table is the source of truth, and is not copied into documents or the
/// distributed settings (→ src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない). How a language
/// is measured is in `crates/agents-harness/src/size/measure.rs`, and the keys of its section are in `[size]` of
/// `crates/agents-harness/src/config/defaults.rs`.
pub const SIZES: &[Size] = &[
    Size {
        name: "rust",
        presence: Presence::Markers(super::RUST_MARKERS),
        extensions: super::RUST_EXTENSIONS,
    },
    Size {
        name: "typescript",
        presence: Presence::Node,
        extensions: &[".ts", ".tsx", ".mts", ".cts"],
    },
];

/// The limits of the three items. `None` is an item that is not judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub file_lines: Option<usize>,
    pub function_lines: Option<usize>,
    pub arguments: Option<usize>,
}

type Values = [(String, Value)];

fn settings() -> Vec<(String, Value)> {
    config::section::values("size", &defaults::defaults("size"))
}

/// A limit as written in `[size]`: a number of 1 or more is the limit, and 0 or less is an item that is not judged.
fn common_limit(values: &Values, name: &str) -> Option<usize> {
    usize::try_from(typed::int(values, name))
        .ok()
        .filter(|limit| *limit > 0)
}

/// A limit as written in `[size.<language>]`: 0 follows the common limit, a number of 1 or more is the limit of the
/// language, and a negative number is an item that the language does not judge.
fn language_limit(values: &Values, name: &str, common: Option<usize>) -> Option<usize> {
    match typed::int(values, name) {
        0 => common,
        written => usize::try_from(written).ok(),
    }
}

fn limits_in(values: &Values, language: &str) -> Limits {
    let key = |item: &str| format!("{}_{item}", language.to_uppercase());
    Limits {
        file_lines: language_limit(values, &key("FILE_LINES"), common_limit(values, "FILE_LINES")),
        function_lines: language_limit(values, &key("FUNCTION_LINES"), common_limit(values, "FUNCTION_LINES")),
        arguments: language_limit(values, &key("ARGUMENTS"), common_limit(values, "ARGUMENTS")),
    }
}

/// Whether the size is measured at all (`[size] enabled`).
pub fn enabled() -> bool {
    typed::truthy(&settings(), "ENABLED")
}

/// The limits that apply to `language`: the common ones of `[size]`, overridden by `[size.<language>]`.
pub fn limits(language: &str) -> Limits {
    limits_in(&settings(), language)
}

/// The arguments added to the command of the tool of `language` (`[size.<language>] args`).
pub fn tool_args(language: &str) -> Vec<String> {
    typed::strings(&settings(), &format!("{}_ARGS", language.to_uppercase()))
}

/// The languages whose `[size.<language>] args` has an element that is not a string (the tool of the language would not be given
/// it; doctor reports it).
pub fn languages_with_bad_args() -> Vec<&'static str> {
    let values = settings();
    SIZES
        .iter()
        .filter(
            |spec| match typed::get(&values, &format!("{}_ARGS", spec.name.to_uppercase())) {
                Some(Value::List(items)) => items.iter().any(|item| !matches!(item, Value::Str(_))),
                _ => false,
            },
        )
        .map(|spec| spec.name)
        .collect()
}

/// The rows of `[size.exempt]` as written: the path and the reason. A reason that is not a string is read as empty (the
/// run stops on a row without a reason).
pub fn exempt() -> Vec<(String, String)> {
    match typed::get(&settings(), "EXEMPT") {
        Some(Value::Table(rows)) => rows
            .iter()
            .map(|(path, reason)| match reason {
                Value::Str(text) => (path.clone(), text.clone()),
                _ => (path.clone(), String::new()),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether `spec` is present in the repository at `root`, whose tracked files are `tracked`.
fn present(spec: &Size, root: &Path, tracked: &[String]) -> bool {
    match spec.presence {
        Presence::Markers(names) => tracked.iter().any(|rel| {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            names.contains(&name)
        }),
        Presence::Node => super::node::enabled("node", root).is_ok_and(|(on, _)| on),
    }
}

/// The languages whose code size is measured in that repository. The trigger is the `presence` of the row: a tracked file named in
/// `Presence::Markers`, or the language guard of Node. If there is none (or `[size] enabled = false`), nothing is active, so a repository
/// without the language is told nothing.
pub fn active(root: &Path) -> Vec<&'static Size> {
    if !enabled() {
        return Vec::new();
    }
    let tracked = super::tracked_files(root);
    SIZES.iter().filter(|spec| present(spec, root, &tracked)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(items: &[(&str, i64)]) -> Vec<(String, Value)> {
        let entries: Vec<(&str, Value)> = items.iter().map(|(key, number)| (*key, Value::Int(*number))).collect();
        crate::test_support::values_of("size", &entries)
    }

    /// Passing example: the common limits are the limits of a language that writes nothing. Failing example: a number of
    /// 0 or less in the common limits is an item that is not judged.
    #[test]
    fn a_language_follows_the_common_limits() {
        let values = written(&[("FILE_LINES", 300), ("FUNCTION_LINES", 100), ("ARGUMENTS", 0)]);
        assert_eq!(
            limits_in(&values, "rust"),
            Limits {
                file_lines: Some(300),
                function_lines: Some(100),
                arguments: None
            }
        );
    }

    /// Passing example: a positive number in `[size.<language>]` replaces the common limit for that language only. Failing
    /// example: another language keeps the common limit, and a negative number turns the item off for the language.
    #[test]
    fn a_language_section_overrides_the_common_limit_for_that_language_only() {
        let values = written(&[
            ("FILE_LINES", 300),
            ("FUNCTION_LINES", 100),
            ("ARGUMENTS", 7),
            ("RUST_FUNCTION_LINES", 60),
            ("RUST_ARGUMENTS", -1),
        ]);
        let rust = limits_in(&values, "rust");
        assert_eq!(rust.file_lines, Some(300));
        assert_eq!(rust.function_lines, Some(60));
        assert_eq!(rust.arguments, None);
        assert_eq!(limits_in(&values, "typescript").function_lines, Some(100));
        assert_eq!(limits_in(&values, "typescript").arguments, Some(7));
    }
}
