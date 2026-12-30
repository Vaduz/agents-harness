//! Launching one stage: the process, the environment passed to it, and the elapsed time and output put in its result.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Instant;

use super::progress::Progress;
use super::row::{Row, notice_lines, round3};
use super::steps::Step;
use super::{excerpt, kept};
use crate::config;

/// The environment passed to a stage (whether to drop `GIT_*` is decided by where the stage comes from; →
/// docs/decisions/checks.md#派生の-steps-には-git-が-hook-に渡した環境をそのまま渡す).
fn step_env(step: &Step) -> Vec<(String, String)> {
    filter_env(std::env::vars(), step)
}

/// `vars` without the variables of git, unless the stage is given them.
pub(super) fn filter_env(vars: impl Iterator<Item = (String, String)>, step: &Step) -> Vec<(String, String)> {
    vars.filter(|(key, _)| step.git_env || !crate::process::git::is_git_variable(key))
        .collect()
}

/// The output put in the result of a stage: all of it, or for a long one the start and the end of each stream. A failed
/// stage keeps the whole in a file first; when that cannot be written, and in CI (the file would be discarded with the
/// runner), all of it is shown.
fn shown(root: &Path, step: &Step, code: i32, out: &[u8], err: &[u8]) -> String {
    let (out_text, err_text) = (String::from_utf8_lossy(out), String::from_utf8_lossy(err));
    if !excerpt::is_long(&out_text, &err_text) || crate::ci::in_environment().is_some() {
        return excerpt::whole(&out_text, &err_text);
    }
    if code == 0 {
        return excerpt::excerpt(&out_text, &err_text, None);
    }
    let head = format!("{} (exit {code})", step.cmd);
    match kept::keep(root, &step.lane, &step.id, &head, out, err) {
        Some(path) => excerpt::excerpt(&out_text, &err_text, Some(&path.to_string_lossy())),
        None => excerpt::whole(&out_text, &err_text),
    }
}

/// Launches one stage (with the shell. Standard input is closed (→
/// docs/decisions/checks.md#工程と判定表は標準入力を閉じて起動する). Output is read as UTF-8, and unreadable bytes are
/// replaced (→ docs/decisions/checks.md#検査の出力とファイル名は-utf-8-で読み読めないバイトは-ufffd-に置き換える)).
pub(super) fn run_step(root: &Path, step: &Step, progress: &Progress) -> Row {
    progress.started(&step.lane, &step.id);
    let started = Instant::now();
    let spawned = Command::new("/bin/sh")
        .args(["-c", &step.cmd])
        .current_dir(root)
        .env_clear()
        .envs(step_env(step))
        // The output of a step is shown under this run's, which has said already that the settings cannot be read.
        .envs(config::notice::child_env())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let (code, out, err) = match spawned {
        Err(err) => (127, err.to_string().into_bytes(), Vec::new()),
        Ok(mut child) => {
            let mut stdout = child.stdout.take().expect("stdout");
            let mut stderr = child.stderr.take().expect("stderr");
            let reader = thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = stderr.read_to_end(&mut bytes);
                bytes
            });
            let mut out = Vec::new();
            let _ = stdout.read_to_end(&mut out);
            let err = reader.join().unwrap_or_default();
            let status = child.wait();
            let code = status.ok().and_then(|status| {
                use std::os::unix::process::ExitStatusExt;
                status.code().or_else(|| status.signal().map(|signal| -signal))
            });
            (code.unwrap_or(127), out, err)
        }
    };
    let wall = round3(started.elapsed().as_secs_f64());
    // Read before the output is cut, so that no notice line is left out.
    let notices = notice_lines(&String::from_utf8_lossy(&out), &String::from_utf8_lossy(&err));
    let row = Row::ran(step, code, wall, shown(root, step, code, &out, &err)).with_notices(notices);
    progress.finished(&row);
    row
}
