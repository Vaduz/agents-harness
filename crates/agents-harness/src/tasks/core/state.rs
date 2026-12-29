//! The tasks now, decided by reading the log from the top, and the judgements that stop a command (→ docs/decisions/tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る).
//!
//! A task is tied to the Worker's clone and has one of three phases: `Working` (assigned, or rejected after a report), `Reported`, and `Done` (accepted or withdrawn). The `alerted` events a phase has gathered are
//! kept with it and dropped when the phase changes, so the watch tells the Organizer once per phase. An event that does not fit (a report for an Issue the clone does not hold, or any report after the task is done) is left out of the reading (→ `step`).

use std::collections::{BTreeMap, BTreeSet};

use super::event::{AlertKind, Event, Kind};
use super::flow::{Flow, MergeMethod};
use super::step::{Step, step};
use crate::msg;

/// How far a task has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Working,
    Reported,
    Done,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Working => "working",
            Phase::Reported => "reported",
            Phase::Done => "done",
        }
    }

    /// The word the screen and the lists show.
    pub fn label(self) -> String {
        match self {
            Phase::Working => msg!("tasks.phase_working", "作業中"),
            Phase::Reported => msg!("tasks.phase_reported", "報告済み"),
            Phase::Done => msg!("tasks.phase_done", "終了"),
        }
    }
}

/// One clone's task as the log leaves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub clone: String,
    pub worker: u32,
    pub issue: String,
    pub phase: Phase,
    pub assigned_at: String,
    /// When the phase began.
    pub since: String,
    /// The Worker's conversation identifier when it was assigned.
    pub session: Option<String>,
    /// Why the last report was sent back, while the task is `Working` after a rejection.
    pub reason: Option<String>,
    /// The id of the message that carried the assignment (`harness message`), if it was sent by one.
    pub assigned_message: Option<String>,
    /// The id of the message that carried the last rejection, while the task is `Working` after one.
    pub rejected_message: Option<String>,
    /// What the watch has told the Organizer in this phase.
    pub alerted: BTreeSet<AlertKind>,
    /// The flow the task was assigned under; the push flow for a line that has none.
    pub flow: Flow,
    /// How the pull request is merged, as it was when the task was assigned.
    pub merge_method: MergeMethod,
    /// The commit of the last report (the 12 digits `report` writes), once the task has been reported.
    pub commit: Option<String>,
    /// The pull request and its branch, from the last report that had them.
    pub pr: Option<u64>,
    pub branch: Option<String>,
}

/// What the watch's session table shows of a task: the Issue and the phase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskCell {
    pub issue: String,
    pub phase: Phase,
}

impl TaskCell {
    pub fn of(task: &Task) -> TaskCell {
        TaskCell {
            issue: task.issue.clone(),
            phase: task.phase,
        }
    }
}

/// The tasks by clone, from the events oldest first.
pub fn fold(events: &[Event]) -> BTreeMap<String, Task> {
    let mut tasks: BTreeMap<String, Task> = BTreeMap::new();
    fold_into(&mut tasks, events);
    tasks
}

/// Applies `events` (oldest first, after the ones already applied) to `tasks`. `fold` of a log is the same as `fold_into` of its parts in order, so a reader that sees only the appended lines keeps the map and not the lines.
pub fn fold_into(tasks: &mut BTreeMap<String, Task>, events: &[Event]) {
    for event in events {
        let held = tasks.get(&event.clone).map(|task| (task.issue.as_str(), task.phase));
        match step(held, event) {
            Step::Skips => continue,
            Step::Start { .. } => {
                if let Kind::Assigned {
                    session,
                    message,
                    flow,
                    merge_method,
                    ..
                } = &event.kind
                {
                    tasks.insert(
                        event.clone.clone(),
                        Task {
                            clone: event.clone.clone(),
                            worker: event.worker,
                            issue: event.issue.clone(),
                            phase: Phase::Working,
                            assigned_at: event.at.clone(),
                            since: event.at.clone(),
                            session: session.clone(),
                            reason: None,
                            assigned_message: message.clone(),
                            rejected_message: None,
                            alerted: BTreeSet::new(),
                            flow: Flow::of_record(flow.as_deref()),
                            merge_method: MergeMethod::of_record(merge_method.as_deref()),
                            commit: None,
                            pr: None,
                            branch: None,
                        },
                    );
                }
                continue;
            }
            Step::Moves => {}
        }
        let Some(task) = tasks.get_mut(&event.clone) else {
            continue;
        };
        match &event.kind {
            Kind::Alerted { kind, .. } => {
                task.alerted.insert(*kind);
                continue;
            }
            Kind::Reported { commit, pr, branch, .. } => {
                task.phase = Phase::Reported;
                task.commit = Some(commit.clone());
                task.pr = *pr;
                task.branch.clone_from(branch);
            }
            Kind::Rejected { reason, message } => {
                task.phase = Phase::Working;
                task.reason = Some(reason.clone());
                task.rejected_message.clone_from(message);
            }
            Kind::Accepted | Kind::Withdrawn { .. } => task.phase = Phase::Done,
            Kind::Assigned { .. } => {}
        }
        task.since.clone_from(&event.at);
        task.alerted.clear();
    }
}

