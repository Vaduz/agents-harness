//! Decision table for the `session-stop` hook (the files to pass, staying silent, and reporting, including the 2 groups of linters decided by extension).

use crate::common::{self, Scratch, bare_path, fake_bin, git_tree, text, write};
use crate::{SESSION, calls, context, message, run_hook};
use serde_json::json;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

/// A fake tool that writes the arguments it is given to `<clone>/.tools/calls.log`, tab-separated, and ends with `code`.
fn recorder(root: &Path, name: &str, code: i32) -> PathBuf {
    let log = root.join(".tools/calls.log");
    fake_bin(
        &root.join(".tools"),
        name,
        &format!(
            "IFS=\"$(printf '\\t')\"\necho \"$*\" >> '{}'\nexit {code}",
            log.display()
        ),
    )
}

/// A clone whose check command is the recording tool. It places `edits`, and stacks `ledger` (edits if absent) in the
/// ledger.
fn stop_tree(
    scratch: &Scratch,
    code: i32,
    hint: &str,
    max_files: i64,
    edits: &[&str],
    ledger: Option<&[&str]>,
) -> PathBuf {
    let root = git_tree(scratch, &[(".gitignore", "log/\ntmp/\n")]);
    let tool = recorder(&root, "lint", code);
    write(
        &root,
        ".config/agent-harness.toml",
        &format!(
            "[advisory]\nledger_dir = \"log/agent\"\ndoc_hint = \"{hint}\"\n\n[advisory.lint]\ncommand = [\"{}\"]\n\
             extensions = [\".ts\"]\nmax_files = {max_files}\n",
            tool.display()
        ),
    );
    for name in edits {
        write(&root, name, "export const x = 1;\n");
    }
    let rows = ledger.unwrap_or(edits);
    let mut paths = String::new();
    for rel in rows {
        let _ = writeln!(paths, "{rel}");
    }
    write(&root, &format!("log/agent/{SESSION}.paths"), &paths);
    root
}

fn stop(root: &Path) -> Output {
    run_hook(
        root,
        "session-stop",
        &json!({"cwd": root.display().to_string(), "session_id": SESSION}),
        &[],
    )
}

#[test]
fn stop_passes_only_tracked_targets() {
    // Files that are gitignored (work area), have an excluded extension, or have disappeared are not passed.
    let scratch = Scratch::new("stop-targets");
    let root = stop_tree(
        &scratch,
        0,
        "",
        20,
        &["src/a.ts", "tmp/scratch.ts", "docs/b.md"],
        Some(&["src/a.ts", "tmp/scratch.ts", "docs/b.md", "src/gone.ts"]),
    );
    stop(&root);
    assert_eq!(calls(&root), vec!["src/a.ts"]);
}

#[test]
fn stop_stays_silent_when_it_should() {
    // A turn that touched only files in the work area.
    let scratch = Scratch::new("stop-scratch");
    let root = stop_tree(&scratch, 0, "", 20, &["tmp/scratch.ts"], None);
    let done = stop(&root);
    assert!(calls(&root).is_empty());
    assert_eq!(context(&done), "");
    // The second Stop is skipped because the signature does not change.
    let scratch = Scratch::new("stop-twice");
    let root = stop_tree(&scratch, 0, "", 20, &["src/a.ts"], None);
    stop(&root);
    let first = calls(&root).len();
    assert_eq!(text(&stop(&root).stdout), "");
    assert_eq!(
        calls(&root).len(),
        first,
        "the check ran on the second Stop without changes"
    );
}

#[test]
fn stop_reports_failures_limits_and_doc_hint() {
    let scratch = Scratch::new("stop-fail");
    let root = stop_tree(&scratch, 1, "", 20, &["src/a.ts"], None);
    let done = stop(&root);
    assert!(
        context(&done).contains("このセッションの編集でチェックが失敗する"),
        "{}",
        context(&done)
    );
    assert_eq!(message(&done), "turn の終わりのチェックの指摘が 1 件ある");
    // If the limit is exceeded, it does not run and returns one line.
    let scratch = Scratch::new("stop-limit");
    let root = stop_tree(&scratch, 0, "", 1, &["src/a.ts", "src/b.ts"], None);
    let done = stop(&root);
    assert!(calls(&root).is_empty());
    assert!(
        context(&done).contains("このセッションで編集したチェックの対象が 2 件あるので、自動では実行しない"),
        "{}",
        context(&done)
    );
    // doc_hint is returned only for a turn that touched .md.
    let hint = "文書を触ったら定期精査を回すこと";
    let scratch = Scratch::new("stop-hint");
    let root = stop_tree(&scratch, 0, hint, 20, &["docs/b.md"], None);
    assert!(context(&stop(&root)).contains(hint));
    let scratch = Scratch::new("stop-nohint");
    let root = stop_tree(&scratch, 0, hint, 20, &["src/a.ts"], None);
    assert!(!context(&stop(&root)).contains(hint));
}

