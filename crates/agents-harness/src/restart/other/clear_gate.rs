//! Whether `/clear` may be sent to the Worker session whose task has ended, beyond what typing into a pane already needs (the session is `idle`, the pane is not in copy mode, nobody typed a key lately: `message::core::notify::judge`).
//! Pure: the caller reads the task, the pending messages and the screen
//! (→ docs/decisions/restart.md#担当が終わった-worker-のペインは-clear-で会話を替え建て直しは遅れたバージョンのときに限る).
//!
//! Measured with Claude Code 2.1.323 (2026-11-13): `/clear` sent to a box that holds typed text was sent to the model as one message together with that text and cleared nothing; sent to a permission dialog,
//! Enter chose "Yes" and the command ran; sent while a background shell ran, the notice of that shell's end reached the new conversation as a message.

use crate::tasks::core::state::Phase;
use crate::watch::core::sessions::auto_restart::draft::has_draft;

/// What is known besides the pane's facts.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    /// The phase of the task of the clone, None when the clone has no task.
    pub phase: Option<Phase>,
    /// How many messages are pending for the session.
    pub pending: usize,
    /// `tmux capture-pane -e -p` of the pane, None when it could not be read.
    pub screen: Option<&'a str>,
}

/// Why `/clear` is not sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The task is not ended: still being worked, reported and waiting for the Organizer, or there is none.
    TaskNotEnded(Option<Phase>),
    /// This many messages are pending for the session; they would be left for a conversation that has ended.
    PendingMessages(usize),
    /// Something is typed in the input box.
    Draft,
    /// The input box could not be found on the screen, or the screen could not be read.
    DraftUnreadable,
}

/// Ok when nothing stops `/clear`. The order is the order of the reasons that do not change by themselves: the task, the messages, then the input box.
pub fn check(facts: &Facts) -> Result<(), Hold> {
    if facts.phase != Some(Phase::Done) {
        return Err(Hold::TaskNotEnded(facts.phase));
    }
    if facts.pending > 0 {
        return Err(Hold::PendingMessages(facts.pending));
    }
    match facts.screen.and_then(|screen| has_draft(screen, "claude")) {
        Some(false) => Ok(()),
        Some(true) => Err(Hold::Draft),
        None => Err(Hold::DraftUnreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Claude Code screen as `capture-pane -e -p` gives it, with `inside` as the lines of the input box.
    fn claude(inside: &str) -> String {
        let rule = "\u{1b}[2m────────────────────────────\u{1b}[0m";
        format!("\u{1b}[39m● hi\n{rule}\n{inside}\n{rule}\n  ⏵⏵ auto mode on\n")
    }

    #[test]
    fn clear_is_sent_only_for_an_ended_task_with_no_pending_message_and_an_empty_box() {
        let empty = claude("\u{1b}[39m❯\u{a0}");
        let placeholder = claude("❯\u{a0}\u{1b}[2mclear the draft\u{1b}[0m");
        let typed = claude("❯\u{a0}half typed");
        let facts = |phase, pending, screen| Facts { phase, pending, screen };
        // Passing examples: an ended task, nothing pending, an empty box or one with the dim suggestion the CLI draws after a turn.
        assert_eq!(check(&facts(Some(Phase::Done), 0, Some(&empty))), Ok(()));
        assert_eq!(check(&facts(Some(Phase::Done), 0, Some(&placeholder))), Ok(()));
        // Failing examples: each fact broken alone.
        assert_eq!(
            check(&facts(Some(Phase::Working), 0, Some(&empty))),
            Err(Hold::TaskNotEnded(Some(Phase::Working)))
        );
        assert_eq!(
            check(&facts(Some(Phase::Reported), 0, Some(&empty))),
            Err(Hold::TaskNotEnded(Some(Phase::Reported)))
        );
        assert_eq!(check(&facts(None, 0, Some(&empty))), Err(Hold::TaskNotEnded(None)));
        assert_eq!(
            check(&facts(Some(Phase::Done), 2, Some(&empty))),
            Err(Hold::PendingMessages(2))
        );
        assert_eq!(check(&facts(Some(Phase::Done), 0, Some(&typed))), Err(Hold::Draft));
        assert_eq!(
            check(&facts(Some(Phase::Done), 0, Some("no box\n"))),
            Err(Hold::DraftUnreadable)
        );
        assert_eq!(check(&facts(Some(Phase::Done), 0, None)), Err(Hold::DraftUnreadable));
    }

    #[test]
    fn the_task_is_judged_before_the_messages_and_the_messages_before_the_box() {
        let typed = claude("❯\u{a0}half typed");
        let all_wrong = Facts {
            phase: Some(Phase::Working),
            pending: 1,
            screen: Some(&typed),
        };
        assert_eq!(check(&all_wrong), Err(Hold::TaskNotEnded(Some(Phase::Working))));
        let two_wrong = Facts {
            phase: Some(Phase::Done),
            ..all_wrong
        };
        assert_eq!(check(&two_wrong), Err(Hold::PendingMessages(1)));
    }
}
