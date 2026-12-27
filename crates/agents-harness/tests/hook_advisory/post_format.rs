//! Decision table for the `post-format` hook.

use crate::common::{Scratch, copy_exec, fake_bin, git_tree, text, write};
use crate::{SESSION, calls, context, message, run_hook};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

fn format_tree(scratch: &Scratch, code: i32, extra: &str) -> PathBuf {
    let root = git_tree(
        scratch,
        &[(".gitignore", "log/\ntmp/\n"), ("src/a.ts", "x\n"), ("gen/b.ts", "x\n")],
    );
    let tool = root.join(".tools/fmt");
    fake_bin(
        &root.join(".tools"),
        "fmt",
        &format!(
            "echo \"$*\" >> '{}'\necho formatted >> \"$1\"\n[ {code} -eq 0 ] || echo \"fmt: $1 が読めない\" >&2\nexit {code}",
            root.join(".tools/calls.log").display()
        ),
    );
    write(
        &root,
        ".config/agent-harness.toml",
        &format!(
            "[advisory.format]\ncommand = [\"{}\"]\nextensions = [\".ts\"]\n{extra}",
            tool.display()
        ),
    );
    root
}

fn post_format(root: &Path, path: &str) -> Output {
    let payload = json!({"cwd": root.display().to_string(), "session_id": SESSION, "tool_name": "Edit", "tool_input": {"file_path": path}});
    run_hook(root, "post-format", &payload, &[])
}

#[test]
fn post_format_formats_and_records() {
    let scratch = Scratch::new("format");
    let root = format_tree(&scratch, 0, "ignore_path = \".formatignore\"\n");
    write(&root, ".formatignore", "gen/\n");
    write(&root, "tmp/c.ts", "x\n");
    let done = post_format(&root, &root.join("src/a.ts").display().to_string());
    assert_eq!(
        context(&done),
        "この編集の直後に整形が掛かった: src/a.ts。ディスク上の内容が変わったので、このファイルを次に編集する前に読み直すこと。"
    );
    assert_eq!(calls(&root), vec!["src/a.ts"]);
    // Gitignored files, the additional exclusion table, files with an excluded extension, and files outside the clone
    // are not formatted (other than those outside the clone, they are stacked in the ledger).
    for path in ["tmp/c.ts", "gen/b.ts", "README.md", "/etc/hostname"] {
        assert_eq!(text(&post_format(&root, path).stdout), "", "{path}");
    }
    assert_eq!(calls(&root), vec!["src/a.ts"]);
    let ledger = fs::read_to_string(root.join(format!("log/agent/{SESSION}.paths"))).unwrap();
    assert_eq!(ledger, "src/a.ts\ntmp/c.ts\ngen/b.ts\nREADME.md\n");
}

#[test]
fn post_format_reports_failures() {
    let scratch = Scratch::new("format-fail");
    let root = format_tree(&scratch, 1, "");
    let done = post_format(&root, "src/a.ts");
    assert_eq!(message(&done), "整形が通らなかった: src/a.ts: fmt: src/a.ts が読めない");
    // If the head of argv is not found in the clone, it stays silent (a clone with no dependencies installed does not
    // report a failure every time).
    write(
        &root,
        ".config/agent-harness.toml",
        "[advisory.format]\ncommand = [\"node_modules/.bin/prettier\"]\nextensions = [\".ts\"]\n",
    );
    assert_eq!(text(&post_format(&root, "src/a.ts").stdout), "");
}

/// A clone with a formatter whose script body is given (it formats `src/a.ts` and `src/b.ts`).
fn format_tree_with_script(scratch: &Scratch, body: &str) -> PathBuf {
    let root = git_tree(
        scratch,
        &[(".gitignore", "log/\ntmp/\n"), ("src/a.ts", "x\n"), ("src/b.ts", "x\n")],
    );
    let tool = fake_bin(&root.join(".tools"), "fmt", body);
    write(
        &root,
        ".config/agent-harness.toml",
        &format!(
            "[advisory.format]\ncommand = [\"{}\"]\nextensions = [\".ts\"]\n",
            tool.display()
        ),
    );
    root
}

fn post_format_payload(root: &Path, tool_input: &Value) -> Output {
    let payload = json!({"cwd": root.display().to_string(), "session_id": SESSION, "tool_name": "MultiEdit", "tool_input": tool_input});
    run_hook(root, "post-format", &payload, &[])
}

fn ledger(root: &Path) -> String {
    fs::read_to_string(root.join(format!("log/agent/{SESSION}.paths"))).unwrap_or_default()
}

