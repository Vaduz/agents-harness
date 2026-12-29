//! Decision table for `harness message` (→ docs/decisions/message.md#claude-と-codex-のメッセージは-harness-が中継し通知の-1-行だけをペインへ打つ).
//! It holds failing and passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The real `claude` and `codex` are never started. Each case builds a throwaway tmux server (its own socket in a temporary directory, so no server of the user is reached and none is signalled) whose panes run
//! fake agents: scripts that take the shape of the real processes (the name, the session record or the rollout, the state), read the lines typed into their pane into a file, and run `harness` when
//! told to, as a child of themselves, as the real agents' Bash does. `HOME`, `XDG_STATE_HOME` and `TMPDIR` are the case's own directories, so nothing is written to the real
//! `~/.local/state/agents-harness/messages` or `/tmp/agents-harness-<uid>`. The machine's tmux is used, and a case says so and passes when it is absent.

mod agent_world;
mod common;

// The files are under tests/message/ (a `mod` in this file would look for them in tests/).
#[path = "message"]
mod cases {
    mod hooks;
    mod list;
    mod noninteractive;
    mod read;
    mod send;
    mod setup;
    mod stops;
    mod unanswered;
}
