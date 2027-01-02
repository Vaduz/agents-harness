//! Decision table for the hooks on the non-blocking side (post-format, session-stop, session-start,
//! session-start-tools, session-start-remote, instructions-loaded)
//! (→ docs/decisions/guard.md#guard-の正規表現の設定は-regex-crate-で読み読めない形は当たらない扱いにする). For session-stop, it has pairs for
//! the files to pass, staying silent, and reporting (including the 2 groups of linters decided by extension). For the
//! rest, representative pairs are written.
//!
//! No test-only workaround goes into the hook itself. In a temporary git clone, fake tools (formatter, checker, mise)
//! that write out the arguments they are given are placed, and the hook is launched with a payload on stdin. The user's
//! git settings are not read.
//!
//! The cases are in the files under tests/hook_advisory/, one file for each hook: `session_stop`, `post_format`,
//! `instructions_loaded`, `session_start`, `session_start_tools` and `session_start_remote`, and `install_record` for what
//! the two cloud hooks keep for `session-start` after `/clear`. The helpers that several files share, and
//! the cases that run two hooks in one scene, are in this file. Cargo builds the test executable `hook_advisory` from this
//! file alone, so the files below are modules of it, not executables of their own.

mod common;

use common::{Scratch, bare_path, git_tree, text};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

// The files are under tests/hook_advisory/ (a `mod` in this file would look for them in tests/).
#[path = "hook_advisory"]
mod cases {
    mod install_record;
    mod instructions_loaded;
    mod post_format;
    mod session_role;
    mod session_start;
    mod session_start_remote;
    mod session_start_tools;
    mod session_stop;
}

const SESSION: &str = "aaaaaaaa-1111";

fn run_hook(root: &Path, name: &str, payload: &Value, env: &[(&str, String)]) -> Output {
    use std::process::Command;
    // HOME, the PATH location, and the socket location of other sessions are outside the clone (so they are not counted
    // as dirt in the clone).
    let outside = root.parent().unwrap();
    let mut command = Command::new(common::bin());
    command
        .args(["hook", name])
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("HOME", outside)
        .env("PATH", bare_path(outside))
        .env("XDG_RUNTIME_DIR", outside.join("runtime"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    for (key, value) in env {
        command.env(key, value);
    }
    let done = common::output_with_input(&mut command, payload.to_string().as_bytes());
    assert_eq!(
        done.status.code(),
        Some(0),
        "hook {name} failed: {}",
        text(&done.stderr)
    );
    done
}

fn body(done: &Output) -> Value {
    let stdout = text(&done.stdout);
    if stdout.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&stdout).unwrap()
    }
}

fn context(done: &Output) -> String {
    body(done)["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

fn message(done: &Output) -> String {
    body(done)["systemMessage"].as_str().unwrap_or("").to_string()
}

fn calls(root: &Path) -> Vec<String> {
    fs::read_to_string(root.join(".tools/calls.log")).map_or_default(|text| text.lines().map(str::to_string).collect())
}

fn start(root: &Path, env: &[(&str, String)]) -> Output {
    run_hook(
        root,
        "session-start",
        &json!({"cwd": root.display().to_string(), "session_id": SESSION}),
        env,
    )
}

fn start_tools(root: &Path, env: &[(&str, String)]) -> Output {
    run_hook(
        root,
        "session-start-tools",
        &json!({"cwd": root.display().to_string()}),
        env,
    )
}

/// A clone that committed a tracked hook and has no core.hooksPath (the form of a new clone).
fn hooks_tree(scratch: &Scratch) -> PathBuf {
    let root = git_tree(
        scratch,
        &[
            (".agents/harness/githooks/pre-commit", "#!/bin/sh\n"),
            (".config/agent-harness.toml", ""),
        ],
    );
    common::git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    );
    root
}

/// The clone's core.hooksPath (empty if absent. `git config --get` ends with 1 when it is absent, so common's git is not
/// used).
fn hooks_path(root: &Path) -> String {
    let done = std::process::Command::new("git")
        .args(["config", "--get", "core.hooksPath"])
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git");
    text(&done.stdout).trim().to_string()
}

#[test]
fn start_tools_points_hooks_path_in_a_new_clone() {
    // Only session-start-tools points it, and session-start does not.
    let scratch = Scratch::new("start-hooks");
    let root = hooks_tree(&scratch);
    assert_eq!(text(&start(&root, &[]).stdout), "", "session-start printed something");
    assert_eq!(hooks_path(&root), "", "session-start pointed core.hooksPath");
    let done = start_tools(&root, &[]);
    assert_eq!(
        message(&done),
        "core.hooksPath を .agents/harness/githooks にした（この clone の commit 前のチェックは、そこのフックから実行される）"
    );
    assert_eq!(hooks_path(&root), ".agents/harness/githooks");
    // If it already points there, it stays silent (and there is no dirt).
    assert_eq!(text(&start_tools(&root, &[]).stdout), "");
}

#[test]
fn stdin_write_survives_a_child_that_exits_early() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let input = vec![b'x'; 1 << 20];
    let mut child = Command::new("/bin/sh")
        .args(["-c", "exit 0"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let written = child.stdin.take().unwrap().write_all(&input);
    let _ = child.wait();
    assert_eq!(
        written.map_err(|err| err.kind()),
        Err(std::io::ErrorKind::BrokenPipe),
        "a plain write to a child that exits without reading does not fail (the reproduction does not work)"
    );
    let done = common::output_with_input(Command::new("/bin/sh").args(["-c", "echo done; exit 3"]), &input);
    assert_eq!(done.status.code(), Some(3), "{}", text(&done.stderr));
    assert_eq!(text(&done.stdout), "done\n");
}
