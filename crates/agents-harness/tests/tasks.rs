//! Decision table for `harness tasks` (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).
//! It holds failing and passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The real `claude` and `codex` are never started: the cases use the fake agents and the throwaway tmux server of the `harness message` table, with the Organizer's clone and Worker clones next to it (cloned from its remote, with no layout that names Workers). `HOME`,
//! `XDG_STATE_HOME` and `TMPDIR` are the case's own directories, so the user's `~/.local/state/agents-harness/tasks` is never touched. The machine's tmux is used, and a case says so and passes when it is absent.

mod agent_world;
mod common;
mod organizer_clone;

#[path = "tasks"]
mod cases {
    mod brief;
    mod cloud_check;
    mod cloud_fetch;
    mod cloud_worker;
    mod phase;
    mod pr_flow;
    mod round;
    mod sandbox;
    mod stage;
}