// In an English environment (`common::LANG_ENV` overridden to en), the Stop notice and headings become English. The Japanese pair is stop_reports_failures_limits_and_doc_hint above.
#[test]
fn stop_reports_in_english() {
    let scratch = Scratch::new("stop-fail-en");
    let root = stop_tree(&scratch, 1, "", 20, &["src/a.ts"], None);
    let done = run_hook(
        &root,
        "session-stop",
        &json!({"cwd": root.display().to_string(), "session_id": SESSION}),
        &[(common::LANG_ENV, "en".to_string())],
    );
    assert!(
        context(&done).starts_with("The check fails on the edits of this session:\n"),
        "{}",
        context(&done)
    );
    assert_eq!(message(&done), "the end-of-turn check returned 1 note");
}

/// Fake tools placed on PATH. They write the arguments they are given to `<clone>/.tools/<name>.log`, output one line of
/// finding, and end with `code`.
fn fake_tool(root: &Path, name: &str, code: i32) -> PathBuf {
    let log = root.join(format!(".tools/{name}.log"));
    fake_bin(
        &root.join(".tools/bin"),
        name,
        &format!(
            "echo \"$*\" >> '{}'\necho \"指摘がある: $1\"\nexit {code}",
            log.display()
        ),
    )
}

fn tool_calls(root: &Path, name: &str) -> Vec<String> {
    fs::read_to_string(root.join(format!(".tools/{name}.log")))
        .map_or_default(|text| text.lines().map(str::to_string).collect())
}

/// A PATH with the fake tools' location at the head (a PATH with no tools if `with_tools` is false).
fn stop_path(root: &Path, with_tools: bool) -> Vec<(&'static str, String)> {
    let bare = bare_path(root.parent().unwrap());
    let path = if with_tools {
        format!("{}:{bare}", root.join(".tools/bin").display())
    } else {
        bare
    };
    vec![("PATH", path)]
}

fn stop_with(root: &Path, env: &[(&str, String)]) -> Output {
    run_hook(
        root,
        "session-stop",
        &json!({"cwd": root.display().to_string(), "session_id": SESSION}),
        env,
    )
}

#[test]
fn stop_runs_the_extension_linters_through_lint_json() {
    // Pass the edited .sh to shellcheck. Do not pass .md (no off-the-shelf tool is applied).
    let scratch = Scratch::new("stop-linters");
    let root = stop_tree(&scratch, 0, "", 20, &["tools/deploy.sh", "docs/b.md"], None);
    fake_tool(&root, "shellcheck", 0);
    stop_with(&root, &stop_path(&root, true));
    assert_eq!(tool_calls(&root, "shellcheck"), vec!["tools/deploy.sh"]);
    // It reports when it fails.
    let scratch = Scratch::new("stop-linters-fail");
    let root = stop_tree(&scratch, 0, "", 20, &["tools/deploy.sh"], None);
    fake_tool(&root, "shellcheck", 1);
    let body = context(&stop_with(&root, &stop_path(&root, true)));
    assert!(
        body.contains("このセッションの編集で shellcheck が失敗する:\n指摘がある: tools/deploy.sh"),
        "{body}"
    );
    // When the tool is absent, it only returns one line with the command to install it (it does not return a failure).
    let scratch = Scratch::new("stop-linters-missing");
    let root = stop_tree(&scratch, 0, "", 20, &["tools/deploy.sh"], None);
    let body = context(&stop_with(&root, &stop_path(&root, false)));
    assert!(
        body.contains(
            "shellcheck のツールが無いので、その分はチェックしていない。インストール: mise install shellcheck"
        ),
        "{body}"
    );
    assert!(!body.contains("失敗する"), "{body}");
    // On a turn that did not touch a target extension, it does not even report the absence of the tool.
    let scratch = Scratch::new("stop-linters-docs");
    let root = stop_tree(&scratch, 0, "", 20, &["docs/b.md"], None);
    let body = context(&stop_with(&root, &stop_path(&root, false)));
    assert!(!body.contains("mise install"), "{body}");
}

