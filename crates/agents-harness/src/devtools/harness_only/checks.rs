//! The checks harness-only runs in the clone: `check hook`, `doctor`, whether the clone is left clean, whether the kinds
//! the delivered files always include are there, whether git's hook is in place, and whether a commit that must be stopped
//! is stopped. Each check adds its time to the line of the result and returns the block to attach when it fails.

use std::path::Path;
use std::time::Instant;

use crate::config::load::CONFIG_REL;
use crate::devtools::closed_clone::{WHO, run, run_split, seconds};
use crate::devtools::doctor_json::{doctor_failures, doctor_problem, failure_count};
use crate::pin;
use crate::strings::json_strings_only;

/// A step that always fails, used to create a commit that must be stopped.
const PROBE_ID: &str = "harness-only-probe";

const PROBE_FILE: &str = "harness-only-probe.txt";

/// Whether the target of core.hooksPath has an executable pre-commit that launches the entry point. If not, the reason.
pub(super) fn hook_missing(tree: &Path, env: &[(String, String)]) -> String {
    let place = run(&["git", "config", "--get", "core.hooksPath"], tree, env)
        .1
        .trim()
        .to_string();
    if place.is_empty() {
        return "core.hooksPath が設定されていない（init が git の hook のディレクトリを設定していない）".to_string();
    }
    let hook = if Path::new(&place).is_absolute() {
        Path::new(&place).join("pre-commit")
    } else {
        tree.join(&place).join("pre-commit")
    };
    if !hook.is_file() {
        return format!(
            "core.hooksPath が hook の無いディレクトリを指している（{place}。git は hook を起動せずに commit するので、commit 前のチェックが実行されない）"
        );
    }
    if !pin::exe::is_executable(&hook) {
        return format!("{place}/pre-commit に実行権限が無い（git が実行しない）");
    }
    let body = std::fs::read(&hook).map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    // The hooks of an init-ed clone are those of the current version, and the form that launches the previous version's
    // path is not counted (→ docs/decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする).
    if !crate::githooks::ENTRY_MARKS.iter().any(|mark| body.contains(mark)) {
        return format!("{place}/pre-commit がエントリーポイント（bootstrap）を起動していない");
    }
    String::new()
}

/// In the check of the location's executable (`__delivery missing`), the kinds that the delivered files always include
/// but that are missing from the init-ed clone.
pub(super) fn required_missing(placed: &Path, tree: &Path, env: &[(String, String)]) -> Vec<String> {
    let program = placed.to_string_lossy().into_owned();
    let (code, out) = run(&[&program, "__delivery", "missing"], tree, env);
    if code != 0 {
        return vec![format!(
            "配布するファイルのチェックを実行できなかった: {}",
            out.trim().chars().take(300).collect::<String>()
        )];
    }
    match serde_json::from_str::<serde_json::Value>(&out) {
        Ok(items @ serde_json::Value::Array(_)) => json_strings_only(Some(&items)),
        _ => vec![format!(
            "配布するファイルのチェックの出力を読めない: {}",
            out.trim().chars().take(300).collect::<String>()
        )],
    }
}

/// Adds an always-failing step to the settings, commits, and checks whether the git hook stops it. Returns (whether it
/// was stopped, the tail of the output). Done after check and doctor; after the trial, the settings and the changes are
/// reverted.
fn probe_commit(tree: &Path, env: &[(String, String)]) -> (bool, String) {
    let config = tree.join(CONFIG_REL);
    let before = std::fs::read_to_string(&config).unwrap_or_default();
    if let Some(parent) = config.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let step = format!("\n[git.pre_commit]\nsteps = [{{ id = \"{PROBE_ID}\", cmd = \"exit 1\", lane = \"probe\" }}]\n");
    let _ = std::fs::write(&config, format!("{before}{step}"));
    let _ = std::fs::write(tree.join(PROBE_FILE), "probe\n");
    run(&["git", "add", "--", PROBE_FILE, CONFIG_REL], tree, env);
    let mut commit: Vec<&str> = vec!["git"];
    commit.extend_from_slice(&WHO);
    commit.extend(["commit", "-q", "-m", "harness-only: probe"]);
    let (code, out) = run(&commit, tree, env);
    let stopped = code != 0 && out.contains(PROBE_ID);
    let target = if code == 0 { "HEAD~1" } else { "HEAD" };
    run(&["git", "reset", "-q", "--hard", target], tree, env);
    let _ = std::fs::remove_file(tree.join(PROBE_FILE));
    let tail: String = out
        .chars()
        .rev()
        .take(1500)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    (stopped, tail)
}

/// Runs `check hook` in the clone and adds the time taken to `timings`. Returns the block to attach if it failed.
pub(super) fn run_check_hook(
    bootstrap: &str,
    tree: &Path,
    env: &[(String, String)],
    timings: &mut Vec<String>,
) -> Option<String> {
    let start = Instant::now();
    let (code, out) = run(&[bootstrap, "check", "hook"], tree, env);
    timings.push(format!("check hook {code}（{} 秒）", seconds(start)));
    check_hook_block(code, &out)
}

