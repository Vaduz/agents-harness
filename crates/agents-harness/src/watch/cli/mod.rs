//! The assembly of `watch`: the arguments, the screen loop, and the subcommand entry points. This layer calls both `core` and `io`.

pub mod args;
pub mod auto_restart;
pub mod auto_update;
pub mod disk_alert;
pub mod dispatch;
pub mod event_recorder;
pub mod github_news;
pub mod machine;
pub mod organizer;
pub mod quota;
pub mod quota_session;
pub mod readers;
pub mod run;
pub mod schedule_delivery;
pub mod screen;
pub mod session_actions;
pub mod sessions;
pub mod settings_notice;
pub mod task_alerts;
pub mod tree;
