//! At the end of a turn, checks only the files edited by this session (Stop →
//! src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! A Stop hook. It reads the paths that post-format put in the ledger and applies the checks only to the targets this
//! session touched. The purpose is to return the result on the spot without carrying it over to the pre-commit check.
//!
//! Narrowing the targets to the session's ledger is the key point. A check that looks at the whole repository also
//! looks at files that other concurrently running sessions are editing. Reporting someone else's unfinished changes as
//! one's own failure is exactly the mix-up that
//! src/agents_harness/docs/agent-rules.md#自分が変更していないファイルを-commit-に含めない forbids.
//!
//! There are two kinds of checks. One is the repository's own check (`[advisory.lint]` of
//! `.config/agent-harness.toml`; nothing is checked if either the command or the extensions are empty). The other is
//! the harness's linter decided by extension (it launches `lint --json` of its own executable as a child and passes the
//! edited files; if the answer cannot be read as JSON, it stays silent →
//! src/agents_harness/docs/languages.md#拡張子から-linter-を決める). The latter, when a tool is missing, only returns one
//! line with the install command and does not block.
//!
//! Checks that take no path arguments (such as document consistency, which looks at the whole repository) cannot be
//! run here. To return one line when a .md is touched, write it in `DOC_HINT`. If it is empty, nothing is returned.
//!
//! If the ledger has not changed since the previous Stop, it exits silently. This decision keeps it from starting the
//! checks every time in a turn that is only conversation.
//!
//! It does not block. It does not return continue: false (only the guard of PreToolUse holds blocking decisions).

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::util::{self, Advisory};
use crate::pypath::suffix;
use crate::{msg, pin, process};

const STATE_SUFFIX: &str = ".stop-state";
/// The upper limit in seconds for a check. When it is exceeded, the user is told to run it by hand.
const LINT_TIMEOUT: u64 = 180;

/// Signs by content, not by path (path + mtime + size).
fn signature(root: &Path, edits: &[String]) -> String {
    let mut rows: Vec<String> = edits
        .iter()
        .map(|rel| match fs::metadata(root.join(rel)) {
            Ok(meta) => format!(
                "{rel}\t{}\t{}",
                i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec()),
                meta.size()
            ),
            Err(_) => format!("{rel}\t-"),
        })
        .collect();
    rows.sort();
    rows.join("\n")
}

/// True if the signature has changed since the previous Stop. If it has not changed, the check is skipped.
fn changed_since_last(advisory: &Advisory, root: &Path, session: &str, edits: &[String]) -> bool {
    let state = advisory.ledger_file(root, session, STATE_SUFFIX);
    let now = signature(root, edits);
    if fs::read_to_string(&state).is_ok_and(|text| text == now) {
        return false;
    }
    if let Some(parent) = state.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&state, &now);
    true
}

fn lintable(advisory: &Advisory, root: &Path, edits: &[String]) -> Vec<String> {
    let extensions = advisory.strs("LINT_EXTENSIONS");
    if extensions.is_empty() {
        return Vec::new();
    }
    edits
        .iter()
        .filter(|rel| extensions.iter().any(|extension| extension == suffix(rel)))
        .filter(|rel| root.join(rel).exists() && !util::git_ignored(root, rel))
        .cloned()
        .collect()
}