#[test]
fn stop_reports_linked_tools_that_are_missing() {
    let note = "actionlint の shellcheck 連携は、ツールが無いので実行していない";
    // actionlint and yamllint exist, and only the callee shellcheck is nowhere.
    let scratch = Scratch::new("stop-linked");
    let root = stop_tree(&scratch, 0, "", 20, &[".github/workflows/ci.yml"], None);
    fake_tool(&root, "actionlint", 0);
    fake_tool(&root, "yamllint", 0);
    let body = context(&stop_with(&root, &stop_path(&root, true)));
    assert!(
        body.contains(&format!("{note}。インストール: mise install shellcheck")),
        "{body}"
    );
    // If the callee exists, that line does not appear.
    let scratch = Scratch::new("stop-linked-present");
    let root = stop_tree(&scratch, 0, "", 20, &[".github/workflows/ci.yml"], None);
    fake_tool(&root, "actionlint", 0);
    fake_tool(&root, "yamllint", 0);
    fake_tool(&root, "shellcheck", 0);
    let body = context(&stop_with(&root, &stop_path(&root, true)));
    assert!(!body.contains(note), "{body}");
}

/// A clone whose own check command (`[advisory.lint] command`) is a script with the given body, with `src/a.ts` edited.
fn stop_tree_with_script(scratch: &Scratch, body: &str) -> PathBuf {
    let root = stop_tree(scratch, 0, "", 20, &["src/a.ts"], None);
    let script = fake_bin(&root.join(".tools"), "own-lint", body);
    let config = fs::read_to_string(root.join(".config/agent-harness.toml")).unwrap();
    write(
        &root,
        ".config/agent-harness.toml",
        &config.replace(
            &format!("[\"{}\"]", root.join(".tools/lint").display()),
            &format!("[\"{}\"]", script.display()),
        ),
    );
    root
}

#[test]
fn stop_returns_the_output_of_a_failing_check_whichever_stream_it_wrote() {
    // Failing examples: the first stream with output is returned. stdout wins over stderr, and stderr is read when stdout is empty.
    for (label, script, want, not_want) in [
        (
            "stdout",
            "echo 'out: 指摘'\necho 'err: 雑音' >&2\nexit 1",
            "out: 指摘",
            "err: 雑音",
        ),
        ("stderr", "echo 'err: 指摘' >&2\nexit 1", "err: 指摘", ""),
        ("no output", "exit 1", "チェックが失敗した", ""),
    ] {
        let scratch = Scratch::new("stop-own-lint-streams");
        let root = stop_tree_with_script(&scratch, script);
        let body = context(&stop(&root));
        assert!(
            body.starts_with("このセッションの編集でチェックが失敗する:\n") && body.contains(want),
            "{label}: {body}"
        );
        assert!(not_want.is_empty() || !body.contains(not_want), "{label}: {body}");
    }
    // Passing example: the same script ending with 0 returns nothing, whatever it wrote.
    let scratch = Scratch::new("stop-own-lint-pass");
    let root = stop_tree_with_script(&scratch, "echo 'out: 警告'\necho 'err: 警告' >&2\nexit 0");
    assert_eq!(context(&stop(&root)), "");
}

#[test]
fn stop_keeps_the_last_part_of_a_long_output() {
    // 3000 lines of numbers: only the tail (the last 1800 characters) is returned, so the end of the output (where a linter
    // puts its summary) is the part that stays.
    let scratch = Scratch::new("stop-own-lint-long");
    let root = stop_tree_with_script(
        &scratch,
        "i=0\nwhile [ $i -lt 3000 ]; do echo \"line-$i\"; i=$((i+1)); done\nexit 1",
    );
    let body = context(&stop(&root));
    let output = body
        .strip_prefix("このセッションの編集でチェックが失敗する:\n")
        .expect(&body);
    assert_eq!(output.chars().count(), 1800, "{}", output.len());
    assert!(output.ends_with("line-2999"), "{output}");
    assert!(!output.contains("line-0\n"), "the beginning of the output remains");
    // Short output is returned whole (the pair).
    let scratch = Scratch::new("stop-own-lint-short");
    let root = stop_tree_with_script(&scratch, "echo 'line-0'\necho 'line-1'\nexit 1");
    assert!(context(&stop(&root)).ends_with("line-0\nline-1"));
}

