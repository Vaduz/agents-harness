//! The launch of a host agent in a temporary repository: the settings it starts from, the variables it keeps, the wait, the result,
//! and the exceptions of the launch conditions of the H items.

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::Value;

use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::Exc;
use crate::i18n::Lang;
use crate::process::group::Grouped;
use crate::process::{self};
use crate::pyjson::value::Json as J;
use crate::tempdir::TempDir;
use crate::{msg, msg_in};

use super::with_ai::count_launch;

/// The longest wait (seconds) for one launch of a host agent.
const LAUNCH_TIMEOUT: u64 = 120;

/// The grace (seconds) between SIGTERM and SIGKILL when a launch is cut off.
const GRACE: u64 = 5;

fn no_scratch_reason(lang: Lang, err: &str) -> String {
    msg_in!(
        lang,
        "doctor.h.no_scratch",
        "一時リポジトリを作れない: {err}",
        err = err
    )
}

fn launch_stopped_reason(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.h.launch_stopped",
        "起動が終わらなかった（{why}）",
        why = why
    )
}

fn cascade_configured_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.h.cascade_configured",
        "「設定」が missing なので、起動していない（結果が決まっている起動に、AI の利用枠を使わない）"
    )
}

/// The exceptions that the launch conditions of the H items share. The launch is not made (a cascade from another cell, or the
/// temporary repository could not be made), or it did not end in time (the timeout is an exception of the declaration, not a
/// declaration of its own). The exception for a host that cannot be used is in `ready`.
pub const NO_SCRATCH: Exc = Exc {
    name: "no_scratch",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: no_scratch_reason,
};
pub const LAUNCH_STOPPED: Exc = Exc {
    name: "stopped",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: launch_stopped_reason,
};
pub const SETTING_MISSING: Exc = Exc {
    name: "setting_missing",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: cascade_configured_reason,
};

/// The `.claude/settings.json` of this clone, read as JSON.
pub fn clone_settings() -> Result<Value, String> {
    let path = crate::config::repo_root::root().join(crate::delivery::required::CLAUDE_SETTINGS);
    std::fs::read_to_string(&path)
        .map_err(|err| crate::reasons::os_error(&err, &path))
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|err| crate::reasons::json_error(&text, &err)))
}

