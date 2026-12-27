//! The tasks of the tasks log as runs: one Issue held by one clone, from an assignment to its end. Pure.

use std::collections::BTreeMap;

use super::report::IssueRun;
use crate::iso;
use crate::tasks::core::event::{Event, Kind};
use crate::tasks::core::state::Phase;
use crate::tasks::core::step::{Step, step};

/// The runs in the events of one log (oldest first). A clone holds one task at a time, so its events are read in order: an assignment opens a run, a report and a rejection move it, an acceptance or a withdrawal ends it.
/// An event that does not fit (a report with no run open or after the end, a time that cannot be read) is left out, as the reading of the current tasks leaves it out (both ask `tasks::core::step::step`). A run that is not ended when its clone is assigned again ends at that time, as a withdrawal.
pub fn runs_of(events: &[Event]) -> Vec<IssueRun> {
    let mut out: Vec<IssueRun> = Vec::new();
    let mut open: BTreeMap<String, usize> = BTreeMap::new();
    for event in events {
        let Some(at) = iso::parse(&event.at) else {
            continue;
        };
        let held = open.get(&event.clone).map(|index| {
            let run = &out[*index];
            (run.issue.as_str(), phase_of(run))
        });
        match step(held, event) {
            Step::Skips => {}
            Step::Start { replaces } => {
                // A clone that is assigned again before its task ends: the older run ends at that time, as a withdrawal that no line wrote (the CLI refuses this order).
                if let (true, Some(index)) = (replaces, open.get(&event.clone)) {
                    out[*index].withdrawn_ms = Some(at);
                }
                open.insert(event.clone.clone(), out.len());
                out.push(IssueRun {
                    issue: event.issue.clone(),
                    clone: event.clone.clone(),
                    worker: event.worker,
                    assigned_ms: at,
                    reported_ms: None,
                    accepted_ms: None,
                    withdrawn_ms: None,
                    rejections: 0,
                });
            }
            Step::Moves => {
                let Some(index) = open.get(&event.clone).copied() else {
                    continue;
                };
                // The kinds are all named, with no `_` arm: a kind added to `Kind` fails to compile here as it does in `tasks::core::step::step`, so neither reading is left behind.
                match &event.kind {
                    Kind::Assigned { .. } | Kind::Alerted { .. } => {}
                    Kind::Reported { .. } => out[index].reported_ms = Some(at),
                    Kind::Rejected { .. } => out[index].rejections += 1,
                    Kind::Accepted => {
                        out[index].accepted_ms = Some(at);
                        open.remove(&event.clone);
                    }
                    Kind::Withdrawn { .. } => {
                        out[index].withdrawn_ms = Some(at);
                        open.remove(&event.clone);
                    }
                }
            }
        }
    }
    out
}

