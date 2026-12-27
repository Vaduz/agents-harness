//! What an event does to the task a clone holds: the one rule both readers of the tasks log (`state::fold_into` and `stats::core::runs::runs_of`) share (→ docs/decisions/tasks.md#担当の記録の読み手-2-つは相手が居ない並びで同じ答えを出す).
//!
//! The two readers keep different things (`fold_into` one `Task` per clone, overwritten; `runs_of` every run as history), so the effect stays in each of them. What is decided here is only whether
//! the event applies and how: an assignment starts a task (and replaces one that is not done), the other kinds move the task of the same Issue, and a task that is done takes no more of them.
//! The match on `Kind` names every kind with no `_` arm, so a kind added to `Kind` fails to compile here, in one place.

use super::event::{Event, Kind};
use super::state::Phase;

/// What an event does to the task the clone holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// An assignment: a new task begins. `replaces` is true when the clone held a task that was not done, which the new one takes the place of.
    Start { replaces: bool },
    /// The event is for the task the clone holds, and the task takes it.
    Moves,
    /// The event does not fit the task (no task, another Issue, or a task that is done) and is left out of the reading.
    Skips,
}

/// What `event` does to `held`, the Issue and the phase of the task the clone holds (`None` when it holds none).
pub fn step(held: Option<(&str, Phase)>, event: &Event) -> Step {
    if matches!(event.kind, Kind::Assigned { .. }) {
        return Step::Start {
            replaces: held.is_some_and(|(_, phase)| phase != Phase::Done),
        };
    }
    let Some((_, phase)) = held.filter(|(issue, _)| *issue == event.issue) else {
        return Step::Skips;
    };
    match &event.kind {
        // The watch can append an alert just before an acceptance, so the CLI can write one to a task that is done; it gathers into the phase and changes nothing else.
        Kind::Alerted { .. } => Step::Moves,
        Kind::Reported { .. } | Kind::Rejected { .. } | Kind::Accepted | Kind::Withdrawn { .. } => {
            if phase == Phase::Done { Step::Skips } else { Step::Moves }
        }
        Kind::Assigned { .. } => Step::Skips,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::event::{AlertKind, sample};

    fn on(kind: Kind, issue: &str) -> Event {
        Event {
            issue: issue.into(),
            ..sample(kind)
        }
    }

    fn reported() -> Kind {
        Kind::Reported {
            commit: "abc".into(),
            message: None,
            summary: None,
            pr: None,
            branch: None,
        }
    }

    fn assigned() -> Kind {
        Kind::Assigned {
            session: None,
            message: None,
            note: None,
            flow: None,
            merge_method: None,
        }
    }

    // Each row is a pair: the kind that applies and the order that must not. Failing example: a task that is done takes a report again.
    #[test]
    fn an_event_applies_to_the_open_task_of_its_issue_and_not_to_a_done_one_or_another_issue() {
        let moves_kinds = [
            reported(),
            Kind::Rejected {
                reason: "r".into(),
                message: None,
            },
            Kind::Accepted,
            Kind::Withdrawn { reason: None },
        ];
        for kind in moves_kinds {
            let name = format!("{kind:?}");
            assert_eq!(
                step(Some(("1", Phase::Working)), &on(kind.clone(), "1")),
                Step::Moves,
                "{name}"
            );
            assert_eq!(
                step(Some(("1", Phase::Reported)), &on(kind.clone(), "1")),
                Step::Moves,
                "{name}"
            );
            assert_eq!(
                step(Some(("1", Phase::Done)), &on(kind.clone(), "1")),
                Step::Skips,
                "{name} after the end"
            );
            assert_eq!(
                step(Some(("1", Phase::Working)), &on(kind.clone(), "2")),
                Step::Skips,
                "{name} other Issue"
            );
            assert_eq!(step(None, &on(kind, "1")), Step::Skips, "no task");
        }
    }

    #[test]
    fn an_alert_gathers_into_the_task_of_its_issue_even_when_it_is_done() {
        let alert = Kind::Alerted {
            kind: AlertKind::Idle,
            message: None,
        };
        assert_eq!(step(Some(("1", Phase::Done)), &on(alert.clone(), "1")), Step::Moves);
        assert_eq!(step(Some(("1", Phase::Done)), &on(alert.clone(), "2")), Step::Skips);
        assert_eq!(step(None, &on(alert, "1")), Step::Skips);
    }

    #[test]
    fn an_assignment_starts_a_task_and_replaces_one_that_is_not_done() {
        let event = on(assigned(), "2");
        assert_eq!(step(None, &event), Step::Start { replaces: false });
        assert_eq!(step(Some(("1", Phase::Done)), &event), Step::Start { replaces: false });
        assert_eq!(
            step(Some(("1", Phase::Working)), &event),
            Step::Start { replaces: true }
        );
        assert_eq!(
            step(Some(("1", Phase::Reported)), &event),
            Step::Start { replaces: true }
        );
    }
}