/// The reason of the invocation cell in `notCheckedHere` (empty when there is none), for the unit tests of the items.
#[cfg(test)]
pub fn invocation_reason(evidence: &J) -> String {
    use crate::agents::doctor::row::NOT_CHECKED;
    evidence
        .get(NOT_CHECKED)
        .and_then(|reasons| reasons.get("invocation"))
        .and_then(J::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The result of one launch of a host agent. The standard output and the standard error output are one stream (the stream
/// is read line by line, and a line that is not JSON is skipped).
#[derive(Clone, Debug, Default)]
pub struct Run {
    pub output: String,
    pub code: Option<i32>,
    /// Why the launch did not finish by itself (could not start, or was cut off). `None` when it finished.
    pub stopped: Option<String>,
    /// The log the host wrote on the side (the file given with `--debug-file`), read by the caller after the launch. Empty when
    /// there is none.
    pub log: String,
}

/// The variables of the host that a launch keeps: where its settings and login live, and the login itself.
const KEPT: [&str; 4] = [
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CODEX_HOME",
    "CODEX_API_KEY",
];

/// Whether the launch of a host passes on the environment variable. It does not pass `GIT_*` (so that a temporary repository is
/// not mixed up with the repository of the caller), and it does not pass the variables of a host session (`CLAUDECODE`,
/// `CLAUDE_*`, `CODEX_*`) except `KEPT` and the switches of the provider (`CLAUDE_CODE_USE_*`). A session that runs doctor has
/// them: its session id, its messaging socket and token, and the settings' `env` applied to its process, such as
/// `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION`. Passed on, the child would join the parent's session, and a session that already
/// switched the suggestion off would give the child the answer H02 looks for, whatever the settings of the temporary
/// repository say.
fn inherits(name: &str) -> bool {
    if crate::process::git::is_git_variable(name) {
        return false;
    }
    if KEPT.contains(&name) || name.starts_with("CLAUDE_CODE_USE_") {
        return true;
    }
    !(name == "CLAUDECODE" || name.starts_with("CLAUDE_") || name.starts_with("CODEX_"))
}

/// Starts a host agent in `cwd` and waits up to `LAUNCH_TIMEOUT`. The variables `inherits` refuses are not passed. The launch is
/// counted.
pub fn launch(program: &str, args: &[String], cwd: &Path, env: &[(&str, &str)]) -> Run {
    count_launch();
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd);
    for (name, _) in std::env::vars_os() {
        if !inherits(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    for (name, value) in env {
        command.env(name, value);
    }
    match process::group::run_group(
        &mut command,
        Duration::from_secs(LAUNCH_TIMEOUT),
        Duration::from_secs(GRACE),
        &mut |_| {},
    ) {
        Grouped::Done { code, output } => Run {
            output,
            code,
            stopped: None,
            log: String::new(),
        },
        Grouped::Spawn(err) => Run {
            stopped: Some(err.to_string()),
            ..Run::default()
        },
        Grouped::TimedOut { output, .. } => Run {
            output,
            code: None,
            log: String::new(),
            stopped: Some(msg!(
                "doctor.h.timed_out",
                "{seconds} 秒で終わらないので、停止した",
                seconds = LAUNCH_TIMEOUT
            )),
        },
    }
}

/// A temporary directory for one launch, outside the clone (removed on drop). Its path is canonical, so the host and
/// doctor name it the same way.
pub fn scratch(label: &str) -> std::io::Result<TempDir> {
    let mut dir = TempDir::new(&format!("agents-harness-doctor-host-{label}-"))?;
    dir.resolve()?;
    Ok(dir)
}

/// A value for the temporary repository that cannot occur anywhere else: `<prefix>-` and 16 hexadecimal digits made from the
/// time, the process, and a counter. The text of a prompt never holds it, so finding it in the output of a host means the host
/// read the file that holds it.
pub fn token(prefix: &str) -> String {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seed = format!(
        "{prefix}:{nanos}:{}:{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    );
    format!("{prefix}-{}", &crate::sha256::hex(seed.as_bytes())[..16])
}

/// How the launch ended, for the evidence: `{"exit": <code or null>, "stopped": <reason or null>}`.
pub fn ending(run: &Run) -> J {
    let mut ended = J::obj();
    ended
        .set("exit", run.code.map(i64::from))
        .set("stopped", run.stopped.clone());
    ended
}

#[cfg(test)]
mod tests {
    use super::*;

    // The variables of a host session are not passed on (its id, its socket, the suggestion switch), while the login and the
    // places of the settings are; the provider switches and ordinary variables are too, and `GIT_*` is not.
    #[test]
    fn the_variables_of_a_host_session_are_not_passed_on() {
        for name in [
            "CLAUDECODE",
            "CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_CODE_MESSAGING_SOCKET",
            "CLAUDE_PROJECT_DIR",
            "CODEX_THREAD_ID",
            "GIT_DIR",
        ] {
            assert!(!inherits(name), "{name}");
        }
        for name in [
            "HOME",
            "PATH",
            "ANTHROPIC_API_KEY",
            "OPENAI_API_KEY",
            "CLAUDE_CONFIG_DIR",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CLAUDE_CODE_USE_BEDROCK",
            "CODEX_HOME",
        ] {
            assert!(inherits(name), "{name}");
        }
    }

    // Two tokens differ, and each starts with its prefix.
    #[test]
    fn tokens_differ_and_carry_their_prefix() {
        let (a, b) = (token("SECRET"), token("SECRET"));
        assert_ne!(a, b);
        assert!(a.starts_with("SECRET-") && a.len() == "SECRET-".len() + 16);
    }
}
