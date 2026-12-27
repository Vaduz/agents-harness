//! The pure part of `harness message`: the forms (identifiers, the message, the log line), and the decisions (who a name points at, whether a body is accepted, whether a notice may be typed into a pane,
//! whether a command runs inside Codex's sandbox). Nothing here reads a file, a process or tmux, so the decision tables run without them.

pub mod body;
pub mod ids;
pub mod noninteractive;
pub mod notify;
pub mod organizer;
pub mod pick;
pub mod record;
pub mod retry;
pub mod sandbox;
pub mod schema;
pub mod target;
pub mod tune;
pub mod wait;