/// Why a command is stopped, as the data a decision table checks and the text the command prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The clone holds an Issue that is not done.
    Busy { clone: String, issue: String, phase: Phase },
    /// The Issue is held by another clone.
    IssueHeld { issue: String, clone: String },
    /// The clone holds no task, or one that is done.
    NoTask { clone: String },
    /// The clone's open Issue is not the one given.
    WrongIssue { clone: String, open: String, given: String },
    /// No clone holds the Issue (or it is done).
    IssueNotHeld { issue: String },
    /// The task is in a phase the command does not take (`need` names the phases it does).
    WrongPhase {
        clone: String,
        issue: String,
        phase: Phase,
        need: Vec<Phase>,
    },
}

impl Refusal {
    pub fn text(&self) -> String {
        match self {
            Refusal::Busy { clone, issue, phase } => msg!(
                "tasks.refuse_busy",
                "{clone} は、まだ終わっていない Issue {issue}（{phase}）を持っている。harness tasks withdraw {issue} で取り下げるか、報告を harness tasks accept {issue} で受け入れてから割り当てる",
                clone = clone,
                issue = issue,
                phase = phase.label()
            ),
            Refusal::IssueHeld { issue, clone } => msg!(
                "tasks.refuse_issue_held",
                "Issue {issue} は、{clone} が持っている。harness tasks withdraw {issue} で取り下げるか、報告を harness tasks accept {issue} で受け入れてから割り当てる",
                issue = issue,
                clone = clone
            ),
            Refusal::IssueNotHeld { issue } => msg!(
                "tasks.refuse_issue_not_held",
                "Issue {issue} を持っている clone は無い（担当が無いか、終わっている。harness tasks list で見る）",
                issue = issue
            ),
            Refusal::NoTask { clone } => msg!(
                "tasks.refuse_no_task",
                "{clone} には、終わっていない担当が無い。harness tasks brief で確認する（割り当ては Organizer が行う）",
                clone = clone
            ),
            Refusal::WrongIssue { clone, open, given } => msg!(
                "tasks.refuse_wrong_issue",
                "{clone} の担当は Issue {open} で、{given} ではない。Issue を省くか、{open} を指定して実行する",
                clone = clone,
                open = open,
                given = given
            ),
            Refusal::WrongPhase {
                clone,
                issue,
                phase,
                need,
            } => msg!(
                "tasks.refuse_wrong_phase",
                "{clone} の Issue {issue} は{phase}で、このコマンドは{need}の担当にだけ使える。harness tasks list で段階を確認する",
                clone = clone,
                issue = issue,
                phase = phase.label(),
                need = need
                    .iter()
                    .map(|phase| phase.label())
                    .collect::<Vec<_>>()
                    .join(&msg!("tasks.phase_or", "か"))
            ),
        }
    }
}

/// An assignment goes through when the clone has no task or a done one, and no other clone holds the Issue.
pub fn can_assign(tasks: &BTreeMap<String, Task>, clone: &str, issue: &str) -> Result<(), Refusal> {
    if let Some(task) = tasks.get(clone).filter(|task| task.phase != Phase::Done) {
        return Err(Refusal::Busy {
            clone: clone.to_string(),
            issue: task.issue.clone(),
            phase: task.phase,
        });
    }
    match tasks
        .values()
        .find(|task| task.phase != Phase::Done && task.issue == issue)
    {
        Some(task) => Err(Refusal::IssueHeld {
            issue: issue.to_string(),
            clone: task.clone.clone(),
        }),
        None => Ok(()),
    }
}

