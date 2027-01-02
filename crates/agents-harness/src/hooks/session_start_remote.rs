//! Brings the cloud (Claude Code on the web) container to a state where the checks pass (SessionStart).
//!
//! A SessionStart hook (matcher: startup|resume). In a new container it may end before mise is there; `session-start-tools`
//! then runs the command (`install_within`, which both use). A bare clone has no dependencies installed, so without installing
//! anything the toolchain cannot be resolved and the first command fails. Locally everything is already in place, so it
//! runs only when `CLAUDE_CODE_REMOTE=true`.
//!
//! What to install is not hard-coded. The command written in `[node] install` of `.config/agent-harness.toml` is run
//! with bash as it is (nothing happens when it is empty). If node is disabled by the language guard, it exits without
//! even looking at that. The installer's output goes to stderr (stdout is read into the model's context, so it is not put
//! there). When the command does not complete, one line says so and names the command to run by hand: it goes to the model
//! (`additionalContext`) and to the person (`systemMessage`), and the hook exits 0. The agent of a cloud session has no other
//! way to learn of it: stderr does not reach the model (→
//! docs/decisions/hooks.md#クラウドのセッションの開始で準備できなかった分はエージェントにも伝える).
//!
//! What the command writes to `CLAUDE_ENV_FILE` and whether it completed are kept, because the conversation after `/clear`
//! starts with an empty file and this hook does not run then (→ `crates/agents-harness/src/hooks/install_record.rs`).
//!
//! This hook is included by default in SessionStart of `.claude/settings.json`. Locally it exits immediately at the
//! first check, so it does no harm. It used to be left for "the user to add by hand", but when the wiring is in the
//! harness-owned `.claude/settings.json`, it has to be added again at every update, and in practice it was dropped
//! every time in derived repositories
//! (→ src/agents_harness/docs/layout.md#一部のキーをマージするファイル).

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::install_record::{self, Capture};
use super::util;
use crate::config::{self, value::Value};
use crate::pin::mise::in_cloud_session;
use crate::process::Failure;
use crate::process::timed::run_prepared_group;
use crate::{languages, msg};

/// The seconds under which `install_within` does not start the command.
const LEAST_SECONDS: u64 = 10;

/// The `[node] install` command of this clone. Empty when there is none or node is disabled.
pub(super) fn install_command(root: &Path) -> String {
    match languages::node::enabled("node", root) {
        Ok((true, _)) => languages::node::settings("node")
            .ok()
            .and_then(|values| config::typed::get(&values, "INSTALL").cloned())
            .filter(Value::truthy)
            .map_or(String::new(), |value| value.python_str()),
        _ => String::new(),
    }
}

/// The command written in the settings as it is (a value the user wrote in their own settings; it is eval'd under
/// set -euo pipefail).
fn shell(root: &Path, install: &str) -> Command {
    let mut command = Command::new("/bin/bash");
    command
        .args(["-c", "set -euo pipefail; eval \"$1\"", "session-start-remote", install])
        .current_dir(root);
    command
}

pub fn main() -> i32 {
    if !in_cloud_session() {
        return 0;
    }
    let root = config::repo_root::root();
    if install_command(root).is_empty() {
        eprintln!(
            "{}",
            msg!(
                "session_start_remote.nothing",
                "[node] install が空（か node が無効）なので、クラウドのセッションの準備はしない"
            )
        );
    }
    // Under the timeout of the wiring, which discards the output of a hook it cuts off; what the bootstrap spent counts too.
    let line = install_within(root, super::session_start_tools::hook_budget());
    if line.is_empty() {
        return 0;
    }
    util::finish(util::emit("SessionStart", &line, &line, ""))
}

/// Runs the `[node] install` command within `seconds`, for this hook and for `session-start-tools`, which does it for a
/// `session-start-remote` that could not start in a new container. Returns the line that says it did not complete (with
/// the command to run by hand), and nothing when it did or there is none.
pub fn install_within(root: &Path, seconds: u64) -> String {
    let install = install_command(root);
    if install.is_empty() {
        install_record::forget(root);
        return String::new();
    }
    // What the command writes to the environment file is kept for the conversation after `/clear`.
    let capture = Capture::begin(root, &install);
    let why = if seconds < LEAST_SECONDS {
        Some(msg!(
            "session_start_remote.no_time",
            "時間が残っていないので実行していない"
        ))
    } else {
        eprintln!(
            "{}",
            msg!(
                "session_start_remote.install",
                "クラウドのセッション準備: {install}",
                install = install
            )
        );
        let mut command = shell(root, &install);
        command.stdin(Stdio::null());
        capture.give(&mut command);
        match run_prepared_group(&mut command, Duration::from_secs(seconds)) {
            Err(Failure::Timeout) => Some(msg!(
                "session_start_remote.cut_off",
                "{seconds} 秒で終わらず打ち切った",
                seconds = seconds
            )),
            Err(Failure::Spawn(err)) => Some(msg!(
                "session_start_remote.no_bash",
                "bash を起動できない: {err}",
                err = err
            )),
            Ok(raw) => {
                eprint!(
                    "{}{}",
                    String::from_utf8_lossy(&raw.stdout),
                    String::from_utf8_lossy(&raw.stderr)
                );
                match raw.code {
                    Some(0) => None,
                    code => Some(msg!(
                        "session_start_remote.failed",
                        "終了コード {code} で終わった",
                        code = code.map_or("signal".to_string(), |code| code.to_string())
                    )),
                }
            }
        }
    };
    capture.end(&install, why.as_deref());
    let Some(why) = why else {
        return String::new();
    };
    msg!(
        "session_start_remote.by_hand",
        "[node] install を終えていない（{why}）。手動で実行する: {install}。GitHub から取得するツールをインストールできないときは {ref:src/agents_harness/docs/configuration.md#github-と-node-の節}",
        why = why,
        install = install
    )
}
