//! Whether the model and effort of a running Worker session may be changed now, beyond what typing into a pane already needs (the session is `idle`, the pane is not in copy mode, nobody typed a key lately:
//! `message::core::notify::judge`). Pure: the caller reads the task and the screen
//! (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).
//!
//! A model change in the middle of a conversation makes the next request read the whole history again (the cache is per model; Claude Code asks "Switch model? … the full history gets re-read"), so it is sent only
//! while no task is being worked or waiting for acceptance. Measured with Claude Code 2.1.325 (2026-11-15): the keys typed into a box that holds a draft, or into a dialog, go to the draft or the dialog.

use crate::tasks::core::state::Phase;
use crate::watch::core::sessions::auto_restart::draft::has_draft;

/// What is known besides the pane's facts.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    /// The phase of the task of the clone, None when the clone has none.
    pub phase: Option<Phase>,
    /// `tmux capture-pane -e -p` of the pane, None when it could not be read.
    pub screen: Option<&'a str>,
}

/// Why nothing is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// A task is being worked or waits for acceptance.
    TaskActive(Phase),
    /// Something is typed in the input box.
    Draft,
    /// The input box could not be found on the screen, or the screen could not be read.
    DraftUnreadable,
}

/// Ok when nothing stops the change. The order is the order of the reasons that do not change by themselves: the task, then the input box.
pub fn check(facts: &Facts) -> Result<(), Hold> {
    if let Some(phase @ (Phase::Working | Phase::Reported)) = facts.phase {
        return Err(Hold::TaskActive(phase));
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

    fn claude(inside: &str) -> String {
        let rule = "\u{1b}[2m────────────────────────────\u{1b}[0m";
        format!("\u{1b}[39m● hi\n{rule}\n{inside}\n{rule}\n  ⏵⏵ auto mode on\n")
    }

    #[test]
    fn the_change_is_sent_only_with_no_active_task_and_an_empty_box() {
        let empty = claude("\u{1b}[39m❯\u{a0}");
        let typed = claude("❯\u{a0}half typed");
        let facts = |phase, screen| Facts { phase, screen };
        // Passing examples: an ended task, and no task, with an empty box.
        assert_eq!(check(&facts(Some(Phase::Done), Some(&empty))), Ok(()));
        assert_eq!(check(&facts(None, Some(&empty))), Ok(()));
        // Failing examples: each fact broken alone.
        assert_eq!(
            check(&facts(Some(Phase::Working), Some(&empty))),
            Err(Hold::TaskActive(Phase::Working))
        );
        assert_eq!(
            check(&facts(Some(Phase::Reported), Some(&empty))),
            Err(Hold::TaskActive(Phase::Reported))
        );
        assert_eq!(check(&facts(Some(Phase::Done), Some(&typed))), Err(Hold::Draft));
        assert_eq!(
            check(&facts(Some(Phase::Done), Some("no box\n"))),
            Err(Hold::DraftUnreadable)
        );
        assert_eq!(check(&facts(None, None)), Err(Hold::DraftUnreadable));
        // The task is judged before the box.
        assert_eq!(
            check(&facts(Some(Phase::Working), Some(&typed))),
            Err(Hold::TaskActive(Phase::Working))
        );
    }
}
