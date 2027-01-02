//! What `[node] install` prepared for the agent's shell at the start of a cloud session, kept so that the conversation after
//! `/clear` gets it too (→ docs/decisions/hooks.md#クラウドの-clear-の後はセッションの開始で-node-install-が書いた環境を戻す).
//!
//! The host gives the conversation after `/clear` a new, empty environment file, and no hook installs then. So a run of the
//! command keeps what it wrote to `CLAUDE_ENV_FILE` (`Capture`), and `session-start` appends it to the file of the new
//! conversation (`replay`), with the line that says the command had not completed when it had not.
//!
//! The command is given a file of its own as `CLAUDE_ENV_FILE`, so that what is kept is what this run wrote: not the lines
//! of an earlier run that the file of the hook still holds on `resume`, nor those of the phase that `session-start-tools`
//! runs. It is appended to the file of the hook when the command ends, whatever its code was.
//!
//! The record is a copy of an environment file and may hold secrets: it is in the git directory of the worktree, readable
//! by its owner only, and its content is never printed.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::message::io::store::write_private;
use crate::msg;
use crate::process::git::git_path;

/// The record, in the git directory.
const RECORD: &str = "agents-harness-node-install.json";
/// The file the command writes to in place of the environment file of the hook, in the git directory.
const WRITTEN: &str = "agents-harness-node-install.env";
/// The variable of the host that names the file whose lines every Bash command of the conversation runs first.
const ENV_FILE: &str = "CLAUDE_ENV_FILE";

/// A file of this worktree that is not in the working tree. None outside a repository.
fn in_git_dir(root: &Path, name: &str) -> Option<PathBuf> {
    git_path(root, &["--git-dir"]).map(|dir| dir.join(name))
}

/// The environment file the host gave this hook.
fn env_file() -> Option<OsString> {
    std::env::var_os(ENV_FILE).filter(|path| !path.is_empty())
}

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new().append(true).create(true).open(path)?;
    file.write_all(text.as_bytes())?;
    // The next line that is written to this file starts on a line of its own.
    if !text.ends_with('\n') {
        file.write_all(b"\n")?;
    }
    Ok(())
}

/// Removes the record, so that `/clear` does not give back what an earlier start prepared, and the file that a hook the host
/// cut off left behind.
pub fn forget(root: &Path) {
    for name in [RECORD, WRITTEN] {
        if let Some(path) = in_git_dir(root, name) {
            let _ = fs::remove_file(path);
        }
    }
}

/// `why` is the reason the command did not complete, and none when it did. A record that cannot be written is left out:
/// `/clear` then says that there is none.
fn keep(record: &Path, install: &str, why: Option<&str>, env: &str) {
    let text = json!({"command": install, "why": why, "env": env}).to_string();
    let _ = write_private(record, text.as_bytes());
}

/// One run of the command.
pub struct Capture {
    record: Option<PathBuf>,
    /// (The file the command writes to, the file of the hook). None when the host gave no file or no file of its own can be
    /// made: the command then writes where it did before.
    files: Option<(PathBuf, PathBuf)>,
}

impl Capture {
    /// Replaces the record of an earlier start with one that says the command has not ended (a hook the host cuts off
    /// leaves that one), and makes the file of the command.
    pub fn begin(root: &Path, install: &str) -> Capture {
        forget(root);
        let record = in_git_dir(root, RECORD);
        if let Some(record) = &record {
            let why = msg!("install_record.not_ended", "終了していない");
            keep(record, install, Some(&why), "");
        }
        let files = env_file()
            .zip(in_git_dir(root, WRITTEN))
            .filter(|(_, written)| write_private(written, b"").is_ok())
            .map(|(hook, written)| (written, PathBuf::from(hook)));
        Capture { record, files }
    }

    /// Gives `command` the file of its own.
    pub fn give(&self, command: &mut Command) {
        if let Some((written, _)) = &self.files {
            command.env(ENV_FILE, written);
        }
    }

    /// Appends what the command wrote to the file of the hook, and keeps it with the outcome.
    pub fn end(self, install: &str, why: Option<&str>) {
        let mut env = String::new();
        if let Some((written, hook)) = &self.files {
            env = String::from_utf8_lossy(&fs::read(written).unwrap_or_default()).into_owned();
            let _ = fs::remove_file(written);
            if !env.is_empty()
                && let Err(err) = append(hook, &env)
            {
                eprintln!(
                    "{}",
                    msg!(
                        "install_record.not_appended",
                        "[node] install が書いた環境をフックの環境ファイルに追記できない: {err}",
                        err = err
                    )
                );
            }
        }
        if let Some(record) = &self.record {
            keep(record, install, why, &env);
        }
    }
}

/// Appends what the start kept to the environment file of the conversation after `/clear`. Returns the lines for the agent
/// and the person, and nothing when the command had completed and its environment is back, or when there is none.
pub fn replay(root: &Path) -> String {
    let record = in_git_dir(root, RECORD)
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let Some(record) = record else {
        let install = super::session_start_remote::install_command(root);
        if install.is_empty() {
            return String::new();
        }
        return msg!(
            "install_record.none",
            "このセッションの開始で [node] install を実行した記録が無い。実行していなければ、手動で実行する: {install}",
            install = install
        );
    };
    let text = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or_default();
    let (install, env, why) = (text("command"), text("env"), text("why"));
    let mut lines = Vec::new();
    if !env.is_empty() {
        let restored = match env_file() {
            Some(path) => append(Path::new(&path), env).map_err(|err| err.to_string()),
            None => Err(msg!("install_record.no_env_file", "CLAUDE_ENV_FILE が設定されていない")),
        };
        if let Err(err) = restored {
            // A run by hand cannot put lines into the shell of the agent, so the command is named only to show what it set.
            lines.push(msg!(
                "install_record.not_restored",
                "[node] install がセッションの開始で書いた環境を、この会話のシェルに戻せない（{err}）。必要な PATH と変数は各コマンドで設定する。開始時のコマンド: {install}",
                err = err,
                install = install
            ));
        }
    }
    if !why.is_empty() {
        lines.push(msg!(
            "install_record.not_completed",
            "このセッションの開始の時点で [node] install は完了していなかった（{why}）。その後に実行していなければ、手動で実行する: {install}",
            why = why,
            install = install
        ));
    }
    lines.join("\n")
}