#[test]
fn post_format_reads_the_write_target_of_every_tool_shape() {
    let scratch = Scratch::new("format-shapes");
    let root = format_tree_with_script(&scratch, "echo formatted >> \"$1\"");
    // MultiEdit: the paths inside `edits` are targets too, and an element that is not an object or has no path is skipped.
    let done = post_format_payload(
        &root,
        &json!({"file_path": "src/a.ts", "edits": [{"file_path": "src/b.ts"}, "x", {"old_string": "y"}, {"file_path": ""}]}),
    );
    assert_eq!(
        context(&done),
        "この編集の直後に整形が掛かった: src/a.ts / src/b.ts。ディスク上の内容が変わったので、このファイルを次に編集する前に読み直すこと。"
    );
    assert_eq!(ledger(&root), "src/a.ts\nsrc/b.ts\n");
    // NotebookEdit has its own key.
    let scratch = Scratch::new("format-notebook");
    let root = format_tree_with_script(&scratch, "echo formatted >> \"$1\"");
    let done = post_format_payload(&root, &json!({"notebook_path": "src/a.ts"}));
    assert!(context(&done).contains("src/a.ts"), "{}", context(&done));
    assert_eq!(ledger(&root), "src/a.ts\n");
    // Without a target nothing is formatted and nothing is recorded: no tool_input, a tool_input that is not an object (a
    // string or a number), and an empty object.
    let scratch = Scratch::new("format-no-target");
    let root = format_tree_with_script(&scratch, "echo formatted >> \"$1\"");
    for payload in [
        json!({"cwd": root.display().to_string(), "session_id": SESSION, "tool_name": "Edit"}),
        json!({"cwd": root.display().to_string(), "session_id": SESSION, "tool_input": "src/a.ts"}),
        json!({"cwd": root.display().to_string(), "session_id": SESSION, "tool_input": 7}),
        json!({"cwd": root.display().to_string(), "session_id": SESSION, "tool_input": {}}),
    ] {
        let done = run_hook(&root, "post-format", &payload, &[]);
        assert_eq!(text(&done.stdout), "", "{payload}");
    }
    assert_eq!(ledger(&root), "");
    assert_eq!(fs::read_to_string(root.join("src/a.ts")).unwrap(), "x\n");
}

#[test]
fn post_format_tells_only_what_it_rewrote() {
    // A formatter that succeeds without changing the file: nothing to tell (the file on disk is as the editor left it).
    // Failing example of the pair: the formatter that rewrites it is told (`post_format_formats_and_records`).
    let scratch = Scratch::new("format-noop");
    let root = format_tree_with_script(&scratch, "exit 0");
    assert_eq!(text(&post_format(&root, "src/a.ts").stdout), "");
    assert_eq!(ledger(&root), "src/a.ts\n");
    // One file rewritten and one that fails in the same edit: the rewritten one is told to Claude, and the failure to the person.
    let scratch = Scratch::new("format-mixed");
    let root = format_tree_with_script(
        &scratch,
        "case \"$1\" in src/b.ts) echo 'b.ts は読めない' >&2; exit 1;; esac\necho formatted >> \"$1\"",
    );
    let done = post_format_payload(
        &root,
        &json!({"edits": [{"file_path": "src/a.ts"}, {"file_path": "src/b.ts"}]}),
    );
    assert!(
        context(&done).contains("整形が掛かった: src/a.ts。"),
        "{}",
        context(&done)
    );
    assert!(!context(&done).contains("src/b.ts"), "{}", context(&done));
    assert_eq!(message(&done), "整形が通らなかった: src/b.ts: b.ts は読めない");
}

#[test]
fn post_format_reports_the_first_line_of_a_failure_from_either_stream() {
    // Failing examples: the first line of stderr, else of stdout, else a fixed sentence.
    for (label, script, want) in [
        (
            "stderr",
            "echo '一行目' >&2\necho '二行目' >&2\nexit 1",
            "整形が通らなかった: src/a.ts: 一行目",
        ),
        (
            "stdout",
            "echo 'out の一行目'\necho 'out の二行目'\nexit 1",
            "整形が通らなかった: src/a.ts: out の一行目",
        ),
        (
            "no output",
            "exit 1",
            "整形が通らなかった: src/a.ts: 整形コマンドが失敗した",
        ),
    ] {
        let scratch = Scratch::new("format-streams");
        let root = format_tree_with_script(&scratch, script);
        assert_eq!(message(&post_format(&root, "src/a.ts")), want, "{label}");
        assert_eq!(fs::read_to_string(root.join("src/a.ts")).unwrap(), "x\n", "{label}");
    }
}

#[test]
fn post_format_stays_silent_when_the_formatter_cannot_be_started_or_the_file_is_gone() {
    // A formatter that is not an executable file, and a command whose name is not found anywhere, cannot be started: that is not
    // reported (the pair of the failing formatter above, which is reported).
    let scratch = Scratch::new("format-spawn");
    let root = format_tree_with_script(&scratch, "echo formatted >> \"$1\"");
    let script = root.join(".tools/fmt");
    let mut mode = fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut mode, 0o644);
    fs::set_permissions(&script, mode).unwrap();
    let done = post_format(&root, "src/a.ts");
    assert_eq!(text(&done.stdout), "");
    write(
        &root,
        ".config/agent-harness.toml",
        "[advisory.format]\ncommand = [\"no-such-formatter-anywhere\"]\nextensions = [\".ts\"]\n",
    );
    assert_eq!(text(&post_format(&root, "src/a.ts").stdout), "");
    // A file that is not there (deleted after the edit): nothing is run on it, and the edit is still recorded.
    let scratch = Scratch::new("format-gone");
    let root = format_tree_with_script(&scratch, "echo formatted >> \"$1\"");
    assert_eq!(text(&post_format(&root, "src/gone.ts").stdout), "");
    assert_eq!(ledger(&root), "src/gone.ts\n");
    assert!(calls(&root).is_empty());
}

