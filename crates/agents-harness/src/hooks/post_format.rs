//! Formats the edited file on the spot and records the touched path in the ledger (PostToolUse →
//! src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! A PostToolUse hook. It is called after Edit / Write / MultiEdit / NotebookEdit and reads the path of the write
//! target from the JSON on stdin. The purpose is to make "formatting is not debated and not fixed by hand" take effect
//! right after the edit rather than in a document (fixing after failing the pre-commit check makes the diff grow).
//!
//! The format command and the target extensions are in `[advisory.format]` of `.config/agent-harness.toml`. If either
//! is empty, nothing is formatted (only the ledger recording still works, so Stop can narrow its targets). Neither the
//! language nor the tool is hard-coded, so the same hook can be used with Node, Python, or Go.
//!
//! Paths that are already gitignored are excluded (so that temporary areas and generated files are not formatted).
//! When there are files that are tracked but must not be formatted, write them in `FORMAT_IGNORE_PATH` in the same
//! format as gitignore. Unlike the checks that look only at tracked files, this one formats a file even if it is
//! untracked, as long as it is not gitignored. This removes the case where a new file is committed unformatted and
//! fails the check.
//!
//! When formatting rewrites a file, it is reported through additionalContext. Without that, the next Edit that assumes
//! the content read just before would miss (old_string would no longer match).
//!
//! Files written with a Bash heredoc or sed are not covered. The matcher is the tool name, and the write target is not
//! guessed from the Bash command string (guessing would misjudge all of redirects, pipes, and process substitution).

use std::fs;
use std::path::Path;

use super::util::{self, Advisory};
use crate::config::value::Value;
use crate::pypath::suffix;
use crate::{msg, process, pytext};