/// Returns the output only on failure. Empty if it passes. Does nothing when the settings are empty.
fn run_lint(advisory: &Advisory, root: &Path, paths: &[String]) -> String {
    let Some(argv) = util::resolve_argv(root, &advisory.cfg("LINT_COMMAND")) else {
        return String::new();
    };
    let mut args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
    args.extend(paths.iter().map(String::as_str));
    let done = match process::timed::run_grouped(Path::new(&argv[0]), &args, root, LINT_TIMEOUT) {
        Err(process::Failure::Timeout) => {
            return msg!(
                "session_stop.lint_timeout",
                "チェックが {seconds} 秒で終了しなかった。手動で実行する。",
                seconds = LINT_TIMEOUT
            );
        }
        Err(process::Failure::Spawn(_)) => return String::new(),
        Ok(done) => done,
    };
    if done.success() {
        return String::new();
    }
    let body = if done.stdout.is_empty() {
        done.stderr.trim()
    } else {
        done.stdout.trim()
    };
    if body.is_empty() {
        return msg!("session_stop.lint_failed", "チェックが失敗した");
    }
    let chars: Vec<char> = body.chars().collect();
    chars[chars.len().saturating_sub(1800)..].iter().collect()
}

/// The session's edits that exist and are not gitignored (not narrowed by extension).
fn editable(root: &Path, edits: &[String]) -> Vec<String> {
    edits
        .iter()
        .filter(|rel| root.join(rel).is_file() && !util::git_ignored(root, rel))
        .cloned()
        .collect()
}

/// Applies the linters decided by extension to the edits and builds the lines to return (one or more). A missing tool
/// is not returned as a failure.
///
/// The steps are, in this order, each ending the function at the first one that has an answer: nothing to check or no
/// own executable (`return` with no lines), running `lint --json` (`run_lint_json`; a timeout or a failure to launch
/// returns its own lines), reading the answer as JSON (silent if it cannot be read), the over-limit line
/// (`over_limit_note`), and then the notes of the answer in the order failed → missing → skipped (`failed_notes`,
/// `missing_note`, `skipped_notes`).
fn harness_lint(root: &Path, paths: &[String], max_files: i64) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let Some(exe) = pin::exe::current_exe() else {
        return Vec::new();
    };
    let stdout = match run_lint_json(&exe, root, paths, max_files) {
        Ok(stdout) => stdout,
        Err(lines) => return lines,
    };
    let Ok(body) = serde_json::from_str::<serde_json::Value>(&stdout) else {
        return Vec::new();
    };
    if let Some(note) = over_limit_note(&body) {
        return vec![note];
    }
    let mut notes = failed_notes(&body);
    notes.extend(missing_note(&body));
    notes.extend(skipped_notes(&body));
    notes
}

/// Runs `lint --json --max-files` of the executable on the paths and returns its standard output. The error side is the
/// lines `harness_lint` returns as they are: the timeout line, or no lines if the executable cannot be launched.
fn run_lint_json(exe: &Path, root: &Path, paths: &[String], max_files: i64) -> Result<String, Vec<String>> {
    let max_text = max_files.to_string();
    let mut args = vec!["lint", "--json", "--max-files", max_text.as_str()];
    args.extend(paths.iter().map(String::as_str));
    match process::timed::run(exe, &args, root, LINT_TIMEOUT) {
        Err(process::Failure::Timeout) => Err(vec![msg!(
            "session_stop.linters_timeout",
            "拡張子ごとのチェックが {seconds} 秒で終了しなかった。手動で実行する。",
            seconds = LINT_TIMEOUT
        )]),
        Err(process::Failure::Spawn(_)) => Err(Vec::new()),
        Ok(done) => Ok(done.stdout),
    }
}

/// The text of a field of the answer (empty if it is absent or null, the JSON text if it is not a string).
fn field(value: &serde_json::Value, key: &str) -> String {
    match value.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Whether a field of the answer is present and truthy.
fn truthy_field(value: &serde_json::Value, key: &str) -> bool {
    value.get(key).is_some_and(super::truthy)
}

/// The elements of an array field of the answer (nothing if it is absent or not an array).
fn rows<'a>(value: &'a serde_json::Value, key: &str) -> impl Iterator<Item = &'a serde_json::Value> {
    value
        .get(key)
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
}