#[test]
fn post_format_reports_a_formatter_that_does_not_finish() {
    // The hook gives the formatter `timeout_seconds` (default 15; the default and its line are checked by the unit test of
    // the hook). This is the one table here that waits for the limit, so it sets 1 second.
    let scratch = Scratch::new("format-timeout");
    let sleeper = scratch.path.join("format-timeout-sleeper");
    copy_exec(Path::new("/bin/sleep"), &sleeper);
    let root = format_tree_with_script(&scratch, &format!("\"{}\" 600", sleeper.display()));
    let config = root.join(".config/agent-harness.toml");
    let current = fs::read_to_string(&config).unwrap();
    write(
        &root,
        ".config/agent-harness.toml",
        &format!("{current}timeout_seconds = 1\n"),
    );
    let done = post_format(&root, "src/a.ts");
    assert_eq!(
        message(&done),
        "整形が通らなかった: src/a.ts: 整形が 1 秒で終わらなかった"
    );
    assert_eq!(fs::read_to_string(root.join("src/a.ts")).unwrap(), "x\n");
    // Failing example: what the formatter started (the sleeper under the sh) is stopped with it, not left without a parent.
    assert!(
        gone(&sleeper),
        "the process the formatter started stayed after the cut off"
    );
}

/// Waits up to `EVENT_LIMIT` for the processes that have `marker` in their argv to be gone (reads /proc).
fn gone(marker: &Path) -> bool {
    let marker = marker.display().to_string();
    let alive = || {
        fs::read_dir("/proc").unwrap().flatten().any(|entry| {
            fs::read(entry.path().join("cmdline")).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(&marker))
        })
    };
    let limit = std::time::Instant::now() + crate::common::EVENT_LIMIT;
    while alive() && std::time::Instant::now() < limit {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    !alive()
}

#[test]
fn post_format_leaves_a_formatter_that_finishes_in_time_as_before() {
    // Passing example: a formatter that ends within the limit and starts a process of its own that it waits for is
    // not stopped, and the result is the same as for any formatter that finishes (rewritten file, no line).
    let scratch = Scratch::new("format-in-time");
    let root = format_tree_with_script(&scratch, "/bin/sleep 0.2\necho formatted >> \"$1\"");
    let config = root.join(".config/agent-harness.toml");
    let current = fs::read_to_string(&config).unwrap();
    write(
        &root,
        ".config/agent-harness.toml",
        &format!("{current}timeout_seconds = 20\n"),
    );
    let done = post_format(&root, "src/a.ts");
    assert_eq!(message(&done), "");
    assert_eq!(fs::read_to_string(root.join("src/a.ts")).unwrap(), "x\nformatted\n");
}

#[test]
fn post_format_returns_when_a_formatter_that_ended_leaves_a_process_holding_its_output() {
    // Failing example: the formatter ends at once with exit 0 but leaves a process (the sleeper) that keeps its stdout, so the pipe stays
    // open. The hook returns within about a second of the formatter's end, not when the sleeper ends (600 seconds here, 20 in the
    // reproduction), and not by the limit (`timeout_seconds` is 600 here). The sleeper is left, not stopped: the formatter ended on its own.
    let scratch = Scratch::new("format-holder");
    let sleeper = scratch.path.join("format-holder-sleeper");
    copy_exec(Path::new("/bin/sleep"), &sleeper);
    let root = format_tree_with_script(
        &scratch,
        &format!("echo formatted >> \"$1\"\n\"{}\" 600 &\nexit 0", sleeper.display()),
    );
    let config = root.join(".config/agent-harness.toml");
    let current = fs::read_to_string(&config).unwrap();
    write(
        &root,
        ".config/agent-harness.toml",
        &format!("{current}timeout_seconds = 600\n"),
    );
    let started = std::time::Instant::now();
    let done = post_format(&root, "src/a.ts");
    let elapsed = started.elapsed();
    let _ = std::process::Command::new("pkill")
        .arg("-KILL")
        .arg("-f")
        .arg(&sleeper)
        .status();
    assert!(
        elapsed < crate::common::EVENT_LIMIT,
        "the hook waited for the holder: {elapsed:?}"
    );
    assert_eq!(message(&done), "");
    assert_eq!(fs::read_to_string(root.join("src/a.ts")).unwrap(), "x\nformatted\n");
    assert!(gone(&sleeper));
}
