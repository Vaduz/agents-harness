//! Reading the live Codex sessions. Pure: no filesystem, no processes.
//!
//! Codex appends to `~/.codex/sessions/<YYYY>/<MM>/<DD>/rollout-<time>-<id>.jsonl`, one file per thread. There is no small "current state" file like Claude's, so a row is built by reading
//! **only the head and the tail of that jsonl**.
//!
//! - The first line, `session_meta`: the thread id, the cwd, the CLI version that created it (not the one running now: the row takes that from the process), and where it came from. It is never rewritten.
//! - Near the head: the first user message (the name) and the first settings line (the model).
//! - The tail: the state (`task_started`, `task_complete`, `turn_aborted`), the model, and the context size.
//!
//! Only threads with a person at them belong in the list. `originator: 'codex_exec'` is a programmatic invocation, and `thread_source: 'subagent'` is a subagent the TUI starts inside itself
//! (written by the same process at the same time, so leaving it in would make one terminal look like two rows).
//!
//! The parts are one file each: `rollout` (the lines of a rollout and the `session_meta` on the first), `tip` (the facts near the head and the state at the tail), `row` (folding
//! into one row), `invocation` (what the command line and the config file say about how it was started), and `version` (the version in what `codex --version` prints).

/// Reads a rollout value as a string. Not the same as a general trim: it keeps the surrounding whitespace, because tidying a prompt into a name is `tidy_name`'s job.
fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

use serde_json::Value;

pub mod invocation;
pub mod rollout;
pub mod row;
pub mod tip;
pub mod version;

#[cfg(test)]
mod testing;
