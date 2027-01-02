//! Decision table for what a cloud session keeps of `[node] install` and gives back after `/clear`
//! (→ docs/decisions/hooks.md#クラウドの-clear-の後はセッションの開始で-node-install-が書いた環境を戻す).
//!
//! The host gives each hook an environment file of its own in a directory named after the session, and `/clear` starts a new
//! session id with an empty one. Each case here hands the hooks files in the same way.

use crate::common::{self, Scratch, bare_path, git_tree, text, write};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The record, relative to the root of the clone.
const RECORD: &str = ".git/agents-harness-node-install.json";

fn clone_with(scratch: &Scratch, install: &str) -> PathBuf {
    let root = git_tree(scratch, &[("package.json", "{}\n")]);
    configure(&root, install);
    root
}

fn configure(root: &Path, install: &str) {
    let quoted = install.replace('\\', "\\\\").replace('"', "\\\"");
    write(
        root,
        ".config/agent-harness.toml",
        &format!("[node]\nenabled = true\ninstall = \"{quoted}\"\n"),
    );
}

/// `hook <name>` with the environment file `env_file`. The PATH has the system's commands, which the command of
/// `[node] install` may use.
fn launch(root: &Path, name: &str, env_file: &Path, env: &[(&str, &str)]) -> Command {
    let outside = root.parent().unwrap();
    let mut command = Command::new(common::bin());
    command
        .args(["hook", name])
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("HOME", outside)
        .env("PATH", format!("/usr/bin:/bin:{}", bare_path(outside)))
        .env("XDG_RUNTIME_DIR", outside.join("runtime"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("CLAUDE_ENV_FILE", env_file)
        .envs(env.iter().copied());
    command
}

/// Launches the hook and returns what it wrote.
fn hook(root: &Path, name: &str, source: &str, env_file: &Path, env: &[(&str, &str)]) -> Value {
    let mut command = launch(root, name, env_file, env);
    let payload = json!({"cwd": root.display().to_string(), "source": source});
    let done = common::output_with_input(&mut command, payload.to_string().as_bytes());
    assert_eq!(done.status.code(), Some(0), "{name}: {}", text(&done.stderr));
    let out = text(&done.stdout);
    if out.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&out).unwrap_or_else(|why| panic!("{name}: {why}: {out}"))
    }
}

const CLOUD: &[(&str, &str)] = &[("CLAUDE_CODE_REMOTE", "true")];

fn start(root: &Path, env_file: &Path) -> Value {
    hook(root, "session-start-remote", "startup", env_file, CLOUD)
}

fn clear(root: &Path, env_file: &Path) -> Value {
    hook(root, "session-start", "clear", env_file, CLOUD)
}

