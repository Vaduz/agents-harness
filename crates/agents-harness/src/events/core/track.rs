//! What makes a line: the difference between what the watch saw last time and what it sees now. Pure.
//!
//! A `session` line is written only when a session appears, changes state, or leaves; a sample in which nothing differs writes nothing (so a busy session that starts the next prompt is not a line: the state is the same). When
//! the tracker has nothing remembered (the writer has just started, or took over from another), it writes the state of every live session once as a `baseline`, so a reader has a state to start from, and a baseline is not
//! counted as a start. A `quota` line is written when a window's percentage or reset time differs from the last one written, and once for each window when nothing is remembered.

use std::collections::BTreeMap;

use super::record::{Body, Cause, QuotaPoint, Record, SessionChange, State};

/// A live session as the watch saw it: the fields a line carries, and the state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub pid: u32,
    pub agent: String,
    pub session: Option<String>,
    pub clone: Option<String>,
    pub cwd: String,
    pub role: Option<String>,
    pub state: State,
}

impl Seen {
    fn change(&self, from: Option<State>, to: Option<State>, cause: Cause) -> SessionChange {
        SessionChange {
            agent: self.agent.clone(),
            session: self.session.clone(),
            pid: self.pid,
            clone: self.clone.clone(),
            cwd: self.cwd.clone(),
            role: self.role.clone(),
            from,
            to,
            cause,
        }
    }
}

/// A quota window: the backend and the window's name.
type QuotaKey = (String, String);

/// What was written of a window: the percentage (as bits, so that it compares exactly) and the reset time in seconds.
type QuotaValue = (u64, Option<i64>);

/// How far a reset time may move between readings and still be the same moment (milliseconds). A backend works the reset time out from the time left, so it drifts by seconds from one reading to the next; a window that really reset moves it by hours.
pub const RESET_JITTER_MS: i64 = 60_000;

/// Whether two reset times are the same moment, within `RESET_JITTER_MS`.
pub fn same_reset(a: Option<i64>, b: Option<i64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => (a - b).abs() <= RESET_JITTER_MS,
        _ => false,
    }
}

/// What the writer remembers between samples.
#[derive(Debug, Default)]
pub struct Tracker {
    sessions: Option<BTreeMap<u32, Seen>>,
    quotas: Option<BTreeMap<QuotaKey, QuotaValue>>,
}

impl Tracker {
    pub fn new() -> Tracker {
        Tracker::default()
    }

    /// Forgets everything, so the next sample is written as a baseline. Called when the writer's place is lost.
    pub fn forget(&mut self) {
        *self = Tracker::default();
    }

    /// The lines for one sample of the sessions. `seen` is every session this watch records (the caller has already left out the ones it must not).
    pub fn sessions(&mut self, seen: &[Seen], at_ms: i64) -> Vec<Record> {
        let line = |change: SessionChange| Record {
            at_ms,
            body: Body::Session(change),
        };
        let now: BTreeMap<u32, Seen> = seen.iter().map(|session| (session.pid, session.clone())).collect();
        let mut out = Vec::new();
        match &self.sessions {
            None => {
                for session in now.values() {
                    out.push(line(session.change(None, Some(session.state), Cause::Baseline)));
                }
            }
            Some(before) => {
                for (pid, session) in &now {
                    match before.get(pid) {
                        None => out.push(line(session.change(None, Some(session.state), Cause::Change))),
                        Some(was) if was.state != session.state => {
                            out.push(line(session.change(
                                Some(was.state),
                                Some(session.state),
                                Cause::Change,
                            )));
                        }
                        Some(_) => {}
                    }
                }
                for (pid, was) in before {
                    if !now.contains_key(pid) {
                        out.push(line(was.change(Some(was.state), None, Cause::Change)));
                    }
                }
            }
        }
        self.sessions = Some(now);
        out
    }

