//! The mode to run, and whether the checks are turned off in the settings.

use std::path::Path;

use crate::config::{self, value::Value};
use crate::{msg, pin};

/// The mode to run: the first argument that does not start with `-` (`pre-commit` without one). `--harness` overrides it.
fn parse_mode(args: &[String]) -> String {
    if args.iter().any(|arg| arg == "--harness") {
        return "harness".to_string();
    }
    args.iter()
        .find(|arg| !arg.starts_with('-'))
        .cloned()
        .unwrap_or_else(|| "pre-commit".to_string())
}

/// Turns `hook` into the mode that it stands for, and refuses `harness` in a derived repository that does not declare
/// the harness (`None`). `declares_harness` is read only when the answer depends on it.
fn resolve_mode(mode: String, derived: bool, declares_harness: impl FnOnce() -> bool) -> Option<String> {
    if mode == "hook" {
        Some(if derived { "pre-commit" } else { "harness" }.to_string())
    } else if mode == "harness" && derived && !declares_harness() {
        None
    } else {
        Some(mode)
    }
}

/// The words that name a mode.
const MODES: [&str; 4] = ["pre-commit", "all", "hook", "harness"];

/// The first word that names no mode.
fn unknown_mode(args: &[String]) -> Option<&str> {
    args.iter()
        .map(String::as_str)
        .find(|arg| !arg.starts_with('-') && !MODES.contains(arg))
}

/// Reads the mode from the arguments. If it is refused (a word that is no mode, or `check --harness` outside the harness
/// repository), prints the reason to standard error and returns the exit code 2.
pub(super) fn select(root: &Path, args: &[String]) -> Result<String, i32> {
    if let Some(word) = unknown_mode(args) {
        return Err(crate::args::refuse("check", word));
    }
    let derived = root.join(pin::PATH).is_file();
    resolve_mode(parse_mode(args), derived, || config::repo_root::declares_harness(root)).ok_or_else(|| {
        eprintln!(
            "{}",
            msg!(
                "check.harness_only",
                "check --harness はハーネスのリポジトリ（{name}）でだけ実行できる。このリポジトリのチェックは harness check で実行する。実行するコマンドは [git.pre_commit] steps に書く",
                name = config::repo_root::HARNESS_DIST
            )
        );
        2
    })
}

/// Whether the checks are turned off in the settings.
///
/// The harness's own checks cannot be turned off in the settings (they are stages that the code holds, and are not
/// subject to the user's settings), so the `harness` mode is never turned off.
pub(super) fn is_disabled(mode: &str, values: &[(String, Value)]) -> bool {
    mode != "harness" && !config::typed::truthy(values, "PRE_COMMIT_ENABLED")
}

/// One line for when the checks are turned off.
pub(super) fn disabled_text() -> String {
    msg!(
        "check.disabled",
        "[git.pre_commit] enabled = false なので、チェックを実行しない"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{strings, values};

    #[test]
    fn parse_mode_takes_the_first_argument_without_a_dash() {
        assert_eq!(parse_mode(&strings(&[])), "pre-commit");
        assert_eq!(parse_mode(&strings(&["--json", "--plan"])), "pre-commit");
        assert_eq!(parse_mode(&strings(&["--json", "all", "hook"])), "all");
    }

    #[test]
    fn unknown_mode_finds_a_word_that_is_no_mode() {
        // Passing examples: no word, each mode, and flags.
        for given in [
            &[][..],
            &["pre-commit"],
            &["all"],
            &["hook"],
            &["harness"],
            &["--plan", "all"],
        ] {
            assert_eq!(unknown_mode(&strings(given)), None, "{given:?}");
        }
        // Failing examples: a flag without its dashes, also next to `--harness`.
        assert_eq!(unknown_mode(&strings(&["plan"])), Some("plan"));
        assert_eq!(unknown_mode(&strings(&["--harness", "plan"])), Some("plan"));
    }

    #[test]
    fn parse_mode_lets_harness_override_the_mode() {
        assert_eq!(parse_mode(&strings(&["all", "--harness"])), "harness");
        assert_eq!(parse_mode(&strings(&["hook", "--harness"])), "harness");
        assert_eq!(parse_mode(&strings(&["--harness"])), "harness");
    }

    #[test]
    fn resolve_mode_turns_hook_into_the_mode_it_stands_for() {
        assert_eq!(
            resolve_mode("hook".into(), true, || false).as_deref(),
            Some("pre-commit")
        );
        assert_eq!(resolve_mode("hook".into(), false, || false).as_deref(), Some("harness"));
        assert_eq!(resolve_mode("all".into(), true, || false).as_deref(), Some("all"));
    }

    #[test]
    fn resolve_mode_refuses_harness_only_in_a_derived_repository_that_does_not_declare_it() {
        assert_eq!(resolve_mode("harness".into(), true, || false), None);
        assert_eq!(
            resolve_mode("harness".into(), true, || true).as_deref(),
            Some("harness")
        );
        assert_eq!(
            resolve_mode("harness".into(), false, || false).as_deref(),
            Some("harness")
        );
    }

    #[test]
    fn resolve_mode_reads_the_declaration_only_when_the_answer_depends_on_it() {
        let unread = || -> bool { panic!("no need to read") };
        assert!(resolve_mode("harness".into(), false, unread).is_some());
        assert!(resolve_mode("hook".into(), true, unread).is_some());
        assert!(resolve_mode("pre-commit".into(), true, unread).is_some());
    }

    #[test]
    fn is_disabled_follows_the_setting_except_for_the_harness_mode() {
        let off = values(&[("PRE_COMMIT_ENABLED", Value::Bool(false))]);
        assert!(is_disabled("pre-commit", &off));
        assert!(is_disabled("all", &off));
        assert!(!is_disabled("harness", &off));
        let on = values(&[("PRE_COMMIT_ENABLED", Value::Bool(true))]);
        assert!(!is_disabled("pre-commit", &on));
        assert!(!is_disabled("pre-commit", &crate::test_support::values_of("git", &[])));
    }
}
