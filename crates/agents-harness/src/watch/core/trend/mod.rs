//! What the screen draws from the events log: the recent course of each quota window, and the stretches in which a session was waiting. Pure.
//!
//! The reader hands over a [`TrendSnapshot`] (the lines of the look-back cut down to what is drawn), and the view asks it for one window's trend ([`TrendSnapshot::quota_trend`]) or for the waiting stretches of one session.
//! Nothing here invents a value: a stretch the log does not cover, or that it covered while no watch was writing, has no value (`None`), which is not 0 %.

pub mod quota;
pub mod window;

use std::collections::BTreeMap;

use crate::events::core::record::{Body, Record, State};
use crate::events::core::timeline::{Lifetime, lifetimes, segments};

/// One reading of a window, as the log has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub at_ms: i64,
    pub used_percent: f64,
    pub resets_at_ms: Option<i64>,
}

/// A stretch in which a session was waiting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wait {
    pub pid: u32,
    pub agent: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// The recent part of the log, cut down to what the screen draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrendSnapshot {
    /// The spans in which a writer was there. A value is carried only inside one of them.
    pub lifetimes: Vec<Lifetime>,
    /// The readings of each window, oldest first, by backend (lower case) and window name.
    pub marks: BTreeMap<(String, String), Vec<Mark>>,
    pub waits: Vec<Wait>,
}

impl TrendSnapshot {
    /// The snapshot of `records` (in time order) at `now_ms`.
    pub fn of(records: &[Record], now_ms: i64) -> TrendSnapshot {
        let lives = lifetimes(records, now_ms);
        let mut marks: BTreeMap<(String, String), Vec<Mark>> = BTreeMap::new();
        for record in records {
            if let Body::Quota(point) = &record.body {
                marks
                    .entry((point.backend.clone(), point.window.clone()))
                    .or_default()
                    .push(Mark {
                        at_ms: record.at_ms,
                        used_percent: point.used_percent,
                        resets_at_ms: point.resets_at_ms,
                    });
            }
        }
        let waits = segments(records, &lives)
            .into_iter()
            .filter(|segment| segment.state == State::Waiting)
            .map(|segment| Wait {
                pid: segment.pid,
                agent: segment.agent,
                start_ms: segment.start_ms,
                end_ms: segment.end_ms,
            })
            .collect();
        TrendSnapshot {
            lifetimes: lives,
            marks,
            waits,
        }
    }

    /// The stretches in which the session with this pid and agent was waiting, as `(start, end)`.
    pub fn waits_of(&self, pid: u32, agent: &str) -> Vec<(i64, i64)> {
        self.waits
            .iter()
            .filter(|wait| wait.pid == pid && wait.agent == agent)
            .map(|wait| (wait.start_ms, wait.end_ms))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::core::record::{Cause, Lifecycle, QuotaPoint, SessionChange};

    const MIN: i64 = 60_000;

    fn line(at_ms: i64, body: Body) -> Record {
        Record { at_ms, body }
    }

    fn change(at_ms: i64, pid: u32, agent: &str, to: Option<State>) -> Record {
        line(
            at_ms,
            Body::Session(SessionChange {
                agent: agent.into(),
                session: None,
                pid,
                clone: None,
                cwd: "/w".into(),
                role: None,
                from: None,
                to,
                cause: Cause::Change,
            }),
        )
    }

    fn quota(at_ms: i64, backend: &str, window: &str, used: f64) -> Record {
        line(
            at_ms,
            Body::Quota(QuotaPoint {
                backend: backend.into(),
                window: window.into(),
                used_percent: used,
                resets_at_ms: Some(at_ms + 60 * MIN),
            }),
        )
    }

    #[test]
    fn a_snapshot_keeps_the_readings_by_window_and_only_the_stretches_of_waiting() {
        let records = [
            line(0, Body::Watch(Lifecycle::Started)),
            quota(MIN, "claude", "5h", 10.0),
            change(2 * MIN, 7, "claude", Some(State::Busy)),
            quota(3 * MIN, "claude", "5h", 12.0),
            quota(3 * MIN, "codex", "5h", 1.0),
            change(4 * MIN, 7, "claude", Some(State::Waiting)),
            change(8 * MIN, 7, "claude", Some(State::Idle)),
            change(5 * MIN, 9, "codex", Some(State::Waiting)),
            line(10 * MIN, Body::Watch(Lifecycle::Stopped)),
        ];
        let mut sorted = records.to_vec();
        sorted.sort_by_key(|record| record.at_ms);
        let snapshot = TrendSnapshot::of(&sorted, 99 * MIN);
        let claude: Vec<(i64, f64)> = snapshot.marks[&("claude".to_string(), "5h".to_string())]
            .iter()
            .map(|mark| (mark.at_ms, mark.used_percent))
            .collect();
        assert_eq!(claude, [(MIN, 10.0), (3 * MIN, 12.0)]);
        assert_eq!(snapshot.marks[&("codex".to_string(), "5h".to_string())].len(), 1);
        assert_eq!(snapshot.lifetimes.len(), 1);
        // Waiting is told apart by pid and agent: the Codex session with the same kind of stretch is another one, and the busy and idle stretches are not waiting.
        assert_eq!(snapshot.waits_of(7, "claude"), [(4 * MIN, 8 * MIN)]);
        assert_eq!(snapshot.waits_of(9, "codex"), [(5 * MIN, 10 * MIN)]);
        assert!(snapshot.waits_of(7, "codex").is_empty());
        assert!(snapshot.waits_of(8, "claude").is_empty());
    }
}
