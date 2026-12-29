//! Decision table for the `session-start-remote` hook.

use crate::common::{self, Scratch, bare_path, git_tree, text, write};
use crate::run_hook;
use serde_json::json;
use std::path::Path;

#[test]
fn start_remote_runs_the_node_install_only_in_the_cloud() {
    let scratch = Scratch::new("start-remote");
    let root = git_tree(&scratch, &[]);
    write(
        &root,
        ".config/agent-harness.toml",
        "[node]\nenabled = true\ninstall = \"echo installing\"\n",
    );
    let payload = json!({"cwd": root.display().to_string()});
    let local = run_hook(&root, "session-start-remote", &payload, &[]);
    assert_eq!(
        (text(&local.stdout), text(&local.stderr)),
        (String::new(), String::new())
    );
    let remote = vec![("CLAUDE_CODE_REMOTE", "true".to_string())];
    let done = run_hook(&root, "session-start-remote", &payload, &remote);
    assert_eq!(
        text(&done.stdout),
        "",
        "nothing is written to stdout because it goes into the model context"
    );
    assert_eq!(
        text(&done.stderr),
        "クラウドのセッション準備: echo installing\ninstalling\n"
    );
    write(
        &root,
        ".config/agent-harness.toml",
        "[node]\nenabled = false\ninstall = \"echo installing\"\n",
    );
    let done = run_hook(&root, "session-start-remote", &payload, &remote);
    assert_eq!(
        text(&done.stderr),
        "[node] install が空（か node が無効）なので、クラウドのセッションの準備はしない\n"
    );
}

/// A form where the child ends without reading standard input. If the input is larger than the
/// pipe capacity (64 KiB on Linux), the write waits until the child ends, and when the child ends it gets EPIPE (Broken
/// pipe) (it happens every time without fluctuation). A plain write fails (a failing example; the form in which the
/// pairs that launch the hook sometimes failed), and `output_with_input` returns the child's exit code and output (a
/// passing example).
///
/// Launches `hook session-start-remote` as the cloud does and returns (exit code, standard error). Unlike `run_hook` it does
/// not require the exit code to be 0.
fn start_remote_with(root: &Path, install: &str) -> (i32, String) {
    write(
        root,
        ".config/agent-harness.toml",
        &format!("[node]\nenabled = true\ninstall = \"{install}\"\n"),
    );
    let outside = root.parent().unwrap();
    let mut command = std::process::Command::new(common::bin());
    command
        .args(["hook", "session-start-remote"])
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("HOME", outside)
        .env("PATH", format!("/usr/bin:/bin:{}", bare_path(outside)))
        .env("CLAUDE_CODE_REMOTE", "true")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    let done = common::output_with_input(
        &mut command,
        json!({"cwd": root.display().to_string()}).to_string().as_bytes(),
    );
    (done.status.code().unwrap_or(-1), text(&done.stderr))
}

#[test]
fn start_remote_passes_the_failure_of_the_install_on() {
    // Failing examples: the exit code of the install is the hook's exit code, a failing step stops the rest (set -e), and a
    // failure in the middle of a pipe counts (pipefail).
    let scratch = Scratch::new("start-remote-fail");
    let root = git_tree(&scratch, &[]);
    let (code, err) = start_remote_with(&root, "exit 7");
    assert_eq!(code, 7, "{err}");
    let (code, err) = start_remote_with(&root, "false; echo reached >&2");
    assert!(
        code != 0 && !err.lines().any(|line| line == "reached"),
        "set -e is not in effect: {code} {err}"
    );
    let (code, err) = start_remote_with(&root, "false | cat");
    assert!(code != 0, "pipefail is not in effect: {code} {err}");
    // Passing example: an install that ends with 0 gives 0.
    let (code, err) = start_remote_with(&root, "true | cat");
    assert_eq!(code, 0, "{err}");
}
