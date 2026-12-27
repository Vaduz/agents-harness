//! What a session row has to say about itself beyond its columns. Pure.
//!
//! Two things: the session is not running inside a tmux pane (so it can be stopped but not restarted: there is no pane to type the resume line into), or its
//! CLI wrote no record for it (nothing to resume). The same condition the `restart` verb uses (`targets`) decides here, so that a row that quietly lacks a
//! verb is not read as a bug in the watcher, and the screen and the verbs cannot tell the reader different things.

use crate::msg;
use crate::watch::core::types::session::AgentSessionRow;

/// The note for a session outside tmux, short enough to hang under a row on an eighty-column terminal.
fn no_tmux_note() -> String {
    msg!("watch.note.no_tmux", "tmux の外 · (r)estart には tmux が要る")
}

/// The note for a session whose pane is known and cannot be used for a restart: stopping the session would close it, or its return could not be told.
fn pane_not_restartable_note() -> String {
    msg!(
        "watch.note.pane_not_restartable",
        "このペインでは再起動できない · (r)estart は出ない"
    )
}

/// What is said under a row built from `ps` alone. `elapsed` is how long it has been running, which has nowhere else to go: `IDLE` means "since the
/// state last changed", and this row has no state to have changed.
fn no_record_note(elapsed: Option<&str>) -> String {
    match elapsed {
        Some(elapsed) => msg!(
            "watch.note.no_record_since",
            "セッションの記録が無い · {elapsed} 前から動いている · resume するものが無いので (r)estart も無い",
            elapsed = elapsed
        ),
        None => msg!(
            "watch.note.no_record",
            "セッションの記録が無い · resume するものが無いので (r)estart も無い"
        ),
    }
}

/// What to say under a session row, or None when it has nothing to add. The watcher's own session never gets one: it is offered no verbs at all, so naming a
/// verb it does not have would only confuse. The record note replaces the tmux one rather than adding to it: such a session may well be inside a pane, and
/// saying `(r)estart needs tmux` there would name the wrong reason. A machine without tmux installed answers the same as a session started outside it:
/// both have no pane, and the note names what is missing rather than guessing which of the two caused it.
pub fn session_restart_note(session: &AgentSessionRow, elapsed: Option<&str>) -> Option<String> {
    if session.is_self {
        return None;
    }
    if session.unrecorded {
        return Some(no_record_note(elapsed));
    }
    if session.pane.is_none() {
        return Some(no_tmux_note());
    }
    (!session.restartable).then(pane_not_restartable_note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.session_id = Some("id".to_string());
        row.pane = Some("%1".to_string());
        row.restartable = true;
        row.resume = Some("claude --resume id".to_string());
        row
    }

    #[test]
    fn the_note_names_what_is_missing_and_never_goes_under_the_watchers_own_session() {
        // Passing examples: a session in a pane has nothing to add; outside tmux it says so; with no record the record note replaces the tmux one.
        assert_eq!(session_restart_note(&session(), None), None);
        let mut outside = session();
        outside.pane = None;
        assert_eq!(session_restart_note(&outside, None), Some(no_tmux_note()));
        // In a pane that cannot be used for a restart: it says so, and does not say the session is outside tmux.
        let mut held = session();
        held.restartable = false;
        assert_eq!(session_restart_note(&held, None), Some(pane_not_restartable_note()));
        assert_ne!(pane_not_restartable_note(), no_tmux_note());
        let mut bare = session();
        bare.unrecorded = true;
        bare.pane = None;
        assert_eq!(session_restart_note(&bare, None), Some(no_record_note(None)));
        assert_eq!(
            session_restart_note(&bare, Some("1h")),
            Some(no_record_note(Some("1h")))
        );
        assert_ne!(no_record_note(None), no_tmux_note());
        assert!(no_record_note(Some("1h")).contains("1h"));
        // Failing example: the watcher's own session gets no note, in tmux or not.
        for pane in [None, Some("%1".to_string())] {
            let mut own = session();
            own.is_self = true;
            own.pane = pane;
            own.unrecorded = true;
            assert_eq!(session_restart_note(&own, None), None);
        }
    }
}