/// Picks up the write targets from the tool input (only NotebookEdit has a different key; the edits of MultiEdit are
/// also looked at).
fn target_paths(tool_input: &serde_json::Value) -> Vec<String> {
    let mut raw: Vec<Option<&serde_json::Value>> = vec![tool_input.get("file_path"), tool_input.get("notebook_path")];
    if let Some(serde_json::Value::Array(edits)) = tool_input.get("edits") {
        raw.extend(
            edits
                .iter()
                .filter(|edit| edit.is_object())
                .map(|edit| edit.get("file_path")),
        );
    }
    raw.into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

/// The seconds the formatter is given when `[advisory.format]` does not set `timeout_seconds`.
const DEFAULT_TIMEOUT: u64 = 15;

/// The seconds from the setting. A value that is not a positive integer is the default (unlike `max_files`, 0 does not
/// mean "no limit": a formatter that never ends would hold up every edit).
fn timeout_seconds(value: &Value) -> u64 {
    match value {
        Value::Int(number) => u64::try_from(*number)
            .ok()
            .filter(|seconds| *seconds > 0)
            .unwrap_or(DEFAULT_TIMEOUT),
        _ => DEFAULT_TIMEOUT,
    }
}

/// The line for a formatter that did not finish in `seconds`.
fn timed_out(seconds: u64) -> String {
    msg!(
        "post_format.timeout",
        "整形が {seconds} 秒で終了しなかった",
        seconds = seconds
    )
}

/// Formats. Returns (whether it was rewritten, one line on failure). Does nothing when the settings are empty or the
/// head of argv is not found.
fn run_format(advisory: &Advisory, root: &Path, rel: &str) -> (bool, String) {
    let Some(argv) = util::resolve_argv(root, &advisory.cfg("FORMAT_COMMAND")) else {
        return (false, String::new());
    };
    let path = root.join(rel);
    let Ok(before) = fs::read(&path) else {
        return (false, String::new());
    };
    let mut args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
    args.push(rel);
    let seconds = timeout_seconds(&advisory.cfg("FORMAT_TIMEOUT_SECONDS"));
    let done = match process::timed::run_grouped(Path::new(&argv[0]), &args, root, seconds) {
        Err(process::Failure::Timeout) => return (false, timed_out(seconds)),
        Err(process::Failure::Spawn(_)) => return (false, String::new()),
        Ok(done) => done,
    };
    if !done.success() {
        let text = if done.stderr.is_empty() {
            &done.stdout
        } else {
            &done.stderr
        };
        let first = pytext::splitlines(text.trim())
            .first()
            .map(std::string::ToString::to_string);
        return (
            false,
            first.unwrap_or_else(|| msg!("post_format.failed", "整形コマンドが失敗した")),
        );
    }
    match fs::read(&path) {
        Ok(after) => (after != before, String::new()),
        Err(_) => (false, String::new()),
    }
}

/// Whether this path may be formatted (extension, gitignore, and the additional exclusion list).
fn formattable(advisory: &Advisory, root: &Path, rel: &str) -> bool {
    let extensions = advisory.strs("FORMAT_EXTENSIONS");
    if extensions.is_empty() || !extensions.iter().any(|extension| extension == suffix(rel)) {
        return false;
    }
    if util::git_ignored(root, rel) {
        return false;
    }
    let ignore = advisory.cfg("FORMAT_IGNORE_PATH");
    let ignore = if ignore.truthy() {
        ignore.python_str()
    } else {
        String::new()
    };
    !util::extra_ignored(root, rel, &ignore)
}

pub fn main() -> i32 {
    let Some(util::Start {
        advisory,
        payload,
        root,
        session,
    }) = util::start()
    else {
        return 0;
    };
    let tool_input = match payload.get("tool_input") {
        Some(value) if value.is_object() => value.clone(),
        Some(value) if super::truthy(value) => return 0,
        _ => serde_json::json!({}),
    };
    let mut formatted: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for raw in target_paths(&tool_input) {
        let Some(rel) = util::relative_to_root(&root, &raw) else {
            continue;
        };
        // The ledger is recorded regardless of the format settings. It is the only way for Stop to know "its own
        // edits".
        advisory.record_edit(&root, &session, &rel);
        if !formattable(&advisory, &root, &rel) {
            continue;
        }
        let (changed, error) = run_format(&advisory, &root, &rel);
        if changed {
            formatted.push(rel.clone());
        }
        if !error.is_empty() {
            failed.push(format!("{rel}: {error}"));
        }
    }
    let context = if formatted.is_empty() {
        String::new()
    } else {
        msg!(
            "post_format.formatted",
            "この編集の後に、整形ツールがファイルを書き換えた: {paths}。次に編集する前に、もう一度読む。",
            paths = formatted.join(" / ")
        )
    };
    let message = if failed.is_empty() {
        String::new()
    } else {
        msg!(
            "post_format.not_passed",
            "整形に失敗した: {paths}",
            paths = failed.join(" / ")
        )
    };
    util::finish(util::emit("PostToolUse", &context, &message, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults;

    #[test]
    fn the_default_setting_gives_the_formatter_15_seconds_and_the_line_says_15() {
        // The integration table waits 1 second with a setting; the default is checked here without waiting.
        let defaults = defaults::defaults("advisory");
        let value = defaults::find(&defaults, "FORMAT_TIMEOUT_SECONDS").expect("the key has a default");
        assert_eq!(timeout_seconds(value), 15);
        assert_eq!(timed_out(timeout_seconds(value)), "整形が 15 秒で終了しなかった");
        assert_eq!(timed_out(1), "整形が 1 秒で終了しなかった");
    }

    #[test]
    fn a_positive_integer_is_the_seconds_and_anything_else_is_the_default() {
        // Falls: a positive integer is used as written.
        assert_eq!(timeout_seconds(&Value::Int(1)), 1);
        assert_eq!(timeout_seconds(&Value::Int(60)), 60);
        // Does not fall: 0, a negative number, and a value of another type are the default.
        for value in [
            Value::Int(0),
            Value::Int(-3),
            Value::Float(2.5),
            Value::str("30"),
            Value::Bool(true),
            Value::List(vec![Value::Int(5)]),
        ] {
            assert_eq!(timeout_seconds(&value), DEFAULT_TIMEOUT, "{value:?}");
        }
    }
}
