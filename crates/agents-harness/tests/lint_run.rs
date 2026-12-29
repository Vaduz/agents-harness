//! Decision table for the runner of the linters chosen by extension (`harness lint`. →
//! src/agents_harness/docs/languages.md#拡張子から-linter-を決める).
//!
//! The runner is launched in a temporary git clone with fake tools (shellcheck, actionlint, yamllint) that write out the
//! arguments they are given. The PATH holds the fake tools and git only, so neither mise nor a real linter is reached, and
//! nothing is installed. Failing and passing examples are in pairs: a finding fails the run and a missing tool does not, a
//! count above the limit is not run and a count at the limit is, a later batch that fails fails the run and one that
//! passes does not.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Scratch, bare_path, bin, fake_bin, git, git_tree, text};
use serde_json::Value;

/// A fake tool on PATH. It writes the arguments it is given to `<clone>/.tools/<name>.log` (one line per launch), prints
/// one line of finding, and ends with `code`; with `fail_on` it fails only when an argument contains that text.
fn tool(root: &Path, name: &str, code: i32, fail_on: &str) {
    let log = root.join(format!(".tools/{name}.log"));
    let verdict = if fail_on.is_empty() {
        format!("exit {code}")
    } else {
        format!("case \"$*\" in *{fail_on}*) exit {code};; esac\nexit 0")
    };
    fake_bin(
        &root.join(".tools/bin"),
        name,
        &format!("echo \"$*\" >> '{}'\necho \"指摘がある: $1\"\n{verdict}", log.display()),
    );
}

fn calls(root: &Path, name: &str) -> Vec<String> {
    fs::read_to_string(root.join(format!(".tools/{name}.log")))
        .map_or_default(|body| body.lines().map(str::to_string).collect())
}