/// The line for the case in which the targets exceed the limit (`overLimit` of the answer is truthy). None otherwise.
fn over_limit_note(body: &serde_json::Value) -> Option<String> {
    truthy_field(body, "overLimit").then(|| {
        msg!(
            "session_stop.linters_over_limit",
            "拡張子ごとのチェックの対象が {count} 件あるので、自動では実行しない。手動で実行する。",
            count = field(body, "overLimit")
        )
    })
}

/// One line for each linter that failed with output (`ran` of the answer), in the order of the answer.
fn failed_notes(body: &serde_json::Value) -> Vec<String> {
    rows(body, "ran")
        .filter(|row| !truthy_field(row, "ok") && truthy_field(row, "output"))
        .map(|row| {
            msg!(
                "session_stop.linter_failed",
                "このセッションの編集で {name} が失敗する:\n{output}",
                name = field(row, "name"),
                output = field(row, "output")
            )
        })
        .collect()
}

/// The one line that lists the tools that do not exist (`missing` of the answer) with the command to install them. None
/// if there are none.
fn missing_note(body: &serde_json::Value) -> Option<String> {
    let missing: Vec<String> = rows(body, "missing")
        .map(|name| name.as_str().map_or_else(|| name.to_string(), str::to_string))
        .collect();
    (!missing.is_empty()).then(|| {
        msg!(
            "session_stop.linters_missing",
            "{names} のツールが無いので、その分はチェックしていない。インストール: {install}",
            names = missing.join(&msg!("session_stop.list_separator", "・")),
            install = field(body, "install")
        )
    })
}

