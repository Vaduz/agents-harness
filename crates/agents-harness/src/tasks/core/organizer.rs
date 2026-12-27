//! What the tasks name when they tell the Organizer: the `to` of an entry in the outbox. Which session is the Organizer's is decided by `message::core::organizer::choose`, for the tasks and for `--to organizer` alike
//! (→ docs/decisions/tasks.md#report-の宛先と-watch-の知らせの宛先はorganizer-の-clone-の中のセッションで決める).

/// The `to` that a report typed in Codex's sandbox leaves in the outbox: the Organizer of the repository the delivering session works in. Only the delivery of the outbox knows it; `harness message send` does not
/// take it, so `--to organizer` keeps its meaning.
pub const OUTBOX_TO: &str = "tasks:organizer";
