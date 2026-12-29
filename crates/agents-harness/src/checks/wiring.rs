//! The wiring JSON (a stage that the runner holds itself; → docs/decisions/checks.md#配線の-json-が読めない状態は-commit-前に止める).
//!
//! If the wiring that the host reads as the project's settings (Claude Code's `.claude/settings.json` and Codex's
//! `.agents/hooks.json`) cannot be read as JSON, the host does not read that file and the guard does not take effect
//! (in fact, a missing comma was committed in a derived repository, and the guard let `git add -A` through).
//! `[git.pre_commit] steps` of a derived repository can be emptied, so the runner holds this stage itself and runs it
//! even when steps is empty or the stages are narrowed by a documentation-only change. It is not run in a clone with
//! `enabled = false` (a wiring that cannot be read is made a fail by C04 and C11 of doctor).
//!
//! This is not a language check. The wiring is the host's settings and has nothing to do with the repository's language
//! (→ src/agents_harness/docs/checks.md#commit-前の検査は言語を知らない). What is read is the contents that go into the commit (the
//! index). It uses `GIT_INDEX_FILE`, which git passed to the hook, as it is, so even with the temporary index of `git
//! commit -- <path>` that the guard requires, it reads the contents that are about to be committed (the environment
//! passed is the measured condition of `super::launch::step_env`). The decision is the same as sync's (`read_json` of
//! `agents::sync::merge`): it can be read as JSON, and the top level is an object. The text of the reason it cannot be
//! read (line, column, kind of error) is produced by the pyjson reader.

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use super::row::{Row, round3};
use super::steps::Step;
use crate::delivery::required::CLAUDE_SETTINGS;
use crate::pyjson::{self, load::Kind};
use crate::{config, data, delivery, msg, process};

pub const WIRING_ID: &str = "wiring-json";
/// The lane name shown for the wiring stage (it is not one of the lanes of steps).
pub const WIRING_LANE: &str = "fixed";
/// Of the delivery list, the entries whose source is this location are the wiring.
const WIRING_SOURCE: &str = "wiring/";

/// The time reading one blob from the index may take (seconds). A git that does not answer is a wiring that cannot be read from the index, like a git that cannot be started.
const GIT_TIMEOUT: u64 = 20;
/// What stops taking effect while a delivered wiring file cannot be read.
fn effect(dest: &str) -> String {
    match dest {
        CLAUDE_SETTINGS => msg!(
            "check.wiring.effect_settings",
            "このファイルを読み取れないと、Claude Code は内容を無視し、guard のフック・permissions（allow / deny）・autoMemoryEnabled が適用されない"
        ),
        ".agents/hooks.json" => msg!(
            "check.wiring.effect_codex",
            "このファイルを読み取れないと、Codex は中のフックを 1 つも実行せず、guard が働かない（Codex は .codex/hooks.json を通して読む）"
        ),
        _ => msg!(
            "check.wiring.effect_other",
            "このファイルを読み取れないと、エージェントに設定が適用されず、guard が働かない"
        ),
    }
}

/// What stops taking effect while the source of the wiring (inside the package of the harness repository) cannot be
/// read.
fn source_effect() -> String {
    msg!(
        "check.wiring.effect_source",
        "このファイルを読み取れないと sync が失敗し、派生リポジトリに設定を配れない"
    )
}

/// The wiring files to confirm (root-relative path, what stops taking effect while it cannot be read), and the reason
/// when the list cannot be read. The list is the one `delivery::list` reads, not a second reading of the same file.
fn targets(root: &Path) -> (Vec<(String, String)>, String) {
    targets_of(delivery::list::ledger(), config::repo_root::declares_harness(root))
}

/// `targets` for a list already read (`harness`: whether the repository is the harness's own, where the source of the
/// wiring inside the package is confirmed too). The deliver rows come first, then the merge rows.
fn targets_of(ledger: Result<delivery::list::Ledger, String>, harness: bool) -> (Vec<(String, String)>, String) {
    let ledger = match ledger {
        Ok(ledger) => ledger,
        Err(why) => return (Vec::new(), why),
    };
    let rows = ledger
        .deliver
        .into_iter()
        .chain(ledger.merge.into_iter().map(|item| (item.from, item.to)));
    let mut out = Vec::new();
    for (source, dest) in rows {
        if !source.starts_with(WIRING_SOURCE) || dest.is_empty() {
            continue;
        }
        if harness {
            out.push((format!("{}{source}", data::PACKAGE_PREFIX), source_effect()));
        }
        let effect = effect(&dest);
        out.push((dest, effect));
    }
    (out, String::new())
}