/// One line for each linked tool that was not run because its tool does not exist (`skipped` of the answer).
fn skipped_notes(body: &serde_json::Value) -> Vec<String> {
    rows(body, "skipped")
        .map(|row| {
            msg!(
                "session_stop.linter_skipped",
                "{linter} の {tool} 連携は、ツールが無いので実行していない。インストール: {install}",
                linter = field(row, "linter"),
                tool = field(row, "tool"),
                install = field(row, "install")
            )
        })
        .collect()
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
    // The session's words are kept first, before the early exits below: they do not depend on what the session edited. It prints nothing; a failure goes to its own record.
    crate::recall::io::hook::on_stop("claude", &payload);
    let edits = advisory.read_edits(&root, &session);
    if edits.is_empty() || !changed_since_last(&advisory, &root, &session, &edits) {
        return 0;
    }
    let mut notes: Vec<String> = Vec::new();
    let max_files = match advisory.cfg("MAX_LINT_FILES") {
        crate::config::value::Value::Int(number) => number,
        _ => 0,
    };
    let paths = lintable(&advisory, &root, &edits);
    if !paths.is_empty() {
        if max_files != 0 && paths.len() as i64 > max_files {
            notes.push(msg!(
                "session_stop.over_limit",
                "このセッションで編集したチェックの対象が {count} 件あるので、自動では実行しない。手動で実行する。",
                count = paths.len()
            ));
        } else {
            let failure = run_lint(&advisory, &root, &paths);
            if !failure.is_empty() {
                notes.push(msg!(
                    "session_stop.failed",
                    "このセッションの編集でチェックが失敗する:\n{failure}",
                    failure = failure
                ));
            }
        }
    }
    // The linters decided by extension. The limit uses the same value as the repository's own check.
    notes.extend(harness_lint(&root, &editable(&root, &edits), max_files));
    let doc_hint = advisory.cfg("DOC_HINT");
    if doc_hint.truthy() && edits.iter().any(|rel| rel.ends_with(".md")) {
        notes.push(doc_hint.python_str());
    }
    let body = notes.join("\n\n");
    let headline = if notes.is_empty() {
        String::new()
    } else {
        msg!(
            "session_stop.headline",
            "turn の終わりのチェックの指摘が {count} 件ある",
            count = notes.len()
        )
    };
    util::finish(util::emit("Stop", &body, &headline, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn field_reads_strings_and_treats_null_and_absence_as_empty() {
        let value = json!({"name": "shellcheck", "none": null, "count": 12, "list": ["a"]});
        assert_eq!(field(&value, "name"), "shellcheck");
        assert_eq!(field(&value, "none"), "");
        assert_eq!(field(&value, "absent"), "");
        assert_eq!(field(&value, "count"), "12");
        assert_eq!(field(&value, "list"), "[\"a\"]");
    }

    #[test]
    fn rows_yield_only_the_elements_of_an_array() {
        let value = json!({"ran": [{"name": "a"}, {"name": "b"}], "missing": "x", "none": null});
        assert_eq!(rows(&value, "ran").count(), 2);
        assert_eq!(rows(&value, "missing").count(), 0);
        assert_eq!(rows(&value, "none").count(), 0);
        assert_eq!(rows(&value, "absent").count(), 0);
    }

    #[test]
    fn over_limit_note_appears_only_when_over_limit_is_truthy() {
        // Falls: the count is truthy.
        let note = over_limit_note(&json!({"overLimit": 12})).expect("a note for a truthy count");
        assert!(note.contains("12"), "{note}");
        // Does not fall: zero, false, null, and absence.
        for body in [
            json!({"overLimit": 0}),
            json!({"overLimit": false}),
            json!({"overLimit": null}),
            json!({}),
        ] {
            assert_eq!(over_limit_note(&body), None, "{body}");
        }
    }

    #[test]
    fn failed_notes_list_the_linters_that_failed_with_output_in_order() {
        let body = json!({"ran": [
            {"name": "shellcheck", "ok": false, "output": "bad.sh:1"},
            {"name": "yamllint", "ok": true, "output": "ignored"},
            {"name": "actionlint", "ok": false, "output": ""},
            {"name": "ruff", "output": "no ok field"},
            {"name": "eslint", "ok": false}
        ]});
        let notes = failed_notes(&body);
        // Falls: a failure with output (and a row without the `ok` field that has output).
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(
            notes[0].contains("shellcheck") && notes[0].contains("bad.sh:1"),
            "{}",
            notes[0]
        );
        assert!(
            notes[1].contains("ruff") && notes[1].contains("no ok field"),
            "{}",
            notes[1]
        );
        // Does not fall: nothing failed, or `ran` is absent.
        assert!(failed_notes(&json!({"ran": [{"name": "a", "ok": true, "output": "x"}]})).is_empty());
        assert!(failed_notes(&json!({})).is_empty());
    }

    #[test]
    fn missing_note_joins_the_names_with_the_install_command() {
        let note = missing_note(&json!({"missing": ["shellcheck", "yamllint", 3], "install": "mise install a b"}))
            .expect("a note for missing tools");
        assert!(note.contains("shellcheck"), "{note}");
        assert!(note.contains("yamllint"), "{note}");
        assert!(note.contains('3'), "{note}");
        assert!(note.contains("mise install a b"), "{note}");
        // Does not fall: an empty list, a non-array, and absence.
        for body in [json!({"missing": []}), json!({"missing": "shellcheck"}), json!({})] {
            assert_eq!(missing_note(&body), None, "{body}");
        }
    }

    #[test]
    fn skipped_notes_give_one_line_per_linked_tool() {
        let body = json!({"skipped": [
            {"linter": "actionlint", "tool": "shellcheck", "install": "mise install shellcheck"},
            {"linter": "yamllint", "tool": "x", "install": "y"}
        ]});
        let notes = skipped_notes(&body);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(
            notes[0].contains("actionlint")
                && notes[0].contains("shellcheck")
                && notes[0].contains("mise install shellcheck"),
            "{}",
            notes[0]
        );
        assert!(notes[1].contains("yamllint"), "{}", notes[1]);
        // Does not fall: nothing was skipped.
        assert!(skipped_notes(&json!({"skipped": []})).is_empty());
        assert!(skipped_notes(&json!({})).is_empty());
    }
}