/// Launches `harness lint` in the clone and returns (exit code, standard output). With `tools` false the PATH holds git only.
fn lint(root: &Path, args: &[&str], tools: bool) -> (i32, String) {
    let outside = root.parent().unwrap();
    let bare = bare_path(outside);
    let path = if tools {
        format!("{}:{bare}", root.join(".tools/bin").display())
    } else {
        bare
    };
    let done = Command::new(bin())
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("HOME", outside)
        .env("PATH", path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("lint");
    (done.status.code().unwrap_or(-1), text(&done.stdout))
}

/// A clone that tracks the given files.
fn tracked(label: &str, files: &[&str]) -> (Scratch, PathBuf) {
    let scratch = Scratch::new(label);
    let pairs: Vec<(&str, &str)> = files.iter().map(|rel| (*rel, "echo\n")).collect();
    let root = git_tree(&scratch, &pairs);
    (scratch, root)
}

#[test]
fn a_finding_fails_the_run_and_a_pass_does_not() {
    let (_scratch, root) = tracked("lint-run-finding", &["a.sh", "b.sh", "README.md"]);
    tool(&root, "shellcheck", 0, "");
    let (code, out) = lint(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ shellcheck 2 件（PATH）"), "{out}");
    assert_eq!(calls(&root, "shellcheck"), vec!["a.sh b.sh"], "{out}");
    assert!(
        !out.contains("---"),
        "printed the findings output although it passed: {out}"
    );
    // Failing example: the same run with a finding. The mark changes, the exit is 1, and the output of the linter follows.
    let (_scratch, root) = tracked("lint-run-finding-fail", &["a.sh", "b.sh", "README.md"]);
    tool(&root, "shellcheck", 1, "");
    let (code, out) = lint(&root, &[], true);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("✗ shellcheck 2 件（PATH）"), "{out}");
    assert!(out.contains("--- shellcheck ---\n指摘がある: a.sh"), "{out}");
}

#[test]
fn a_missing_tool_is_told_and_does_not_fail_the_run() {
    let (_scratch, root) = tracked("lint-run-missing", &["a.sh"]);
    let (code, out) = lint(&root, &[], false);
    assert_eq!(code, 0, "failed only because the tool is missing: {out}");
    assert!(
        out.contains("— shellcheck は、ツールが無いので実行していない。インストールする: mise install shellcheck"),
        "{out}"
    );
    assert!(!out.contains("✓") && !out.contains("✗"), "{out}");
    // The same clone with the tool present runs it (the pair of the above).
    tool(&root, "shellcheck", 0, "");
    let (code, out) = lint(&root, &[], true);
    assert!(code == 0 && out.contains("✓ shellcheck 1 件"), "{out}");
    assert!(!out.contains("ツールが無い"), "{out}");
}

#[test]
fn nothing_to_run_is_told() {
    let (_scratch, root) = tracked("lint-run-nothing", &["README.md"]);
    tool(&root, "shellcheck", 1, "");
    let (code, out) = lint(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("実行する linter が無い"), "{out}");
    assert!(calls(&root, "shellcheck").is_empty());
}

#[test]
fn a_count_above_the_limit_is_not_run_and_a_count_at_the_limit_is() {
    let (_scratch, root) = tracked("lint-run-limit", &["a.sh", "b.sh"]);
    tool(&root, "shellcheck", 1, "");
    // Above the limit nothing is launched and the exit is 0, in text and in JSON (the Stop hook reads `overLimit`).
    let (code, out) = lint(&root, &["--max-files", "1"], true);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("linter に渡すファイルが 2 件で --max-files を超えたので、実行していない"),
        "{out}"
    );
    let (code, out) = lint(&root, &["--json", "--max-files", "1"], true);
    let body: Value = serde_json::from_str(&out).unwrap_or_else(|err| panic!("{err}: {out}"));
    assert_eq!(code, 0);
    assert_eq!(body["overLimit"], 2, "{out}");
    assert_eq!(body["ran"], serde_json::json!([]), "{out}");
    assert!(calls(&root, "shellcheck").is_empty(), "started although over the limit");
    // At the limit, with a limit of 0, and with a value that is not a number, it runs (the failing tool makes it visible).
    for limit in ["2", "0", "many", "-3"] {
        let (code, out) = lint(&root, &["--max-files", limit], true);
        assert_eq!(code, 1, "does not run with --max-files {limit}: {out}");
        assert!(out.contains("✗ shellcheck 2 件"), "{out}");
    }
    // The value of --max-files is not taken for a path.
    let (code, out) = lint(&root, &["--max-files", "5", "a.sh"], true);
    assert!(code == 1 && out.contains("✗ shellcheck 1 件"), "{out}");
}

