//! Brings the cloud (Claude Code on the web) container to a state where the checks pass (SessionStart).
//!
//! A SessionStart hook (matcher: startup|resume). A bare clone has no dependencies installed, so without installing
//! anything the toolchain cannot be resolved and the first command fails. Locally everything is already in place, so it
//! runs only when `CLAUDE_CODE_REMOTE=true`.
//!
//! What to install is not hard-coded. The command written in `[node] install` of `.config/agent-harness.toml` is run
//! with bash as it is (nothing happens when it is empty). If node is disabled by the language guard, it exits without
//! even looking at that. All output goes to stderr (stdout enters the model's context, so the installer's output is
//! not put there).
//!
//! This hook is included by default in SessionStart of `.claude/settings.json`. Locally it exits immediately at the
//! first check, so it does no harm. It used to be left for "the user to add by hand", but when the wiring is in the
//! harness-owned `.claude/settings.json`, it has to be added again at every update, and in practice it was dropped
//! every time in derived repositories
//! (→ src/agents_harness/docs/layout.md#ハーネスの持ち物と派生リポジトリの持ち物).

use std::env;
use std::os::fd::AsFd;
use std::process::{Command, Stdio};

use crate::config::{self, value::Value};
use crate::{languages, msg};

/// Whether the value of the environment variable CLAUDE_CODE_REMOTE marks a cloud session (Claude Code on the web).
/// `install` uses it too (→ docs/decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない).
pub fn is_cloud_session(value: Option<&str>) -> bool {
    value == Some("true")
}

pub fn main() -> i32 {
    if !is_cloud_session(env::var("CLAUDE_CODE_REMOTE").ok().as_deref()) {
        return 0;
    }
    let root = config::repo_root::root();
    let install = match languages::node::enabled("node", root) {
        Ok((true, _)) => languages::node::settings("node")
            .ok()
            .and_then(|values| config::typed::get(&values, "INSTALL").cloned())
            .filter(Value::truthy)
            .map_or(String::new(), |value| value.python_str()),
        _ => String::new(),
    };
    if install.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "session_start_remote.nothing",
                "[node] install が空（か node が無効）なので、クラウドのセッションの準備はしない"
            )
        );
        return 0;
    }
    eprintln!(
        "{}",
        msg!(
            "session_start_remote.install",
            "クラウドのセッション準備: {install}",
            install = install
        )
    );
    // Run the command written in the settings as it is (a value the user wrote in their own settings; it is eval'd
    // under set -euo pipefail).
    let stdout = match std::io::stderr().as_fd().try_clone_to_owned() {
        Ok(fd) => Stdio::from(fd),
        Err(_) => Stdio::null(),
    };
    let status = Command::new("/bin/bash")
        .args(["-c", "set -euo pipefail; eval \"$1\"", "session-start-remote", &install])
        .current_dir(root)
        .stdout(stdout)
        .status();
    match status {
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            eprintln!(
                "{}",
                msg!("session_start_remote.no_bash", "bash を起動できない: {err}", err = err)
            );
            1
        }
    }
}