fn context(body: &Value) -> &str {
    body["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or_default()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Passing example: the lines the command wrote at the start are in the environment file of the conversation after `/clear`,
/// once, and nothing is said. The command runs at the start only. Failing examples for the pair: outside a cloud session, and
/// after a compaction, nothing is written.
#[test]
fn clear_gives_back_what_the_node_install_wrote_at_the_start_of_a_cloud_session() {
    let scratch = Scratch::new("record-replay");
    let root = clone_with(
        &scratch,
        "echo 'export PREPARED=1' >> \"$CLAUDE_ENV_FILE\"; echo ran >> ran.log",
    );
    let first = scratch.path.join("start.sh");
    assert_eq!(start(&root, &first), Value::Null);
    assert_eq!(read(&first), "export PREPARED=1\n");

    let after = scratch.path.join("clear.sh");
    assert_eq!(clear(&root, &after), Value::Null);
    assert_eq!(read(&after), "export PREPARED=1\n");
    // A second `/clear` of the same session.
    let again = scratch.path.join("clear-again.sh");
    assert_eq!(clear(&root, &again), Value::Null);
    assert_eq!(read(&again), "export PREPARED=1\n");
    assert_eq!(read(&root.join("ran.log")), "ran\n", "the command ran at a /clear");

    for (label, source, env) in [
        ("local", "clear", &[][..]),
        ("not-true", "clear", &[("CLAUDE_CODE_REMOTE", "1")][..]),
        ("compact", "compact", CLOUD),
    ] {
        let file = scratch.path.join(format!("{label}.sh"));
        assert_eq!(hook(&root, "session-start", source, &file, env), Value::Null, "{label}");
        assert!(!file.exists(), "{label}: {}", read(&file));
    }
}

/// On `resume` the host hands the hook the file it had, which holds the lines of the earlier run. What is kept is what the last
/// run wrote: failing example for the other form, the lines would be there twice after `/clear`.
#[test]
fn a_second_start_replaces_what_is_kept() {
    let scratch = Scratch::new("record-resume");
    let root = clone_with(&scratch, "echo 'export FIRST=1' >> \"$CLAUDE_ENV_FILE\"");
    let file = scratch.path.join("start.sh");
    start(&root, &file);
    start(&root, &file);
    assert_eq!(read(&file), "export FIRST=1\nexport FIRST=1\n");
    let after = scratch.path.join("clear.sh");
    clear(&root, &after);
    assert_eq!(read(&after), "export FIRST=1\n");

    // A later start with another command, as a container restored from a cache has: nothing of the earlier one comes back.
    configure(&root, "printf 'export SECOND=2' >> \"$CLAUDE_ENV_FILE\"");
    start(&root, &scratch.path.join("second.sh"));
    let after = scratch.path.join("clear-second.sh");
    clear(&root, &after);
    assert_eq!(read(&after), "export SECOND=2\n");

    // And one whose settings have no command any more.
    configure(&root, "");
    start(&root, &scratch.path.join("third.sh"));
    assert!(!root.join(RECORD).exists());
    let after = scratch.path.join("clear-third.sh");
    assert_eq!(clear(&root, &after), Value::Null);
    assert!(!after.exists(), "{}", read(&after));
}

/// A command that did not complete: what it wrote before it failed is given back, and the agent is told. A hook that is stopped
/// while the command runs leaves nothing to give back, and the agent is told as well.
#[test]
fn clear_tells_the_agent_of_a_node_install_that_had_not_completed() {
    for (label, install, why) in [
        (
            "fails",
            "echo 'export HALF=secret-value' >> \"$CLAUDE_ENV_FILE\"; exit 3",
            "終了コード 3",
        ),
        (
            "cut-off-hook",
            "echo 'export HALF=secret-value' >> \"$CLAUDE_ENV_FILE\"; kill -9 $PPID",
            "終了していない",
        ),
    ] {
        let scratch = Scratch::new(&format!("record-failed-{label}"));
        let root = clone_with(&scratch, install);
        let file = scratch.path.join("start.sh");
        if label == "fails" {
            start(&root, &file);
        } else {
            // The command kills the hook that runs it, as the host does at the timeout of a hook.
            let done = launch(&root, "session-start-remote", &file, CLOUD)
                .stdin(std::process::Stdio::null())
                .output()
                .expect("hook");
            assert!(!done.status.success(), "{label}: the hook was not stopped");
        }
        let after = scratch.path.join("clear.sh");
        let body = clear(&root, &after);
        let line = context(&body);
        assert!(
            line.contains("このセッションの開始の時点で [node] install は完了していなかった")
                && line.contains(why)
                && line.contains(&format!("手動で実行する: {install}")),
            "{label}: {line:?}"
        );
        assert_eq!(body["systemMessage"].as_str(), Some(line), "{label}");
        assert_eq!(
            read(&after),
            if label == "fails" {
                "export HALF=secret-value\n"
            } else {
                ""
            },
            "{label}"
        );
    }
}

/// With a command in the settings and no record of it (the hooks of the start could not run, or an older version ran them),
/// the agent is told. Failing example: with no command, nothing is said.
#[test]
fn clear_says_that_there_is_no_record_only_where_there_is_a_command() {
    for (label, install, said) in [("command", "true", true), ("none", "", false)] {
        let scratch = Scratch::new(&format!("record-none-{label}"));
        let root = clone_with(&scratch, install);
        let body = clear(&root, &scratch.path.join("clear.sh"));
        assert_eq!(context(&body).contains("記録が無い"), said, "{label}: {body}");
        assert_eq!(body == Value::Null, !said, "{label}: {body}");
    }
}

/// The path `session-start-tools` takes in a new container keeps the record too, and only the lines of the command: not what is
/// already in the file of the hook.
#[test]
fn clear_gives_back_what_session_start_tools_ran_for_a_new_container() {
    let scratch = Scratch::new("record-tools");
    let root = clone_with(&scratch, "echo 'export FROM_TOOLS=1' >> \"$CLAUDE_ENV_FILE\"");
    let file = scratch.path.join("tools.sh");
    fs::write(&file, "export OTHER_LINE=1\n").unwrap();
    write(&scratch.path, "missed-session-start-remote", "");
    let missed = scratch.path.join("missed-").display().to_string();
    let env = [("CLAUDE_CODE_REMOTE", "true"), ("AGENTS_HARNESS_MISSED", &missed)];
    hook(&root, "session-start-tools", "startup", &file, &env);
    assert_eq!(read(&file), "export OTHER_LINE=1\nexport FROM_TOOLS=1\n");
    let after = scratch.path.join("clear.sh");
    assert_eq!(clear(&root, &after), Value::Null);
    assert_eq!(read(&after), "export FROM_TOOLS=1\n");
}

/// The record is a copy of an environment file: it is not in the working tree, only its owner can read it, and the file the
/// command wrote to does not stay.
#[test]
fn the_record_is_private_and_outside_the_working_tree() {
    let scratch = Scratch::new("record-private");
    let root = clone_with(&scratch, "echo 'export TOKEN=secret-value' >> \"$CLAUDE_ENV_FILE\"");
    start(&root, &scratch.path.join("start.sh"));
    let mode = fs::metadata(root.join(RECORD)).expect("record").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(!root.join(".git/agents-harness-node-install.env").exists());
}

/// A record that cannot be given back is said, and the other sentences of the hook are still there.
#[test]
fn clear_says_that_the_environment_was_not_given_back_and_keeps_its_other_sentences() {
    let scratch = Scratch::new("record-not-restored");
    let root = clone_with(&scratch, "cat token >> \"$CLAUDE_ENV_FILE\"");
    write(&root, "token", "export TOKEN=secret-value\n");
    fs::create_dir_all(root.join("tmp")).unwrap();
    start(&root, &scratch.path.join("start.sh"));
    // A directory cannot be appended to.
    let after = scratch.path.join("clear-dir");
    fs::create_dir_all(&after).unwrap();
    let body = clear(&root, &after);
    let line = context(&body);
    assert!(line.contains("戻せない") && line.contains("tmp/claude-"), "{line:?}");
    assert!(!line.contains("secret-value"), "{line:?}");
    assert!(!line.contains("完了していなかった"), "{line:?}");

    // A command that had also not completed: both are said.
    configure(&root, "cat token >> \"$CLAUDE_ENV_FILE\"; exit 3");
    start(&root, &scratch.path.join("failed.sh"));
    let body = clear(&root, &after);
    let line = context(&body);
    assert!(
        line.contains("戻せない") && line.contains("完了していなかった"),
        "{line:?}"
    );
    assert!(!line.contains("secret-value"), "{line:?}");
}

/// A file that a hook the host cut off left behind is removed by the next start, also by one whose settings have no command.
#[test]
fn a_start_removes_the_file_that_a_cut_off_run_left() {
    for (label, install) in [("command", "true"), ("none", "")] {
        let scratch = Scratch::new(&format!("record-leftover-{label}"));
        let root = clone_with(&scratch, install);
        let left = root.join(".git/agents-harness-node-install.env");
        fs::write(&left, "export TOKEN=secret-value\n").unwrap();
        start(&root, &scratch.path.join("start.sh"));
        assert!(!left.exists(), "{label}");
    }
}