#[test]
fn given_paths_are_the_only_targets_and_one_that_is_no_file_stops_the_run() {
    let (_scratch, root) = tracked("lint-run-paths", &["a.sh", "b.sh"]);
    tool(&root, "shellcheck", 0, "");
    // A path that does not exist ends with 1, and nothing is run (not even on the paths that exist).
    let (code, out) = lint(&root, &["a.sh", "gone.sh", "--json"], true);
    assert_eq!(code, 1, "{out}");
    assert!(calls(&root, "shellcheck").is_empty(), "{out}");
    let (code, out) = lint(&root, &["a.sh", "--json"], true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(calls(&root, "shellcheck"), vec!["a.sh"], "{out}");
    let body: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(body["ran"][0]["files"], 1, "{out}");
    // With no paths the whole tracked set is the target (the pair of the above).
    let (_, out) = lint(&root, &["--json"], true);
    let body: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(body["ran"][0]["files"], 2, "{out}");
}

#[test]
fn the_json_answer_carries_the_failure_the_missing_tools_and_the_install_command() {
    let (_scratch, root) = tracked("lint-run-json", &["a.sh", "b.yml"]);
    tool(&root, "shellcheck", 1, "");
    let (code, out) = lint(&root, &["--json"], true);
    let body: Value = serde_json::from_str(&out).unwrap_or_else(|err| panic!("{err}: {out}"));
    assert_eq!(code, 1, "{out}");
    let ran = &body["ran"][0];
    assert_eq!(
        (
            ran["name"].as_str(),
            ran["ok"].as_bool(),
            ran["exit"].as_i64(),
            ran["files"].as_i64()
        ),
        (Some("shellcheck"), Some(false), Some(1), Some(1)),
        "{out}"
    );
    assert!(ran["output"].as_str().unwrap().contains("指摘がある: a.sh"), "{out}");
    // yamllint is not on PATH, so it is `missing` with the command that installs it, and it did not make the run fail.
    assert_eq!(body["missing"], serde_json::json!(["yamllint"]), "{out}");
    assert!(body["install"].as_str().unwrap().contains("mise install"), "{out}");
    assert_eq!(body["overLimit"], 0, "{out}");
    assert!(body.get("unreadableNames").is_none(), "{out}");
}

#[test]
fn a_linked_tool_that_is_missing_is_told_and_the_linter_still_runs() {
    let (_scratch, root) = tracked("lint-run-linked", &[".github/workflows/ci.yml"]);
    tool(&root, "actionlint", 0, "");
    tool(&root, "yamllint", 0, "");
    let (code, out) = lint(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("✓ actionlint 1 件"), "{out}");
    assert!(
        out.contains("— actionlint の shellcheck 連携は、ツールが無いので実行していない。インストールする: mise install shellcheck"),
        "{out}"
    );
    // The callee present: the line is gone (the pair of the above).
    tool(&root, "shellcheck", 0, "");
    let (code, out) = lint(&root, &[], true);
    assert!(
        code == 0 && out.contains("✓ actionlint 1 件") && !out.contains("連携"),
        "{out}"
    );
}

#[test]
fn a_long_list_is_split_into_batches_and_a_failure_in_a_later_batch_fails_the_run() {
    // 201 files: the first launch gets 200 and the second gets the last one.
    let names: Vec<String> = (0..201).map(|n| format!("f{n:03}.sh")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_scratch, root) = tracked("lint-run-batches", &refs);
    tool(&root, "shellcheck", 1, "f200.sh");
    let (code, out) = lint(&root, &[], true);
    let launches = calls(&root, "shellcheck");
    assert_eq!(
        launches.iter().map(|line| line.split(' ').count()).collect::<Vec<_>>(),
        vec![200, 1],
        "{out}"
    );
    assert_eq!(code, 1, "the failure of a later batch does not reach the run: {out}");
    assert!(
        out.contains("✗ shellcheck 201 件") && out.contains("指摘がある: f200.sh"),
        "{out}"
    );
    // The pair: the same 201 files with a tool that passes everything.
    let (_scratch, root) = tracked("lint-run-batches-pass", &refs);
    tool(&root, "shellcheck", 0, "");
    let (code, out) = lint(&root, &[], true);
    assert_eq!(calls(&root, "shellcheck").len(), 2, "{out}");
    assert!(code == 0 && out.contains("✓ shellcheck 201 件"), "{out}");
}

#[test]
fn names_that_are_not_utf8_are_left_out_and_told() {
    use std::os::unix::ffi::OsStrExt;
    let (_scratch, root) = tracked("lint-run-utf8", &["a.sh"]);
    tool(&root, "shellcheck", 0, "");
    let odd = root.join(std::ffi::OsStr::from_bytes(b"bad\xff.sh"));
    fs::write(&odd, "echo\n").expect("a file with a name that is not UTF-8");
    git(&root, &["add", "-f", "--", "."]);
    let (code, out) = lint(&root, &[], true);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("名前が UTF-8 でないファイル 1 件は、lint の対象にしていない"),
        "{out}"
    );
    assert_eq!(calls(&root, "shellcheck"), vec!["a.sh"], "{out}");
    let (_, out) = lint(&root, &["--json"], true);
    let body: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(body["unreadableNames"], 1, "{out}");
}
