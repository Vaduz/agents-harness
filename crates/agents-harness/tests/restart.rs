//! Decision table for harness restart
//! (→ docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す).
//! Holds failing and passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The pairs for the individual functions (flags, launch line, argument list passed to tmux, arguments, role, record,
//! decision) are held by the crate's unit tests. This file checks the following.
//!
//! - Refusal conditions. Every launch passes `--check` and points TMUX at a nonexistent path (this test can run from
//!   inside a session, where a real claude is an ancestor. Even if a condition is misjudged, that pane is not
//!   restarted).
//! - Actual behavior. In a temporary directory, start a throwaway tmux server (a separate socket via `-S`) and launch
//!   mocks (/bin/sh scripts) named `claude` and `codex` in panes. The user's tmux server and other panes are not
//!   touched. The server's default shell is /bin/sh, the head of PATH is the mock directory, and HOME is the temporary
//!   directory (a shell that reads the user's rc could launch the real claude or codex). The mocks launch
//!   restart and the SessionStart hook as children. On a machine without tmux, it reports that the table was not run
//!   and passes.
//! - Cleanup when the decision table ends midway
//!   (→ docs/decisions/devtools.md#判定表が起動した外部のプロセスは見張りの-sh-が片付ける). A watchdog sh launched per server stops the server and what is
//!   left in its panes, stops the processes that have the directory in argv, and removes the directory: on drop, and also
//!   when the table ends without going through drop (kill, abort).
//!
//! The pairs are in the files under tests/restart/: `restart` holds the table of `harness restart`, `tmp_clean` the one of `harness tmp-clean` (the one command that clears the working directories of a Worker whose task is over), and
//! `support` the tools both use (the mocks, the throwaway server, the clones). Cargo builds the test executable `restart` from this file alone, so the files below are modules of it, not executables of their own.

mod common;

// The files are under tests/restart/ (a `mod` in this file would look for them in tests/).
#[path = "restart"]
mod cases {
    mod restart;
    mod support;
    mod tmp_clean;
    mod unanswered;
}
