//! Decision table for `watch` and `sessions`. Failing and passing examples are kept in
//! pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The central claim is that `watch --once` and `sessions` **cause nothing outside the process**: they do not start git, claude, codex, curl, ssh-add, or
//! mise, and they write no file. The one tool they may start is `tmux list-panes -a` (the sessions reader observes which pane a session is in), so a call of
//! any other shape fails the table. Each of those names is replaced on PATH by a script that records its call and fails, and the clone and HOME are compared before
//! and after.
//!
//! The pairs are in the files under tests/watch/: `watch` holds the table of `harness watch` alone, `sessions` the one of `harness sessions` alone, `watch_sessions` the scenes that check both together (the help of both, the nothing-outside check, the refusal of
//! unreadable arguments, the session without a conversation record), and `support` the tools more than one of them uses. Cargo builds the test executable `watch` from this file alone, so the files below are modules of it, not executables of their own.

mod common;

// The files are under tests/watch/ (a `mod` in this file would look for them in tests/).
#[path = "watch"]
mod cases {
    mod sessions;
    mod support;
    mod watch;
    mod watch_sessions;
}