/// The block to attach for the exit code and output of `check hook`, if it failed.
fn check_hook_block(code: i32, out: &str) -> Option<String> {
    (code != 0).then(|| format!("--- check hook（終了コード {code}）---\n{out}"))
}

/// Runs `doctor --json` in the clone and adds the time taken and the number of failures to `timings`. Returns the block
/// to attach if doctor did not come back clean.
pub(super) fn run_doctor(
    bootstrap: &str,
    tree: &Path,
    env: &[(String, String)],
    timings: &mut Vec<String>,
) -> Option<String> {
    let start = Instant::now();
    // The lines of the human-oriented summary change with the display language, so the lines of `--json` are read.
    let split = run_split(&[bootstrap, "doctor", "--json"], tree, env);
    let failures = doctor_failures(&split.stdout);
    timings.push(format!(
        "doctor defect {}（{} 秒）",
        failure_count(&failures),
        seconds(start)
    ));
    doctor_problem(split.code, &failures, &split.stdout, &split.stderr)
        .map(|(head, body)| format!("--- {head} ---\n{body}"))
}

/// The block to attach for the output of `git status` after `check` and `doctor`, if the clone is not clean.
pub(super) fn dirty_block(dirty: &str) -> Option<String> {
    (!dirty.is_empty()).then(|| format!("--- check と doctor が clone を変更した ---\n{dirty}"))
}

/// The block to attach for the kinds missing from the init-ed clone, if there are any.
pub(super) fn lacking_block(lacking: &[String]) -> Option<String> {
    (!lacking.is_empty()).then(|| {
        format!(
            "--- 配布するファイルに必ず含まれる種類が、init した clone に無い（一覧の不足）---\n{}",
            lacking.join("\n")
        )
    })
}

/// The block to attach for the reason the git hook is not in place (`hook_missing`), if there is one.
pub(super) fn hook_block(problem: &str) -> Option<String> {
    (!problem.is_empty()).then(|| format!("--- git の hook ---\n{problem}"))
}

/// Runs `probe_commit` and adds whether it was stopped to `timings`. Returns the block to attach if it was not stopped.
pub(super) fn run_probe(tree: &Path, env: &[(String, String)], timings: &mut Vec<String>) -> Option<String> {
    let (stopped, out) = probe_commit(tree, env);
    timings.push(probe_timing(stopped));
    probe_block(stopped, &out)
}

/// The timings line for whether the commit that should be stopped was stopped.
fn probe_timing(stopped: bool) -> String {
    if stopped {
        "失敗するはずの commit が止まった"
    } else {
        "失敗するはずの commit が止まらなかった"
    }
    .to_string()
}

/// The block to attach if the commit that should be stopped was not stopped.
fn probe_block(stopped: bool, out: &str) -> Option<String> {
    (!stopped).then(|| {
        format!("--- 必ず失敗する step を追加した commit が成功した（commit 前のチェックが実行されていない）---\n{out}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_hook_block_is_made_only_when_the_exit_code_is_not_zero() {
        assert_eq!(
            check_hook_block(2, "out"),
            Some("--- check hook（終了コード 2）---\nout".to_string())
        );
        assert_eq!(check_hook_block(0, "out"), None);
    }

    #[test]
    fn dirty_block_is_made_only_when_the_clone_is_not_clean() {
        assert_eq!(
            dirty_block(" M a.txt\n"),
            Some("--- check と doctor が clone を変更した ---\n M a.txt\n".to_string())
        );
        assert_eq!(dirty_block(""), None);
    }

    #[test]
    fn lacking_block_is_made_only_when_a_kind_is_missing() {
        let block = lacking_block(&["a".to_string(), "b".to_string()]).expect("a block");
        assert!(
            block.starts_with("--- 配布するファイルに必ず含まれる種類が、init した clone に無い（一覧の不足）---\n")
        );
        assert!(block.ends_with("a\nb"));
        assert_eq!(lacking_block(&[]), None);
    }

    #[test]
    fn hook_block_is_made_only_when_there_is_a_reason() {
        assert_eq!(hook_block("reason"), Some("--- git の hook ---\nreason".to_string()));
        assert_eq!(hook_block(""), None);
    }

    #[test]
    fn probe_block_is_made_only_when_the_commit_was_not_stopped() {
        let block = probe_block(false, "tail").expect("a block");
        assert!(block.ends_with("---\ntail"));
        assert_eq!(probe_block(true, "tail"), None);
        assert_eq!(probe_timing(true), "失敗するはずの commit が止まった");
        assert_eq!(probe_timing(false), "失敗するはずの commit が止まらなかった");
    }
}