/// The regular files in the index as (path, blob name). Symlinks and unresolved conflicts are excluded. None if git
/// cannot read them.
fn staged_files(root: &Path, paths: &[&str]) -> Option<Vec<(String, String)>> {
    let done = process::git::ls_files(root, &["-s", "-z"], paths, 10)?;
    let mut out = Vec::new();
    for entry in done.stdout.split('\0') {
        let (head, rel) = entry.split_once('\t').unwrap_or((entry, ""));
        let fields: Vec<&str> = head.split_whitespace().collect();
        if fields.len() == 3 && (fields[0] == "100644" || fields[0] == "100755") && fields[2] == "0" {
            out.push((rel.to_string(), fields[1].to_string()));
        }
    }
    Some(out)
}

/// The reason one wiring file cannot be read from the index.
fn index_unreadable(rel: &str, why: impl std::fmt::Display) -> String {
    msg!(
        "check.wiring.index_unreadable",
        "{rel} を git の index から読み取れない: {why}",
        rel = rel,
        why = why
    )
}

/// If one wiring file cannot be read as a JSON object, the reason (file, line, column). Empty if it can be read.
fn problem(root: &Path, rel: &str, blob: &str) -> String {
    // Started with the inherited environment: `GIT_INDEX_FILE` of the hook must reach it (see the head of this file). The bytes are kept as they are, since a blob that is not UTF-8 is a reason of its own.
    let mut command = process::git::command();
    command
        .args(["cat-file", "blob", blob])
        .current_dir(root)
        .stdin(Stdio::null());
    let done = match process::timed::run_prepared(&mut command, Duration::from_secs(GIT_TIMEOUT)) {
        Ok(done) => done,
        Err(process::Failure::Spawn(err)) => return index_unreadable(rel, err),
        Err(process::Failure::Timeout) => {
            return index_unreadable(rel, format!("Command timed out after {GIT_TIMEOUT} seconds"));
        }
    };
    if done.code != Some(0) {
        return index_unreadable(rel, String::from_utf8_lossy(&done.stderr).trim());
    }
    if let Some(reason) = crate::reasons::utf8_error_of(&done.stdout) {
        return msg!(
            "check.wiring.not_utf8",
            "{rel} が UTF-8 でない: {reason}",
            rel = rel,
            reason = reason
        );
    }
    match pyjson::load::loads_kind(&String::from_utf8_lossy(&done.stdout)) {
        Err(err) => msg!(
            "check.wiring.not_json",
            "{rel} が JSON として正しくない（{line} 行 {column} 列: {why}）",
            rel = rel,
            line = err.lineno,
            column = err.colno,
            why = err.describe()
        ),
        Ok(Kind::Other) => msg!(
            "check.wiring.not_object",
            "{rel} の最上位が JSON のオブジェクトでない",
            rel = rel
        ),
        Ok(Kind::Object) => String::new(),
    }
}

/// The wiring JSON stage as a stage (so that its result is made the same way as the others').
fn stage() -> Step {
    Step {
        id: WIRING_ID.to_string(),
        cmd: msg!("check.wiring.cmd", "固定のステップ（設定の JSON の確認）"),
        lane: WIRING_LANE.to_string(),
        docs_only: false,
        git_env: false,
    }
}

