//! The part of `harness message` that touches the machine: the store and the outbox on disk, the lock, the log, the sessions and the panes, and typing into a pane.
//!
//! The work is split by what changes together. `dirs` decides where things live and checks that the places are private, `lock` is the one lock, `store` holds the messages, `log` holds the log, `me` finds the sender, `notify` notifies a target of its oldest pending message, `outbox` holds what a
//! command inside Codex's sandbox leaves, `deliver` delivers it from outside the sandbox, `waiter` is what the Claude hook does while it waits, `peers` reads the live sessions (and names the clone a `worker:<number>` points at), `pane` asks tmux about a pane, `salt` is the random part of an id, `settings` reads the retention numbers of the settings, and `type_in` types the notice.

pub mod deliver;
pub mod dirs;
pub mod lock;
pub mod log;
pub mod me;
pub mod noninteractive;
pub mod notify;
pub mod outbox;
pub mod pane;
pub mod pane_hold;
pub mod peers;
pub mod relay;
pub mod retry;
pub mod salt;
pub mod settings;
pub mod store;
pub mod type_in;
pub mod waiter;
