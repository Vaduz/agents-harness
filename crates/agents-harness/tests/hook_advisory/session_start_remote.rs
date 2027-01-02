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
/// Launches `hook session-start-remote` as the cloud does and returns (exit code, standard output, standard error). The
/// PATH has the system's commands, which `run_hook` does not give.
fn start_remote_with(root: &Path, install: &str) -> (i32, String, String) {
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
    (done.status.code().unwrap_or(-1), text(&done.stdout), text(&done.stderr))
}

/// Failing examples: an install that does not complete is one line in the context of the agent and for the person, with
/// the command to run by hand; a failing step stops the rest (set -e), and a failure in the middle of a pipe counts
/// (pipefail). Passing example: an install that ends with 0 prints nothing on standard output. The hook exits 0 in both,
/// so the host reads the line whatever the code of the command was (2 would make it ignore the output).
#[test]
fn start_remote_tells_the_agent_of_an_install_that_did_not_complete() {
    let scratch = Scratch::new("start-remote-fail");
    let root = git_tree(&scratch, &[]);
    for (install, code) in [
        ("exit 7", "7"),
        ("exit 2", "2"),
        ("false; echo reached >&2", "1"),
        ("false | cat", "1"),
    ] {
        let (status, out, err) = start_remote_with(&root, install);
        assert_eq!(status, 0, "{install}: {err}");
        assert!(
            !err.lines().any(|line| line == "reached"),
            "set -e is not in effect: {err}"
        );
        let body: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|why| panic!("{install}: {why}: {out}"));
        let context = body["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap_or_default();
        assert!(
            context.contains(&format!("終了コード {code} で終わった"))
                && context.contains(&format!("手動で実行する: {install}")),
            "{install}: {context:?}"
        );
        assert_eq!(body["systemMessage"].as_str(), Some(context), "{install}");
    }
    let (status, out, err) = start_remote_with(&root, "true | cat");
    assert_eq!((status, out.as_str()), (0, ""), "{err}");
}

/// The limit of this hook stays under the timeout of the wiring: a hook the host cuts off tells nothing.
#[test]
fn start_remote_cuts_the_install_off_before_the_host_cuts_the_hook_off() {
    let wiring = std::fs::read_to_string(common::repo_root().join("src/agents_harness/wiring/claude-settings.json"))
        .expect("wiring");
    let wiring: serde_json::Value = serde_json::from_str(&wiring).expect("json");
    let timeout = wiring["hooks"]["SessionStart"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|block| block["hooks"].as_array().into_iter().flatten())
        .find(|hook| {
            hook["command"]
                .as_str()
                .is_some_and(|line| line.ends_with(" session-start-remote"))
        })
        .and_then(|hook| hook["timeout"].as_u64());
    let source =
        std::fs::read_to_string(common::repo_root().join("crates/agents-harness/src/hooks/session_start_remote.rs"))
            .expect("source");
    let limit = source
        .lines()
        .find_map(|line| line.strip_prefix("const INSTALL_TIMEOUT: u64 = "))
        .and_then(|rest| rest.trim_end_matches(';').parse::<u64>().ok());
    assert!(
        limit.zip(timeout).is_some_and(|(limit, timeout)| limit + 30 <= timeout),
        "{limit:?} {timeout:?}"
    );
}
