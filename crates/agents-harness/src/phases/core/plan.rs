//! What a phase gives the commands it runs, and what the way a command ended means (→ docs/decisions/phases.md#コマンドに渡す変数と出力は決まった形にする).

use std::path::PathBuf;

use super::spec::Phase;
use crate::msg;

/// How many lines of the end of the output a failure shows.
pub const TAIL_LINES: usize = 20;

/// Where and for whom a phase runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub phase: Phase,
    /// The directory the commands run in: the root of the clone the phase is about.
    pub clone: PathBuf,
    /// The root of the Organizer's clone, whose settings HEAD holds (for `session_start`, the session's own clone).
    pub settings_root: PathBuf,
    /// The number of the Worker, when it is known.
    pub worker: Option<u32>,
    /// The Issue of the task, for `task_accept`.
    pub issue: Option<String>,
    /// The seconds all the commands together may take, when something waits for them (the start of a session). None: only each command's own limit applies.
    pub budget_seconds: Option<u64>,
}

/// The variables a command gets on top of the environment `mise env` resolves. Nothing that the settings do not hold (no message text, no token) is put in.
pub fn environment(context: &Context, label: &str) -> Vec<(String, String)> {
    let mut vars = vec![
        ("HARNESS_PHASE".to_string(), context.phase.name().to_string()),
        ("HARNESS_PHASE_LABEL".to_string(), label.to_string()),
        ("HARNESS_PHASE_CLONE".to_string(), context.clone.display().to_string()),
        (
            "HARNESS_PHASE_ORGANIZER_ROOT".to_string(),
            context.settings_root.display().to_string(),
        ),
    ];
    if let Some(worker) = context.worker {
        vars.push(("HARNESS_PHASE_WORKER".to_string(), worker.to_string()));
    }
    if let Some(issue) = &context.issue {
        vars.push(("HARNESS_PHASE_ISSUE".to_string(), issue.clone()));
    }
    vars
}

/// How a command ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    Exit(i32),
    /// Ended by a signal (its number).
    Signal(i32),
    /// Stopped after this many seconds, with its children.
    TimedOut(u64),
    /// Could not be started (the reason).
    NotStarted(String),
}

impl Ended {
    /// Whether it succeeded.
    pub fn ok(&self) -> bool {
        *self == Ended::Exit(0)
    }

    /// The way it ended, in a few words.
    pub fn text(&self) -> String {
        match self {
            Ended::Exit(code) => msg!("phases.ended_exit", "終了コード {code}", code = code),
            Ended::Signal(number) => msg!("phases.ended_signal", "signal {number} で終わった", number = number),
            Ended::TimedOut(seconds) => msg!(
                "phases.ended_timeout",
                "{seconds} 秒のタイムアウトを過ぎたので、子プロセスと一緒に停止した",
                seconds = seconds
            ),
            Ended::NotStarted(why) => msg!("phases.ended_not_started", "起動できなかった（{why}）", why = why),
        }
    }
}

/// The last `lines` lines of `text`, without the empty ones at the end.
pub fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.trim_end().lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Whether a command that ended like this stops the operation: only a failure of a row that says `required`.
pub fn stops(required: bool, ended: &Ended) -> bool {
    required && !ended.ok()
}

#[cfg(test)]
mod tests;