/// Runs the wiring JSON stage and returns a result in the same form as the other stages. The files read are put in
/// `note`.
pub fn step(root: &Path) -> Row {
    let started = Instant::now();
    let (targets, error) = targets(root);
    let mut problems: Vec<String> = if error.is_empty() { Vec::new() } else { vec![error] };
    let paths: Vec<&str> = targets.iter().map(|(rel, _)| rel.as_str()).collect();
    let staged = if targets.is_empty() {
        Some(Vec::new())
    } else {
        staged_files(root, &paths)
    };
    let note = match staged {
        None => msg!(
            "check.wiring.no_index",
            "git の index を読み取れないので、設定の JSON を確認していない"
        ),
        Some(staged) => {
            let mut read: Vec<&str> = Vec::new();
            for (rel, effect) in &targets {
                let Some((_, blob)) = staged.iter().find(|(path, _)| path == rel) else {
                    continue;
                };
                read.push(rel);
                let found = problem(root, rel, blob);
                if !found.is_empty() {
                    problems.push(msg!(
                        "check.wiring.problem",
                        "{problem}。\n  {effect}。",
                        problem = found,
                        effect = effect
                    ));
                }
            }
            if read.is_empty() {
                msg!("check.wiring.nothing_staged", "commit に入る設定の JSON が無い")
            } else {
                msg!(
                    "check.wiring.read",
                    "確認したファイル: {paths}",
                    paths = read.join(&msg!("check.list_separator", "・"))
                )
            }
        }
    };
    if !problems.is_empty() {
        problems.push(msg!(
            "check.wiring.fix",
            "ファイルを直してステージし直してから、もう一度 commit する（このステップは commit に入る内容を読む）。"
        ));
    }
    let code = i32::from(!problems.is_empty());
    Row::ran(
        &stage(),
        code,
        round3(started.elapsed().as_secs_f64()),
        problems.join("\n"),
    )
    .with_note(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wiring rows of the list in the order of the list (deliver rows, then merge rows); a row that is not from the wiring
    /// location or has no destination is left out; the harness's own repository adds the source in the package. A list that
    /// could not be read gives no file and its reason as it is.
    #[test]
    fn targets_are_the_wiring_rows_of_the_one_list() {
        use crate::delivery::list::{Ledger, Merge};
        let ledger = || Ledger {
            deliver: vec![
                ("wiring/a.json".to_string(), ".codex/hooks.json".to_string()),
                ("docs/x.md".to_string(), "x.md".to_string()),
                ("wiring/none.json".to_string(), String::new()),
            ],
            symlink: Vec::new(),
            executable: Vec::new(),
            merge: vec![Merge {
                from: "wiring/m.json".to_string(),
                to: ".claude/settings.json".to_string(),
                keys: Vec::new(),
            }],
            switch: Vec::new(),
        };
        let (derived, error) = targets_of(Ok(ledger()), false);
        let paths: Vec<&str> = derived.iter().map(|(rel, _)| rel.as_str()).collect();
        assert_eq!(paths, [".codex/hooks.json", ".claude/settings.json"]);
        assert_eq!(error, "");
        let (own, _) = targets_of(Ok(ledger()), true);
        let paths: Vec<&str> = own.iter().map(|(rel, _)| rel.as_str()).collect();
        assert_eq!(
            paths,
            [
                format!("{}wiring/a.json", data::PACKAGE_PREFIX).as_str(),
                ".codex/hooks.json",
                format!("{}wiring/m.json", data::PACKAGE_PREFIX).as_str(),
                ".claude/settings.json",
            ]
        );
        let (none, why) = targets_of(Err("the list is broken".to_string()), true);
        assert!(none.is_empty());
        assert_eq!(why, "the list is broken");
    }

    #[test]
    fn a_wiring_file_that_cannot_be_read_from_the_index_names_the_file_in_both_ways_it_fails() {
        // Failing examples: git cannot be started (the directory is missing), and git fails (a blob that is not in the repository).
        // Both name the file. Passing example: the reason text itself names the file and the reason.
        let gone = std::env::temp_dir().join("agents-harness-wiring-missing-dir");
        let spawn = problem(
            &gone,
            ".claude/settings.json",
            "0000000000000000000000000000000000000000",
        );
        assert!(spawn.contains(".claude/settings.json"), "{spawn}");
        let dir = crate::tempdir::TempDir::new("wiring-").unwrap();
        let failed = problem(
            &dir.path,
            ".codex/hooks.json",
            "0000000000000000000000000000000000000000",
        );
        assert!(failed.contains(".codex/hooks.json"), "{failed}");
        let text = index_unreadable("a.json", "why not");
        assert!(text.contains("a.json") && text.contains("why not"), "{text}");
    }
}