/// The phase of an open run, as the current reading of the task would have it.
fn phase_of(run: &IssueRun) -> Phase {
    if run.reported_ms.is_some() {
        Phase::Reported
    } else {
        Phase::Working
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::event::sample;

    fn at(event: Event, time: &str, issue: &str, clone: &str) -> Event {
        Event {
            at: time.to_string(),
            issue: issue.to_string(),
            clone: clone.to_string(),
            ..event
        }
    }

    fn assigned(time: &str, issue: &str, clone: &str) -> Event {
        at(
            sample(Kind::Assigned {
                session: None,
                message: None,
                note: None,
                flow: None,
                merge_method: None,
            }),
            time,
            issue,
            clone,
        )
    }

    fn reported(time: &str, issue: &str, clone: &str) -> Event {
        at(
            sample(Kind::Reported {
                commit: "abc".into(),
                message: None,
                summary: None,
                pr: None,
                branch: None,
            }),
            time,
            issue,
            clone,
        )
    }

    fn rejected(time: &str, issue: &str, clone: &str) -> Event {
        at(
            sample(Kind::Rejected {
                reason: "r".into(),
                message: None,
            }),
            time,
            issue,
            clone,
        )
    }

    fn accepted(time: &str, issue: &str, clone: &str) -> Event {
        at(sample(Kind::Accepted), time, issue, clone)
    }

    fn ms(text: &str) -> i64 {
        iso::parse(text).unwrap()
    }

    #[test]
    fn a_run_runs_from_the_assignment_to_the_acceptance_with_the_last_report_and_the_rejections() {
        let events = [
            assigned("2026-11-10T01:00:00Z", "656", "repo2"),
            reported("2026-11-10T02:00:00Z", "656", "repo2"),
            rejected("2026-11-10T02:10:00Z", "656", "repo2"),
            reported("2026-11-10T03:00:00Z", "656", "repo2"),
            accepted("2026-11-10T03:30:00Z", "656", "repo2"),
        ];
        let runs = runs_of(&events);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].assigned_ms, ms("2026-11-10T01:00:00Z"));
        assert_eq!(runs[0].reported_ms, Some(ms("2026-11-10T03:00:00Z")));
        assert_eq!(runs[0].accepted_ms, Some(ms("2026-11-10T03:30:00Z")));
        assert_eq!(runs[0].rejections, 1);
    }

    #[test]
    fn a_clone_that_takes_a_next_issue_after_an_end_makes_a_second_run_and_clones_do_not_mix() {
        let events = [
            assigned("2026-11-10T01:00:00Z", "1", "repo2"),
            assigned("2026-11-10T01:05:00Z", "2", "repo3"),
            accepted("2026-11-10T02:00:00Z", "1", "repo2"),
            assigned("2026-11-10T02:10:00Z", "3", "repo2"),
        ];
        let runs = runs_of(&events);
        let shape: Vec<_> = runs
            .iter()
            .map(|run| (run.issue.as_str(), run.clone.as_str(), run.accepted_ms.is_some()))
            .collect();
        assert_eq!(
            shape,
            [("1", "repo2", true), ("2", "repo3", false), ("3", "repo2", false)]
        );
    }

    #[test]
    fn an_event_that_does_not_fit_is_left_out() {
        // A report with no run open, and a report for an Issue the clone does not hold.
        let events = [
            reported("2026-11-10T00:30:00Z", "9", "repo2"),
            assigned("2026-11-10T01:00:00Z", "1", "repo2"),
            reported("2026-11-10T01:30:00Z", "other", "repo2"),
        ];
        let runs = runs_of(&events);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].reported_ms, None);
    }

    // The run of a clone and its task in `fold` agree on the sequences the CLI writes (an assignment only for a clone whose task is done, and the other kinds only for the open Issue): the Issue, and whether it has ended. They are not defined to agree on sequences the CLI refuses to write. Failing example: a kind that only one of the two reads.
    #[test]
    fn a_run_and_the_task_of_its_clone_agree_on_the_sequences_the_cli_writes() {
        use crate::tasks::core::state::{Phase, fold};
        let alerted = at(
            sample(Kind::Alerted {
                kind: crate::tasks::core::event::AlertKind::Idle,
                message: None,
            }),
            "2026-11-10T01:20:00Z",
            "1",
            "repo2",
        );
        let withdrawn = at(
            sample(Kind::Withdrawn { reason: None }),
            "2026-11-10T04:00:00Z",
            "2",
            "repo2",
        );
        let steps = [
            assigned("2026-11-10T01:00:00Z", "1", "repo2"),
            alerted,
            reported("2026-11-10T02:00:00Z", "1", "repo2"),
            rejected("2026-11-10T02:10:00Z", "1", "repo2"),
            reported("2026-11-10T03:00:00Z", "1", "repo2"),
            accepted("2026-11-10T03:30:00Z", "1", "repo2"),
            assigned("2026-11-10T03:40:00Z", "2", "repo2"),
            withdrawn,
            assigned("2026-11-10T04:10:00Z", "3", "repo2"),
        ];
        for end in 1..=steps.len() {
            let events = &steps[..end];
            let runs = runs_of(events);
            let last = runs.last().unwrap();
            let task = &fold(events)["repo2"];
            assert_eq!(last.issue, task.issue, "after {end} events");
            let ended = last.accepted_ms.is_some() || last.withdrawn_ms.is_some();
            assert_eq!(ended, task.phase == Phase::Done, "after {end} events");
        }
    }

    // The orders the CLI refuses to write, passed through both readers: they give the same answer. Failing examples (on the readers before they shared `step`): A, `runs_of` kept the first task open and dropped the second task while `fold` held the second task; B, `fold` held the task as reported again while `runs_of` kept it accepted.
    #[test]
    fn a_run_and_the_task_agree_on_the_orders_the_cli_refuses_to_write() {
        use crate::tasks::core::state::{Phase, fold};
        // A: a second assignment before the first task ends. The task is the second Issue, reported; the first run ends at the time of the second assignment, as a withdrawal, and the second run is reported.
        let a = [
            assigned("2026-11-10T01:00:00Z", "1", "repo2"),
            assigned("2026-11-10T02:00:00Z", "2", "repo2"),
            reported("2026-11-10T03:00:00Z", "2", "repo2"),
        ];
        let runs = runs_of(&a);
        let shape: Vec<_> = runs
            .iter()
            .map(|run| (run.issue.as_str(), run.withdrawn_ms, run.reported_ms, run.accepted_ms))
            .collect();
        assert_eq!(
            shape,
            [
                ("1", Some(ms("2026-11-10T02:00:00Z")), None, None),
                ("2", None, Some(ms("2026-11-10T03:00:00Z")), None),
            ]
        );
        let task = &fold(&a)["repo2"];
        assert_eq!((task.issue.as_str(), task.phase), ("2", Phase::Reported));
        // B: a report after the acceptance of the same Issue. The run stays accepted with its first report, and the task stays done.
        let b = [
            assigned("2026-11-10T01:00:00Z", "1", "repo2"),
            reported("2026-11-10T02:00:00Z", "1", "repo2"),
            accepted("2026-11-10T03:00:00Z", "1", "repo2"),
            reported("2026-11-10T04:00:00Z", "1", "repo2"),
        ];
        let runs = runs_of(&b);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].reported_ms, Some(ms("2026-11-10T02:00:00Z")));
        assert_eq!(runs[0].accepted_ms, Some(ms("2026-11-10T03:00:00Z")));
        let task = &fold(&b)["repo2"];
        assert_eq!(task.phase, Phase::Done);
        assert_eq!(task.since, "2026-11-10T03:00:00Z");
        // A rejection, a second acceptance and a withdrawal after the end are left out by both.
        let mut more = b.to_vec();
        more.push(rejected("2026-11-10T05:00:00Z", "1", "repo2"));
        more.push(accepted("2026-11-10T06:00:00Z", "1", "repo2"));
        more.push(at(
            sample(Kind::Withdrawn { reason: None }),
            "2026-11-10T07:00:00Z",
            "1",
            "repo2",
        ));
        let runs = runs_of(&more);
        assert_eq!((runs.len(), runs[0].rejections, runs[0].withdrawn_ms), (1, 0, None));
        assert_eq!(runs[0].accepted_ms, Some(ms("2026-11-10T03:00:00Z")));
        let task = &fold(&more)["repo2"];
        assert_eq!((task.phase, task.since.as_str()), (Phase::Done, "2026-11-10T03:00:00Z"));
        // An alert for a task that is done is still gathered by the task (the watch can write one just before an acceptance) and is not a run's concern.
        let mut alerted = b[..3].to_vec();
        alerted.push(at(
            sample(Kind::Alerted {
                kind: crate::tasks::core::event::AlertKind::Idle,
                message: None,
            }),
            "2026-11-10T04:00:00Z",
            "1",
            "repo2",
        ));
        let task = &fold(&alerted)["repo2"];
        assert_eq!(task.phase, Phase::Done);
        assert!(task.alerted.contains(&crate::tasks::core::event::AlertKind::Idle));
        assert_eq!(runs_of(&alerted).len(), 1);
    }
}
