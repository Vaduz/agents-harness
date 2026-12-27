//! An Organizer restarts the pane of a Worker in the same tmux session (`--pane <pane id>` or `--worker <number>`;
//! the user's decision, 2026-09-28; → docs/decisions/restart.md#停止した-worker-のペインは-organizer-が-restart-で再起動する). This is for when a Worker is stopped by the guard or by the auto-mode classifier and cannot run
//! restart itself, and it does not make the Worker's session add permissions or settings.
//!
//! - The target is a pane in the same tmux session as the side that ran the command. `--worker N` picks one pane of an agent whose cwd is under the same clone name as the launcher's placement
//!   (`<repository name>N`). If the target is one's own pane, it restarts itself as before.
//! - The other agent is searched for among the descendants of the pane's shell (the tmux server's environment is not read). The role and TMUX_PANE are taken from that
//!   process's `/proc/<pid>/environ`, the flags from cmdline, and the location from the git root of the cwd. The id of the claude conversation is taken from
//!   `sessionId` in `~/.claude/sessions/<pid>.json`, read by the reader of `harness sessions` (`watch::io::sessions`): the session must be alive by its three checks (the pid can be
//!   signalled, `procStart` is the /proc start time, the `ps` command is claude), and the file's `tmux` field (`<session name>:<window id>.<pane id>`) must match the pane
//!   (measured on Claude Code 2.1.283, 2026-09-28). The Worker's environment has no CLAUDE_CODE_SESSION_ID (a variable passed only to children). The conversation id of
//!   codex is the thread id in the first line of the rollout of the thread the terminal is talking to (with codex-cli 0.162.1 the rollout is held by the `codex app-server` daemon the terminal is connected to, found by the unix socket), read by the same reader, and exactly one thread whose `cwd` is the process's own, which no other terminal could be talking to, must be found.
//! - It stops when: the side that ran the command is not an Organizer; the target pane does not exist or is in a different tmux session; the agent cannot be narrowed to one;
//!   the target's role is not worker (including an Organizer's pane) or cannot be decided; TMUX_PANE differs from the target; the target's location is not a clone of the same
//!   repository (told apart by the first commit of git); there is no role prompt at the target's location; the conversation id cannot be taken with `--resume`;
//!   or, when building from `[launch]`, there are uncommitted changes in the config. All of these stop even with `--check`.
//! - The target's role is worker for `--worker N`, and for `--pane <id>` the value of `--role` or the target's `AGENT_ROLE`. Whether the side that ran the command is an
//!   Organizer is judged only by the running side's `AGENT_ROLE` (`--role` applies only to the role of the pane to restart). An Organizer launched by hand first restarts itself into the
//!   launcher's form with `--role organizer`, and then points at the Worker.
//! - For flags, `--resume` reuses the target's argv, and `--new` and `--closed` build from `[launch]` of the clone of the side that ran the command and
//!   discard the argv flags (`launch_flags::flags_for`). `--resume --from-config` builds from `[launch]` the same way and discards the argv flags too.
//! - The way of restarting hands the same sequence as for itself to tmux, aimed at the target pane. The side that ran the command does not end, so there is no delay (the seconds are 0).
//!   The `$(cat …)` of the role prompt is evaluated by the target pane's shell with the target's location as cwd.
//! - The record gets who ran the command added (`by_pane`, `by_role`, `by_session`) (for the form of the record, see `super::record`).
//!
//! `--closed` (the user's decision, 2026-10-04; → docs/decisions/restart.md#worker-のタスクが閉じたら既定でペインを再起動する) is run by an Organizer after closing an Issue, aimed at the pane of the Worker that was in charge. By the config's `[harness]`
//! `worker_on_close` it restarts the pane the same as `--new` when the session's CLI is behind the installed one and sends `/clear` when it is not (`auto`, the default), sends `/clear` to the Worker's idle session (`clear`), restarts the pane the same as `--new` (`restart`), or does nothing (`none`); the key before it, `restart_worker_on_close`, is read when that is not written
//! (→ docs/decisions/restart.md#担当が終わった-worker-のペインは-clear-で会話を替え建て直しは遅れたバージョンのときに限る). This is so that the conversation of the previous task is not carried into the next task;
//! a send-back is sent in the same conversation before closing.
//!
//! - It is this tool that reads the config and branches, and the Organizer runs the same command regardless of the config (because a misreading of a branch in the role prompt cannot be
//!   stopped by a check).
//! - What is read is the config of the clone of the side that ran the command, and only when that file is the same as HEAD (`config::committed::config_changed`). A value of the wrong type
//!   and an unreadable config are stopped rather than falling back to the default (`config::section::values_strict`). All of these stop even with `--check`.
//! - It stops when one's own pane is pointed at (`super::main`). A Codex pane is restarted the same as `--new`, also with `clear`.
//! - Even with `none`, it stops when the pointed pane does not exist (`target::resolve_target`). `--worker` has always stopped when the pane
//!   could not be found.
//!
//! The work is split by what changes together. `target` finds the pane to restart and checks it (the pane, the one agent in it, its role, `TMUX_PANE`, its location).
//! `conversation` takes the id of the conversation to continue. `plan` builds the flags, the launch line and the tmux sequence, and carries the restart out.
//! `closed` is `--closed`, which reads the config and decides what to do (`close_mode`: `auto`, `clear`, `restart` or `none`), `auto_choice` chooses for `auto` by the two versions, and `clear` and `clear_gate` send `/clear` (the one and the conditions of it).

mod auto_choice;
mod clear;
mod clear_gate;
pub mod close_mode;
pub(super) mod closed;
mod conversation;
pub(super) mod plan;
pub mod target;

/// Information about the side that ran the command (the Organizer).
pub(in crate::restart) struct Caller<'a> {
    pub pane: &'a str,
    pub pane_ref: &'a str,
    pub session: &'a str,
}
