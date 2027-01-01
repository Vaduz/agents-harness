//! When the watch tells the Organizer about a task (→ docs/decisions/tasks.md#watch-は担当のセッションが無いときと報告しないまま-idle-が続くときに-organizer-へ-1-回だけ知らせる).
//!
//! Only a task that is `Working` is looked at: a reported task waits for the Organizer, and a done one waits for nothing. Two things are told, each once per phase (the log keeps what was told, so a restarted watch does
//! not tell it again): the session of the clone has been gone for `GONE_SECONDS` without a break (a restart takes seconds, so a shorter gap is not told), and the Worker has stayed `idle` for `idle_after_seconds` without
//! reporting. The idle time is counted from the later of two moments: when the session became idle, and when the phase began (the assignment, or the rejection that sent the task back), and not while the message that carries
//! it is still held for the Worker. The watch never reassigns or restarts: whose task it becomes is the Organizer's to decide, because the clone may hold work that is not committed.

use super::cloud::is_cloud;
use std::collections::BTreeMap;

use super::event::{AlertKind, By, Event, Kind, Role};
use super::state::{Phase, Task};
use crate::i18n::Lang;
use crate::msg_in;
use crate::session_status::Status;

/// How long a clone's session must have been gone before the watch tells. A restart (`harness restart`, the automatic one) puts the session back in seconds.
pub const GONE_SECONDS: i64 = 180;

/// The session of a clone as the watch reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Live {
    pub status: Status,
    pub idle_seconds: Option<u64>,
}

/// Remembers since when a clone has had no session, and returns for how long (in milliseconds) it has been so; None while there is one (and forgets).
pub fn gone_for(gone: &mut BTreeMap<String, i64>, key: &str, present: bool, now_ms: i64) -> Option<i64> {
    if present {
        gone.remove(key);
        return None;
    }
    let since = *gone.entry(key.to_string()).or_insert(now_ms);
    Some((now_ms - since).max(0))
}

/// How long the Worker has had the task in this phase, as far as the idle notice is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait {
    /// Seconds since the phase began (the assignment, or the rejection that sent the task back). None when the time cannot be read, and then only the session's idle time counts.
    pub since_seconds: Option<u64>,
    /// Whether the message that carries the task (the assignment or the rejection) is still held for the Worker: not delivered, so the Worker cannot have started.
    pub held: bool,
}

/// Seconds from `since` (an ISO time as the log writes it) to `now_ms`; 0 if `since` is later. None when `since` cannot be read.
pub fn seconds_since(since: &str, now_ms: i64) -> Option<u64> {
    let at = crate::iso::parse(since)?;
    Some((now_ms - at).max(0) as u64 / 1000)
}

/// What is due for `task` now, if anything (None otherwise). `gone_ms` is `gone_for`'s answer; `idle_after_seconds` is the threshold (0 turns the idle notice off). The idle time that counts is the shorter of the session's own idle time
/// and `wait.since_seconds` (that is, it is counted from the later of the two moments), and nothing is due while `wait.held`.
pub fn due(
    task: &Task,
    live: Option<&Live>,
    gone_ms: Option<i64>,
    idle_after_seconds: u64,
    wait: Wait,
) -> Option<AlertKind> {
    if task.phase != Phase::Working {
        return None;
    }
    match live {
        // A cloud Worker has no session on this machine to be missed.
        None if is_cloud(&task.clone) => None,
        None => (gone_ms? >= GONE_SECONDS * 1000 && !task.alerted.contains(&AlertKind::NoSession))
            .then_some(AlertKind::NoSession),
        Some(live) => {
            let counted = live
                .idle_seconds
                .map(|seconds| seconds.min(wait.since_seconds.unwrap_or(u64::MAX)));
            let idle = live.status.is_idle() && counted.is_some_and(|seconds| seconds >= idle_after_seconds);
            (idle_after_seconds > 0 && idle && !wait.held && !task.alerted.contains(&AlertKind::Idle))
                .then_some(AlertKind::Idle)
        }
    }
}

/// A notice that is due: which task of which repository, and which kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub repo: String,
    pub root: std::path::PathBuf,
    pub clone: String,
    pub issue: String,
    pub worker: u32,
    pub kind: AlertKind,
}

/// Whether the notice is still due in the log as it is now: the clone still holds the same Issue, in `Working`, and the kind was not told in this phase. Read again under the log's lock, because the watch decided from an older reading.
pub fn still_due(tasks: &BTreeMap<String, Task>, item: &Due) -> bool {
    tasks.get(&item.clone).is_some_and(|task| {
        task.issue == item.issue && task.phase == Phase::Working && !task.alerted.contains(&item.kind)
    })
}

/// The `alerted` line of a notice, written by the harness itself at `at` (an ISO 8601 time).
pub fn alerted_event(item: &Due, at: String) -> Event {
    Event {
        at,
        repo: item.repo.clone(),
        issue: item.issue.clone(),
        clone: item.clone.clone(),
        worker: item.worker,
        by: By {
            role: Role::Harness,
            clone: item.clone.clone(),
            session: None,
        },
        kind: Kind::Alerted {
            kind: item.kind,
            message: None,
        },
    }
}

