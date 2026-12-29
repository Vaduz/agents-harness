//! The pure layer of `watch`: nothing here reads a clock, a terminal, the disk, or the network; the caller passes in what it needs. A layer
//! that is pure can be held to a table of passing and failing examples (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).

pub mod access_log;
pub mod cleaned;
pub mod disk_alert;
pub mod git_output;
pub mod home;
pub mod interaction;
pub mod keys;
pub mod kill_set;
pub mod output_cap;
pub mod package_manager;
pub mod plan;
pub mod ps;
pub mod quota;
pub mod script_server;
pub mod section;
pub mod service_status;
pub mod sessions;
pub mod ssh_agent;
pub mod target_key;
pub mod targets;
pub mod term;
pub mod text_width;
pub mod tmux_panes;
pub mod tools;
pub mod tree_state;
pub mod trend;
pub mod types;
pub mod unix_sockets;
pub mod verbs;
pub mod view;
pub mod watch_events;
pub mod watch_log;