    /// The lines for one sample of the quota windows.
    pub fn quotas(&mut self, points: &[QuotaPoint], at_ms: i64) -> Vec<Record> {
        let remembered = self.quotas.get_or_insert_with(BTreeMap::new);
        let mut out = Vec::new();
        for point in points {
            let id = (point.backend.clone(), point.window.clone());
            let now = (point.used_percent.to_bits(), point.resets_at_ms);
            // A reading is written when the percentage differs, or the reset time moved by more than the drift. What is remembered is the last one written, so a slow drift in one direction does not escape.
            let same = remembered
                .get(&id)
                .is_some_and(|(percent, resets)| *percent == now.0 && same_reset(*resets, now.1));
            if !same {
                remembered.insert(id, now);
                out.push(Record {
                    at_ms,
                    body: Body::Quota(point.clone()),
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(pid: u32, state: State) -> Seen {
        Seen {
            pid,
            agent: "claude".into(),
            session: Some(format!("claude-{pid}")),
            clone: Some("repo2".into()),
            cwd: "/w/repo2".into(),
            role: Some("worker".into()),
            state,
        }
    }

    fn changes(records: &[Record]) -> Vec<(u32, Option<State>, Option<State>, Cause)> {
        records
            .iter()
            .map(|record| match &record.body {
                Body::Session(change) => (change.pid, change.from, change.to, change.cause),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_first_sample_writes_each_live_session_once_as_a_baseline() {
        let mut tracker = Tracker::new();
        let first = tracker.sessions(&[seen(1, State::Idle), seen(2, State::Busy)], 10);
        assert_eq!(
            changes(&first),
            [
                (1, None, Some(State::Idle), Cause::Baseline),
                (2, None, Some(State::Busy), Cause::Baseline)
            ]
        );
    }

    #[test]
    fn a_sample_in_which_nothing_changed_writes_nothing() {
        let mut tracker = Tracker::new();
        tracker.sessions(&[seen(1, State::Idle)], 10);
        assert!(tracker.sessions(&[seen(1, State::Idle)], 11).is_empty());
        assert!(tracker.sessions(&[seen(1, State::Idle)], 12).is_empty());
    }

    #[test]
    fn a_change_writes_one_line_with_the_state_before_and_after() {
        let mut tracker = Tracker::new();
        tracker.sessions(&[seen(1, State::Idle)], 10);
        let out = tracker.sessions(&[seen(1, State::Busy)], 11);
        assert_eq!(
            changes(&out),
            [(1, Some(State::Idle), Some(State::Busy), Cause::Change)]
        );
        assert_eq!(out[0].at_ms, 11);
    }

    #[test]
    fn a_session_that_appears_starts_and_one_that_leaves_ends_with_the_fields_it_had() {
        let mut tracker = Tracker::new();
        tracker.sessions(&[seen(1, State::Waiting)], 10);
        let out = tracker.sessions(&[seen(2, State::Idle)], 11);
        assert_eq!(
            changes(&out),
            [
                (2, None, Some(State::Idle), Cause::Change),
                (1, Some(State::Waiting), None, Cause::Change)
            ]
        );
        let Body::Session(ended) = &out[1].body else { panic!() };
        assert_eq!(ended.session.as_deref(), Some("claude-1"));
        assert_eq!(ended.clone.as_deref(), Some("repo2"));
    }

    #[test]
    fn after_forgetting_the_next_sample_is_a_baseline_again_and_not_a_start() {
        let mut tracker = Tracker::new();
        tracker.sessions(&[seen(1, State::Idle)], 10);
        tracker.forget();
        let out = tracker.sessions(&[seen(1, State::Idle)], 20);
        assert_eq!(changes(&out), [(1, None, Some(State::Idle), Cause::Baseline)]);
    }

    fn point(percent: f64, resets_at_ms: Option<i64>) -> QuotaPoint {
        QuotaPoint {
            backend: "claude".into(),
            window: "5h".into(),
            used_percent: percent,
            resets_at_ms,
        }
    }

    #[test]
    fn a_quota_window_is_written_once_and_then_only_when_its_value_moves() {
        let mut tracker = Tracker::new();
        assert_eq!(tracker.quotas(&[point(10.0, Some(5_000))], 1).len(), 1);
        assert!(tracker.quotas(&[point(10.0, Some(5_000))], 2).is_empty());
        assert_eq!(tracker.quotas(&[point(11.0, Some(5_000))], 3).len(), 1);
        assert_eq!(tracker.quotas(&[point(11.0, Some(9_000_000))], 4).len(), 1);
    }

    #[test]
    fn a_reset_time_that_only_drifts_by_seconds_is_not_a_movement_and_one_that_moves_by_hours_is() {
        let mut tracker = Tracker::new();
        tracker.quotas(&[point(10.0, Some(5_000_000))], 1);
        // Failing example: the drift of a few seconds that the backend's arithmetic makes.
        assert!(tracker.quotas(&[point(10.0, Some(5_004_000))], 2).is_empty());
        assert!(tracker.quotas(&[point(10.0, Some(4_995_000))], 3).is_empty());
        // Passing example: the window reset, so the time moved by hours.
        assert_eq!(
            tracker.quotas(&[point(10.0, Some(5_000_000 + 5 * 3_600_000))], 4).len(),
            1
        );
    }

    #[test]
    fn each_window_is_remembered_on_its_own() {
        let mut tracker = Tracker::new();
        let mut week = point(10.0, None);
        week.window = "week".into();
        assert_eq!(tracker.quotas(&[point(10.0, None), week.clone()], 1).len(), 2);
        assert!(tracker.quotas(&[point(10.0, None), week], 2).is_empty());
    }
}