#[test]
fn stop_stays_silent_when_the_check_cannot_be_started() {
    // A check command that is not an executable file cannot be started, and that is not reported as a failure of the edits.
    // Failing example: the same command made executable fails and is reported.
    let scratch = Scratch::new("stop-own-lint-spawn");
    let root = stop_tree_with_script(&scratch, "exit 1");
    let script = root.join(".tools/own-lint");
    let mut mode = fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut mode, 0o644);
    fs::set_permissions(&script, mode).unwrap();
    let done = stop(&root);
    assert_eq!(context(&done), "");
    assert_eq!(text(&done.stdout), "");
    let scratch = Scratch::new("stop-own-lint-spawn-pair");
    let root = stop_tree_with_script(&scratch, "exit 1");
    assert!(context(&stop(&root)).contains("失敗する"));
}

#[test]
fn stop_runs_again_when_an_edited_file_changed_and_not_otherwise() {
    let scratch = Scratch::new("stop-again");
    let root = stop_tree(&scratch, 0, "", 20, &["src/a.ts"], None);
    stop(&root);
    stop(&root);
    assert_eq!(calls(&root).len(), 1, "ran on the second time without changes");
    // A change of the content (the size changes, so the signature changes even within the same timestamp) runs it again.
    write(&root, "src/a.ts", "export const x = 12345;\n");
    stop(&root);
    assert_eq!(calls(&root).len(), 2, "did not run although there was a change");
    // The file disappearing is a change too, and a deleted file is not passed to the check.
    fs::remove_file(root.join("src/a.ts")).unwrap();
    stop(&root);
    assert_eq!(calls(&root).len(), 2, "a deleted file was passed to the check");
}

#[test]
fn stop_returns_the_limit_line_of_the_extension_linters_and_runs_them_at_the_limit() {
    // Two .sh edits against a limit of 1: the linters decided by extension are not run, and the line says how many.
    let scratch = Scratch::new("stop-linters-limit");
    let root = stop_tree(&scratch, 0, "", 1, &["tools/a.sh", "tools/b.sh"], None);
    fake_tool(&root, "shellcheck", 1);
    let body = context(&stop_with(&root, &stop_path(&root, true)));
    assert!(
        body.contains("拡張子ごとのチェックの対象が 2 件あるので、自動では実行しない"),
        "{body}"
    );
    assert!(
        tool_calls(&root, "shellcheck").is_empty(),
        "ran although the limit was exceeded"
    );
    // At the limit it runs (the pair).
    let scratch = Scratch::new("stop-linters-at-limit");
    let root = stop_tree(&scratch, 0, "", 2, &["tools/a.sh", "tools/b.sh"], None);
    fake_tool(&root, "shellcheck", 1);
    let body = context(&stop_with(&root, &stop_path(&root, true)));
    assert!(body.contains("このセッションの編集で shellcheck が失敗する"), "{body}");
    assert_eq!(tool_calls(&root, "shellcheck").len(), 1);
}

#[test]
fn stop_lists_every_missing_tool_in_one_line() {
    let scratch = Scratch::new("stop-linters-two-missing");
    let root = stop_tree(&scratch, 0, "", 20, &["tools/deploy.sh", "conf/a.yml"], None);
    let body = context(&stop_with(&root, &stop_path(&root, false)));
    let line = body
        .lines()
        .find(|line| line.contains("のツールが無いので、その分はチェックしていない"))
        .unwrap_or_else(|| panic!("{body}"));
    assert!(
        line.starts_with("shellcheck・yamllint のツールが無い")
            || line.starts_with("yamllint・shellcheck のツールが無い"),
        "{line}"
    );
    assert_eq!(
        body.matches("のツールが無いので").count(),
        1,
        "a separate line for each tool: {body}"
    );
}
