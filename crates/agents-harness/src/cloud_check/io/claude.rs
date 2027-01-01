//! `claude` toward a cloud session: whether this machine can use one, and the start of one.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::cloud_check::core::lines::{plain, start_args};
use crate::msg;
use crate::pin::exe::which;
use crate::process::Failure;
use crate::process::pty::run_on_terminal;
use crate::process::timed::run_prepared;
use crate::process::timed::run_with_env;

/// The time the sending of a message to a session may take.
const SEND_LIMIT: Duration = Duration::from_secs(60);
/// The time the start of a session may take.
const START_LIMIT: Duration = Duration::from_secs(180);
/// The most lines of what `claude` printed that a refusal repeats.
const KEPT_LINES: usize = 20;

/// The `claude` on PATH when it is signed in to claude.ai, which a cloud session needs.
pub fn logged_in(root: &Path) -> Result<PathBuf, String> {
    let missing = || msg!("cloud_check.no_claude", "claude が PATH に無い");
    let claude = which("claude").ok_or_else(missing)?;
    let logged_in = run_with_env(&claude, &["auth", "status"], root, 30, &[])
        .ok()
        .and_then(|done| serde_json::from_str::<serde_json::Value>(&done.stdout).ok())
        .is_some_and(|status| {
            status.get("loggedIn") == Some(&serde_json::Value::Bool(true))
                && status.get("authMethod").and_then(serde_json::Value::as_str) == Some("claude.ai")
        });
    if logged_in {
        Ok(claude)
    } else {
        Err(msg!(
            "cloud_check.no_login",
            "claude.ai にログインしていない（claude auth status）"
        ))
    }
}

/// What a start of a session printed, without control sequences, and whether `claude` ended with exit code 0.
pub struct Started {
    pub ok: bool,
    pub output: String,
}

/// The last lines of `output` that are not blank, indented.
pub fn quoted(output: &str) -> String {
    let lines: Vec<&str> = output.lines().filter(|line| !line.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(KEPT_LINES)..]
        .iter()
        .map(|line| format!("  {}", line.trim_end()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Starts one cloud session from the checkout `root`, whose first message is `text`. `claude --cloud` needs a terminal, so it gets a pseudo terminal. It is started once and never again.
///
/// # Errors
/// `claude` cannot be started or did not end in time, with what it printed.
pub fn start(claude: &Path, root: &Path, text: &str, name: &str) -> Result<Started, String> {
    let mut command = Command::new(claude);
    command
        .args(start_args(text, name))
        .current_dir(root)
        .env_remove("CLAUDECODE");
    match run_on_terminal(command, START_LIMIT) {
        Ok(done) => Ok(Started {
            ok: done.code == Some(0),
            output: plain(&done.output),
        }),
        Err((Failure::Spawn(err), _)) => Err(msg!(
            "cloud_check.claude_spawn",
            "claude を起動できない: {err}",
            err = err
        )),
        Err((Failure::Timeout, output)) => Err(msg!(
            "cloud_check.claude_timeout",
            "claude --cloud が {seconds} 秒で終わらないので止めた。セッションが作られている場合は、人がブラウザ（claude.ai/code）で削除する。claude の出力:\n{output}",
            seconds = START_LIMIT.as_secs(),
            output = quoted(&plain(&output))
        )),
    }
}

/// Why a message did not reach a session: `claude` said so, or it is not known whether it did.
pub enum Undelivered {
    Refused(String),
    Unknown(String),
}

/// Sends `text` to the cloud session `session` (`claude -p … --cloud <id>`), which queues it and gives no answer of the session.
///
/// # Errors
/// `claude` answered that it did not deliver it, cannot be started, or did not end in time.
pub fn send(claude: &Path, root: &Path, session: &str, text: &str) -> Result<(), Undelivered> {
    let mut command = Command::new(claude);
    command
        .args(["-p", text, "--cloud", session, "--output-format", "json"])
        .current_dir(root)
        .env_remove("CLAUDECODE")
        .stdin(Stdio::null());
    let done = match run_prepared(&mut command, SEND_LIMIT) {
        Ok(done) => done,
        Err(Failure::Spawn(err)) => {
            return Err(Undelivered::Refused(msg!(
                "cloud_check.claude_spawn",
                "claude を起動できない: {err}",
                err = err
            )));
        }
        Err(Failure::Timeout) => {
            return Err(Undelivered::Unknown(msg!(
                "cloud_check.send_timeout",
                "claude -p が {seconds} 秒で終わらないので止めた。メッセージが届いたかは分からない",
                seconds = SEND_LIMIT.as_secs()
            )));
        }
    };
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    let delivered = serde_json::from_slice::<serde_json::Value>(&done.stdout)
        .ok()
        .is_some_and(|answer| answer.get("ok") == Some(&serde_json::Value::Bool(true)));
    if done.code == Some(0) && delivered {
        Ok(())
    } else {
        Err(Undelivered::Refused(msg!(
            "cloud_check.send_failed",
            "claude がセッションに送れなかった（終了コード {code}）。claude の出力:\n{output}",
            code = done.code.map_or_else(|| "-".to_string(), |code| code.to_string()),
            output = quoted(&plain(&output))
        )))
    }
}