/// The clone's task for a command that works on an open one: it must not be done, must be the Issue given (when one is given), and must be in one of `phases`.
pub fn open_task<'a>(
    tasks: &'a BTreeMap<String, Task>,
    clone: &str,
    issue: Option<&str>,
    phases: &[Phase],
) -> Result<&'a Task, Refusal> {
    let task = tasks
        .get(clone)
        .filter(|task| task.phase != Phase::Done)
        .ok_or_else(|| Refusal::NoTask {
            clone: clone.to_string(),
        })?;
    if let Some(given) = issue.filter(|given| *given != task.issue) {
        return Err(Refusal::WrongIssue {
            clone: clone.to_string(),
            open: task.issue.clone(),
            given: given.to_string(),
        });
    }
    if !phases.contains(&task.phase) {
        return Err(Refusal::WrongPhase {
            clone: clone.to_string(),
            issue: task.issue.clone(),
            phase: task.phase,
            need: phases.to_vec(),
        });
    }
    Ok(task)
}

/// The open task of an Issue, for a command that is typed with the Issue (an Organizer's): in one of `phases`.
pub fn by_issue<'a>(tasks: &'a BTreeMap<String, Task>, issue: &str, phases: &[Phase]) -> Result<&'a Task, Refusal> {
    let task = tasks
        .values()
        .find(|task| task.phase != Phase::Done && task.issue == issue)
        .ok_or_else(|| Refusal::IssueNotHeld {
            issue: issue.to_string(),
        })?;
    if phases.contains(&task.phase) {
        Ok(task)
    } else {
        Err(Refusal::WrongPhase {
            clone: task.clone.clone(),
            issue: task.issue.clone(),
            phase: task.phase,
            need: phases.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::event::{By, Role, sample};

    fn at(event: &mut Event, minute: u32, clone: &str, worker: u32, issue: &str) {
        event.at = format!("2026-11-10T03:{minute:02}:00.000Z");
        event.clone = clone.into();
        event.worker = worker;
        event.issue = issue.into();
        event.by = By {
            role: Role::Organizer,
            clone: "repo".into(),
            session: None,
        };
    }

    fn event(kind: Kind, minute: u32, clone: &str, worker: u32, issue: &str) -> Event {
        let mut event = sample(kind);
        at(&mut event, minute, clone, worker, issue);
        event
    }

    fn assigned(minute: u32, clone: &str, worker: u32, issue: &str) -> Event {
        event(
            Kind::Assigned {
                session: Some("codex-019a".into()),
                message: None,
                note: None,
                flow: None,
                merge_method: None,
            },
            minute,
            clone,
            worker,
            issue,
        )
    }

    fn reported(minute: u32, clone: &str, worker: u32, issue: &str) -> Event {
        event(
            Kind::Reported {
                commit: "abc".into(),
                message: None,
                summary: None,
                pr: None,
                branch: None,
            },
            minute,
            clone,
            worker,
            issue,
        )
    }

    fn alert(minute: u32, clone: &str, worker: u32, issue: &str, kind: AlertKind) -> Event {
        event(Kind::Alerted { kind, message: None }, minute, clone, worker, issue)
    }

    #[test]
    fn the_task_keeps_the_ids_of_the_assignment_and_of_the_last_rejection() {
        // The assignment's message id is kept from `assigned`, the rejection's from the last `rejected` (a later one replaces it), and a new assignment starts both again.
        let assign = |minute, message: &str, issue: &str| {
            event(
                Kind::Assigned {
                    session: None,
                    message: Some(message.into()),
                    note: None,
                    flow: None,
                    merge_method: None,
                },
                minute,
                "r4",
                4,
                issue,
            )
        };
        let reject = |minute, message: &str| {
            event(
                Kind::Rejected {
                    reason: "足りない".into(),
                    message: Some(message.into()),
                },
                minute,
                "r4",
                4,
                "656",
            )
        };
        let ids = |events: Vec<Event>| {
            let task = fold(&events).remove("r4").unwrap();
            (task.assigned_message, task.rejected_message)
        };
        let some = |text: &str| Some(text.to_string());
        assert_eq!(ids(vec![assign(0, "m-1", "656")]), (some("m-1"), None));
        assert_eq!(
            ids(vec![
                assign(0, "m-1", "656"),
                reported(1, "r4", 4, "656"),
                reject(2, "m-2")
            ]),
            (some("m-1"), some("m-2"))
        );
        assert_eq!(
            ids(vec![
                assign(0, "m-1", "656"),
                reported(1, "r4", 4, "656"),
                reject(2, "m-2"),
                reported(3, "r4", 4, "656"),
                reject(4, "m-3")
            ]),
            (some("m-1"), some("m-3"))
        );
        assert_eq!(
            ids(vec![
                assign(0, "m-1", "656"),
                reported(1, "r4", 4, "656"),
                reject(2, "m-2"),
                assign(3, "m-4", "700")
            ]),
            (some("m-4"), None)
        );
    }

    #[test]
    fn the_phase_follows_assign_reject_report_and_accept_in_the_order_they_were_written() {
        let rejected = |minute| {
            event(
                Kind::Rejected {
                    reason: "足りない".into(),
                    message: None,
                },
                minute,
                "r4",
                4,
                "656",
            )
        };
        let accepted = |minute| event(Kind::Accepted, minute, "r4", 4, "656");
        let rows: Vec<(&str, Vec<Event>, Phase)> = vec![
            ("assigned", vec![assigned(0, "r4", 4, "656")], Phase::Working),
            (
                "reported",
                vec![assigned(0, "r4", 4, "656"), reported(1, "r4", 4, "656")],
                Phase::Reported,
            ),
            (
                "sent back after a report",
                vec![assigned(0, "r4", 4, "656"), reported(1, "r4", 4, "656"), rejected(2)],
                Phase::Working,
            ),
            (
                "sent back, reported again, accepted",
                vec![
                    assigned(0, "r4", 4, "656"),
                    reported(1, "r4", 4, "656"),
                    rejected(2),
                    reported(3, "r4", 4, "656"),
                    accepted(4),
                ],
                Phase::Done,
            ),
            (
                "withdrawn",
                vec![
                    assigned(0, "r4", 4, "656"),
                    event(Kind::Withdrawn { reason: None }, 1, "r4", 4, "656"),
                ],
                Phase::Done,
            ),
        ];
        for (label, events, want) in rows {
            assert_eq!(fold(&events)["r4"].phase, want, "{label}");
        }
        let sent_back = fold(&[assigned(0, "r4", 4, "656"), reported(1, "r4", 4, "656"), rejected(2)]);
        assert_eq!(sent_back["r4"].reason.as_deref(), Some("足りない"));
        assert_eq!(sent_back["r4"].since, "2026-11-10T03:02:00.000Z");
        assert_eq!(sent_back["r4"].assigned_at, "2026-11-10T03:00:00.000Z");
    }

    #[test]
    fn an_event_that_does_not_fit_is_left_out_and_a_new_assignment_starts_again() {
        // A report for an Issue the clone does not hold, and one for a clone that has nothing, change nothing.
        let tasks = fold(&[
            reported(0, "r5", 5, "1"),
            assigned(1, "r4", 4, "656"),
            reported(2, "r4", 4, "999"),
        ]);
        assert!(!tasks.contains_key("r5"));
        assert_eq!(tasks["r4"].phase, Phase::Working);
        // The next assignment replaces a done task and clears what the old one gathered.
        let tasks = fold(&[
            assigned(0, "r4", 4, "656"),
            alert(1, "r4", 4, "656", AlertKind::Idle),
            event(Kind::Accepted, 2, "r4", 4, "656"),
            assigned(3, "r4", 4, "700"),
        ]);
        assert_eq!((tasks["r4"].issue.as_str(), tasks["r4"].phase), ("700", Phase::Working));
        assert!(tasks["r4"].alerted.is_empty());
    }

    #[test]
    fn an_alert_is_kept_for_its_phase_and_dropped_when_the_phase_changes() {
        let held = fold(&[assigned(0, "r4", 4, "656"), alert(1, "r4", 4, "656", AlertKind::Idle)]);
        assert!(held["r4"].alerted.contains(&AlertKind::Idle));
        assert_eq!(
            held["r4"].since, "2026-11-10T03:00:00.000Z",
            "an alert does not begin a phase"
        );
        let moved = fold(&[
            assigned(0, "r4", 4, "656"),
            alert(1, "r4", 4, "656", AlertKind::Idle),
            reported(2, "r4", 4, "656"),
        ]);
        assert!(moved["r4"].alerted.is_empty());
    }

    #[test]
    fn an_assignment_is_refused_for_a_clone_or_an_issue_that_is_not_done_and_goes_through_otherwise() {
        let open = fold(&[assigned(0, "r4", 4, "656")]);
        let done = fold(&[assigned(0, "r4", 4, "656"), event(Kind::Accepted, 1, "r4", 4, "656")]);
        // Failing examples: a second one for the clone (working, or reported), and the same Issue for another clone.
        assert_eq!(
            can_assign(&open, "r4", "700"),
            Err(Refusal::Busy {
                clone: "r4".into(),
                issue: "656".into(),
                phase: Phase::Working
            })
        );
        let reported_open = fold(&[assigned(0, "r4", 4, "656"), reported(1, "r4", 4, "656")]);
        assert!(matches!(
            can_assign(&reported_open, "r4", "700"),
            Err(Refusal::Busy {
                phase: Phase::Reported,
                ..
            })
        ));
        assert_eq!(
            can_assign(&open, "r5", "656"),
            Err(Refusal::IssueHeld {
                issue: "656".into(),
                clone: "r4".into()
            })
        );
        // Passing examples: after it is done, a clone with no task, and another Issue for another clone.
        assert_eq!(can_assign(&done, "r4", "700"), Ok(()));
        assert_eq!(can_assign(&done, "r4", "656"), Ok(()));
        assert_eq!(can_assign(&BTreeMap::new(), "r4", "656"), Ok(()));
        assert_eq!(can_assign(&open, "r5", "700"), Ok(()));
    }

    #[test]
    fn a_command_on_an_open_task_is_refused_for_the_wrong_issue_phase_or_clone() {
        let working = fold(&[assigned(0, "r4", 4, "656")]);
        let reported_task = fold(&[assigned(0, "r4", 4, "656"), reported(1, "r4", 4, "656")]);
        let done = fold(&[assigned(0, "r4", 4, "656"), event(Kind::Accepted, 1, "r4", 4, "656")]);
        let need_report = |tasks: &BTreeMap<String, Task>, clone: &str, issue: Option<&str>| {
            open_task(tasks, clone, issue, &[Phase::Working]).map(|task| task.issue.clone())
        };
        assert_eq!(need_report(&working, "r4", None), Ok("656".into()));
        assert_eq!(need_report(&working, "r4", Some("656")), Ok("656".into()));
        assert!(matches!(
            need_report(&working, "r4", Some("1")),
            Err(Refusal::WrongIssue { .. })
        ));
        assert!(matches!(
            need_report(&reported_task, "r4", None),
            Err(Refusal::WrongPhase {
                phase: Phase::Reported,
                ..
            })
        ));
        assert!(matches!(need_report(&done, "r4", None), Err(Refusal::NoTask { .. })));
        assert!(matches!(need_report(&working, "r9", None), Err(Refusal::NoTask { .. })));
        // Every refusal has a sentence.
        for refusal in [
            need_report(&working, "r4", Some("1")),
            need_report(&done, "r4", None),
            need_report(&reported_task, "r4", None),
        ] {
            assert!(!refusal.unwrap_err().text().is_empty());
        }
    }

    #[test]
    fn an_organizers_command_finds_the_open_task_by_its_issue() {
        let tasks = fold(&[
            assigned(0, "r4", 4, "656"),
            reported(1, "r4", 4, "656"),
            assigned(2, "r5", 5, "700"),
            assigned(3, "r6", 6, "800"),
            event(Kind::Accepted, 4, "r6", 6, "800"),
        ]);
        let got = |issue: &str, phases: &[Phase]| by_issue(&tasks, issue, phases).map(|task| task.clone.clone());
        assert_eq!(got("656", &[Phase::Reported]), Ok("r4".into()));
        assert!(matches!(
            got("700", &[Phase::Reported]),
            Err(Refusal::WrongPhase { .. })
        ));
        assert_eq!(got("700", &[Phase::Working, Phase::Reported]), Ok("r5".into()));
        // An Issue nobody holds, and one that is done.
        for issue in ["999", "800"] {
            assert!(
                matches!(got(issue, &[Phase::Reported]), Err(Refusal::IssueNotHeld { .. })),
                "{issue}"
            );
        }
    }
}