/// The words of a notice to the Organizer, in the language the repository writes messages in. `minutes` is (idle threshold, gone gap), each in minutes.
pub fn notice_text(lang: Lang, item: &Due, minutes: (u64, u64)) -> String {
    let (idle_minutes, gone_minutes) = minutes;
    match item.kind {
        AlertKind::NoSession => msg_in!(
            lang,
            "tasks.alert_no_session",
            "Issue {issue} の担当 {clone} のセッションが、{minutes} 分以上無い。付け替えるなら harness tasks withdraw {issue}（その前に、clone に作業途中の変更が残っていないかを確かめる。watch は付け替えも再起動もしない）。",
            issue = item.issue,
            clone = item.clone,
            minutes = gone_minutes
        ),
        AlertKind::Idle => msg_in!(
            lang,
            "tasks.alert_idle",
            "Issue {issue} の担当 {clone} が、報告しないまま {minutes} 分以上 idle でいる。様子を見るか、付け替えるなら harness tasks withdraw {issue}（watch は付け替えも再起動もしない）。",
            issue = item.issue,
            clone = item.clone,
            minutes = idle_minutes
        ),
    }
}

/// The line the dashboard shows once the notice is sent.
pub fn sent_text(item: &Due) -> String {
    crate::msg!(
        "tasks.alert_sent",
        "担当の知らせを Organizer に送った: Issue {issue}（{clone}）",
        issue = item.issue,
        clone = item.clone
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    impl Wait {
        /// A wait that does not limit anything: for a caller that has only the session's own idle time.
        pub const NONE: Wait = Wait {
            since_seconds: None,
            held: false,
        };
    }

    fn task(phase: Phase, alerted: &[AlertKind]) -> Task {
        Task {
            clone: "r4".into(),
            worker: 4,
            issue: "656".into(),
            phase,
            assigned_at: "t".into(),
            since: "t".into(),
            session: None,
            assigned_message: None,
            rejected_message: None,
            reason: None,
            alerted: BTreeSet::from_iter(alerted.iter().copied()),
            flow: crate::tasks::core::flow::Flow::Push,
            merge_method: crate::tasks::core::flow::MergeMethod::Squash,
            commit: None,
            pr: None,
            branch: None,
        }
    }

    fn live(status: &str, idle: Option<u64>) -> Live {
        Live {
            status: Status::from_host(Some(status)),
            idle_seconds: idle,
        }
    }

    #[test]
    fn a_cloud_worker_is_not_told_about_as_a_session_that_is_gone() {
        let wait = Wait {
            since_seconds: None,
            held: false,
        };
        let gone = Some(GONE_SECONDS * 1000);
        let local = task(Phase::Working, &[]);
        let cloud = Task {
            clone: "cloud-1".into(),
            ..local.clone()
        };
        assert_eq!(due(&local, None, gone, 60, wait), Some(AlertKind::NoSession));
        assert_eq!(due(&cloud, None, gone, 60, wait), None);
    }

    #[test]
    fn a_session_that_is_gone_is_told_after_the_gap_and_only_once_per_phase() {
        let working = task(Phase::Working, &[]);
        let told = task(Phase::Working, &[AlertKind::NoSession]);
        let gap = GONE_SECONDS * 1000;
        // Failing: gone long enough and not told yet. Passing: a gap that is too short, one already told, and a session that is there.
        assert_eq!(
            due(&working, None, Some(gap), 1800, Wait::NONE),
            Some(AlertKind::NoSession)
        );
        assert_eq!(due(&working, None, Some(gap - 1), 1800, Wait::NONE), None);
        assert_eq!(due(&told, None, Some(gap * 5), 1800, Wait::NONE), None);
        assert_eq!(due(&working, Some(&live("busy", None)), None, 1800, Wait::NONE), None);
        assert_eq!(due(&working, None, None, 1800, Wait::NONE), None);
    }

    #[test]
    fn an_idle_worker_that_has_not_reported_is_told_after_the_threshold_and_only_once_per_phase() {
        let working = task(Phase::Working, &[]);
        assert_eq!(
            due(&working, Some(&live("idle", Some(1800))), None, 1800, Wait::NONE),
            Some(AlertKind::Idle)
        );
        for (label, session, idle_after) in [
            ("below the threshold", live("idle", Some(1799)), 1800),
            ("busy, whatever the idle time says", live("busy", Some(9999)), 1800),
            ("waiting for input", live("waiting", Some(9999)), 1800),
            ("idle time unknown", live("idle", None), 1800),
            ("the notice is off", live("idle", Some(9999)), 0),
        ] {
            assert_eq!(
                due(&working, Some(&session), None, idle_after, Wait::NONE),
                None,
                "{label}"
            );
        }
        let told = task(Phase::Working, &[AlertKind::Idle]);
        assert_eq!(
            due(&told, Some(&live("idle", Some(9999))), None, 1800, Wait::NONE),
            None
        );
        // A kind that was told does not stop the other.
        let told_gone = task(Phase::Working, &[AlertKind::NoSession]);
        assert_eq!(
            due(&told_gone, Some(&live("idle", Some(9999))), None, 1800, Wait::NONE),
            Some(AlertKind::Idle)
        );
    }

    #[test]
    fn the_idle_time_is_counted_from_the_later_of_the_idle_start_and_the_phase_start() {
        let working = task(Phase::Working, &[]);
        let wait = |since: Option<u64>| Wait {
            since_seconds: since,
            held: false,
        };
        let forty = live("idle", Some(2400));
        // Failing: assigned just now to a session that has been idle for 40 minutes, and one assigned 29 minutes and 59 seconds ago. Passing: 30 minutes after the assignment, and a Worker that was busy after it and has been idle 30 minutes.
        for (label, session, since, expected) in [
            ("just assigned to a session idle for 40 minutes", &forty, Some(0), None),
            ("29 minutes 59 seconds after the assignment", &forty, Some(1799), None),
            (
                "30 minutes after the assignment, idle all along",
                &forty,
                Some(1800),
                Some(AlertKind::Idle),
            ),
            (
                "busy after the assignment, then idle 29 minutes",
                &live("idle", Some(1740)),
                Some(5000),
                None,
            ),
            (
                "busy after the assignment, then idle 30 minutes",
                &live("idle", Some(1800)),
                Some(5000),
                Some(AlertKind::Idle),
            ),
            ("the phase start cannot be read", &forty, None, Some(AlertKind::Idle)),
        ] {
            assert_eq!(
                due(&working, Some(session), None, 1800, wait(since)),
                expected,
                "{label}"
            );
        }
        // A message that is still held means the Worker has not been told: nothing is due, however long the session has been idle.
        let held = Wait {
            since_seconds: Some(9999),
            held: true,
        };
        assert_eq!(due(&working, Some(&forty), None, 1800, held), None);
        // The notice of a missing session is not affected by the wait.
        assert_eq!(
            due(&working, None, Some(GONE_SECONDS * 1000), 1800, held),
            Some(AlertKind::NoSession)
        );
    }

    #[test]
    fn the_seconds_since_a_phase_began_are_read_from_the_log_time() {
        let at = crate::iso::parse("2026-11-13T06:52:54.295Z").unwrap();
        assert_eq!(seconds_since("2026-11-13T06:52:54.295Z", at + 1_999), Some(1));
        assert_eq!(
            seconds_since("2026-11-13T06:52:54.295Z", at - 5_000),
            Some(0),
            "a later time counts as 0"
        );
        assert_eq!(seconds_since("t", at), None);
    }

    #[test]
    fn a_reported_or_done_task_is_never_told() {
        for phase in [Phase::Reported, Phase::Done] {
            let task = task(phase, &[]);
            assert_eq!(due(&task, None, Some(i64::MAX), 1800, Wait::NONE), None);
            assert_eq!(
                due(&task, Some(&live("idle", Some(u64::MAX))), None, 1800, Wait::NONE),
                None
            );
        }
    }

    #[test]
    fn the_gap_is_counted_from_the_first_look_without_a_session_and_forgotten_when_one_returns() {
        let mut gone = BTreeMap::new();
        assert_eq!(gone_for(&mut gone, "r|c", false, 1_000), Some(0));
        assert_eq!(gone_for(&mut gone, "r|c", false, 61_000), Some(60_000));
        assert_eq!(gone_for(&mut gone, "r|c", true, 70_000), None);
        assert_eq!(
            gone_for(&mut gone, "r|c", false, 80_000),
            Some(0),
            "the gap starts again"
        );
    }

    fn due_item(issue: &str, kind: AlertKind) -> Due {
        Due {
            repo: "repo".into(),
            root: "/clones/repo".into(),
            clone: "r4".into(),
            issue: issue.into(),
            worker: 4,
            kind,
        }
    }

    #[test]
    fn a_notice_is_still_due_only_for_the_same_working_issue_that_was_not_told_in_this_phase() {
        let tasks = |task: Task| BTreeMap::from([("r4".to_string(), task)]);
        let item = due_item("656", AlertKind::Idle);
        // Passing: the same Issue, working, not told.
        assert!(still_due(&tasks(task(Phase::Working, &[])), &item));
        assert!(still_due(&tasks(task(Phase::Working, &[AlertKind::NoSession])), &item));
        // Failing: told already, not working, another Issue, no task.
        assert!(!still_due(&tasks(task(Phase::Working, &[AlertKind::Idle])), &item));
        assert!(!still_due(&tasks(task(Phase::Reported, &[])), &item));
        assert!(!still_due(
            &tasks(task(Phase::Working, &[])),
            &due_item("1", AlertKind::Idle)
        ));
        assert!(!still_due(&BTreeMap::new(), &item));
    }
}
