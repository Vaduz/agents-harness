//! From the lines of the events log to the spans of time that were observed, and the stretches in which each session was in one state. Pure.
//!
//! The log only says what changed, so it does not say whether the watch was looking while nothing changed. A **lifetime** is a span in which a writer was there: it begins at a `watch started` (or at the first line, when the
//! log's head is gone), and ends at the `watch stopped` of the same writer, or, when there is none (the process died, or another writer took over), at the last line written before the next `started`. The last lifetime of
//! the log runs to now while its last line is not older than twice the sign-of-life interval, and ends at its last line otherwise. Time that is in no lifetime is **not observed**, and time before the first line is **not
//! recorded**; neither is counted as busy, waiting or idle.

use std::collections::BTreeMap;

use crate::events::core::record::{Body, Lifecycle, Record, State};

/// How often the sign of life is written, in milliseconds. A reader treats a silence of twice this as "not observed". The writer (`watch`) reads it from here: the lifetime of a writer is known to the events, not to the writer.
pub const ALIVE_EVERY_MS: i64 = 5 * 60_000;

/// How long a writer may be silent before it is taken to be gone (twice the interval of its sign of life).
pub const SILENCE_MS: i64 = 2 * ALIVE_EVERY_MS;

/// A span in which a writer was there. The end is exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lifetime {
    pub start_ms: i64,
    pub end_ms: i64,
}

/// The lifetimes of the log. `records` is in time order.
pub fn lifetimes(records: &[Record], now_ms: i64) -> Vec<Lifetime> {
    let mut out: Vec<Lifetime> = Vec::new();
    let mut open: Option<i64> = None;
    let mut last_at: Option<i64> = None;
    for record in records {
        match &record.body {
            Body::Watch(Lifecycle::Started) => {
                if let (Some(start), Some(last)) = (open.take(), last_at) {
                    out.push(Lifetime {
                        start_ms: start,
                        end_ms: last.max(start),
                    });
                }
                open = Some(record.at_ms);
            }
            Body::Watch(Lifecycle::Stopped) => {
                if let Some(start) = open.take() {
                    out.push(Lifetime {
                        start_ms: start,
                        end_ms: record.at_ms.max(start),
                    });
                }
            }
            _ => {
                if open.is_none() {
                    open = Some(record.at_ms);
                }
            }
        }
        last_at = Some(record.at_ms);
    }
    if let (Some(start), Some(last)) = (open, last_at) {
        let end = if now_ms - last <= SILENCE_MS {
            now_ms.max(last)
        } else {
            last
        };
        out.push(Lifetime {
            start_ms: start,
            end_ms: end.max(start),
        });
    }
    out
}

/// A stretch in which one session was in one state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub pid: u32,
    pub agent: String,
    pub session: Option<String>,
    pub clone: Option<String>,
    pub cwd: String,
    pub state: State,
    pub start_ms: i64,
    pub end_ms: i64,
}

impl Segment {
    /// How the session is called in a table: its identifier, or its pid when the identifier could not be read.
    pub fn label(&self) -> String {
        self.session
            .clone()
            .unwrap_or_else(|| format!("{}-pid{}", self.agent, self.pid))
    }
}

struct Open {
    state: State,
    since_ms: i64,
    meta: Segment,
}

/// The stretches, inside the lifetimes only: a state is carried to the end of its lifetime and no further (what happened in the unobserved time is not known).
pub fn segments(records: &[Record], lifetimes: &[Lifetime]) -> Vec<Segment> {
    // A conversation identifier can be unreadable at the first samples of a session and appear later. The process is the same one, so the identifier read anywhere in the log names all of its stretches.
    let mut known: BTreeMap<(u32, String), String> = BTreeMap::new();
    for record in records {
        if let Body::Session(change) = &record.body
            && let Some(session) = &change.session
        {
            known.insert((change.pid, change.agent.clone()), session.clone());
        }
    }
    let mut out = Vec::new();
    for life in lifetimes {
        let mut open: BTreeMap<u32, Open> = BTreeMap::new();
        let close = |open: Open, end_ms: i64, out: &mut Vec<Segment>| {
            if end_ms > open.since_ms {
                out.push(Segment {
                    state: open.state,
                    start_ms: open.since_ms,
                    end_ms,
                    ..open.meta
                });
            }
        };
        for record in records
            .iter()
            .filter(|record| record.at_ms >= life.start_ms && record.at_ms <= life.end_ms)
        {
            let Body::Session(change) = &record.body else {
                continue;
            };
            if let Some(was) = open.remove(&change.pid) {
                close(was, record.at_ms, &mut out);
            }
            if let Some(state) = change.to {
                open.insert(
                    change.pid,
                    Open {
                        state,
                        since_ms: record.at_ms,
                        meta: Segment {
                            pid: change.pid,
                            agent: change.agent.clone(),
                            session: change
                                .session
                                .clone()
                                .or_else(|| known.get(&(change.pid, change.agent.clone())).cloned()),
                            clone: change.clone.clone(),
                            cwd: change.cwd.clone(),
                            state,
                            start_ms: record.at_ms,
                            end_ms: record.at_ms,
                        },
                    },
                );
            }
        }
        for (_, rest) in open {
            close(rest, life.end_ms, &mut out);
        }
    }
    out.sort_by_key(|segment| (segment.start_ms, segment.pid));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::core::record::{Cause, SessionChange};

    fn line(at_ms: i64, body: Body) -> Record {
        Record { at_ms, body }
    }

    fn started(at_ms: i64) -> Record {
        line(at_ms, Body::Watch(Lifecycle::Started))
    }

    fn stopped(at_ms: i64) -> Record {
        line(at_ms, Body::Watch(Lifecycle::Stopped))
    }

    fn change(at_ms: i64, pid: u32, from: Option<State>, to: Option<State>, cause: Cause) -> Record {
        line(
            at_ms,
            Body::Session(SessionChange {
                agent: "claude".into(),
                session: Some(format!("claude-{pid}")),
                pid,
                clone: Some("repo2".into()),
                cwd: "/w/repo2".into(),
                role: None,
                from,
                to,
                cause,
            }),
        )
    }

    const MIN: i64 = 60_000;

    #[test]
    fn a_writer_that_stopped_cleanly_has_a_lifetime_that_ends_at_its_stop() {
        let records = [started(0), line(5 * MIN, Body::Alive), stopped(7 * MIN)];
        assert_eq!(
            lifetimes(&records, 100 * MIN),
            [Lifetime {
                start_ms: 0,
                end_ms: 7 * MIN
            }]
        );
    }

    #[test]
    fn a_writer_that_died_ends_at_its_last_line_and_the_next_one_starts_where_it_started() {
        // The first writer's last line is at 10 minutes; the second started at 40. The 30 minutes between are not in any lifetime.
        let records = [
            started(0),
            line(10 * MIN, Body::Alive),
            started(40 * MIN),
            stopped(50 * MIN),
        ];
        assert_eq!(
            lifetimes(&records, 100 * MIN),
            [
                Lifetime {
                    start_ms: 0,
                    end_ms: 10 * MIN
                },
                Lifetime {
                    start_ms: 40 * MIN,
                    end_ms: 50 * MIN
                }
            ]
        );
    }

    #[test]
    fn the_last_lifetime_runs_to_now_while_the_writer_is_recent_and_ends_at_its_last_line_when_it_is_not() {
        let records = [started(0), line(10 * MIN, Body::Alive)];
        assert_eq!(
            lifetimes(&records, 15 * MIN),
            [Lifetime {
                start_ms: 0,
                end_ms: 15 * MIN
            }]
        );
        // Failing example: a writer silent for more than twice the interval is gone, and the time since is not observed.
        assert_eq!(
            lifetimes(&records, 10 * MIN + SILENCE_MS + 1),
            [Lifetime {
                start_ms: 0,
                end_ms: 10 * MIN
            }]
        );
    }

    #[test]
    fn a_log_whose_head_is_gone_begins_a_lifetime_at_its_first_line() {
        let records = [line(3 * MIN, Body::Alive), stopped(6 * MIN)];
        assert_eq!(
            lifetimes(&records, 9 * MIN),
            [Lifetime {
                start_ms: 3 * MIN,
                end_ms: 6 * MIN
            }]
        );
    }

    #[test]
    fn a_state_lasts_until_the_next_change_and_a_baseline_is_a_start_of_the_stretch_only() {
        let records = [
            started(0),
            change(0, 7, None, Some(State::Idle), Cause::Baseline),
            change(10 * MIN, 7, Some(State::Idle), Some(State::Busy), Cause::Change),
            change(30 * MIN, 7, Some(State::Busy), None, Cause::Change),
            stopped(40 * MIN),
        ];
        let life = lifetimes(&records, 99 * MIN);
        let found = segments(&records, &life);
        let shape: Vec<_> = found
            .iter()
            .map(|segment| (segment.state, segment.start_ms, segment.end_ms))
            .collect();
        assert_eq!(shape, [(State::Idle, 0, 10 * MIN), (State::Busy, 10 * MIN, 30 * MIN)]);
    }

    #[test]
    fn a_state_is_not_carried_across_the_time_nobody_was_looking() {
        // The session was busy when the first writer's last line was written (10 min), and the second writer found it busy at 40 min. The 30 minutes between are in no stretch.
        let records = [
            started(0),
            change(0, 7, None, Some(State::Busy), Cause::Baseline),
            line(10 * MIN, Body::Alive),
            started(40 * MIN),
            change(40 * MIN, 7, None, Some(State::Busy), Cause::Baseline),
            stopped(50 * MIN),
        ];
        let life = lifetimes(&records, 99 * MIN);
        let found = segments(&records, &life);
        let shape: Vec<_> = found.iter().map(|segment| (segment.start_ms, segment.end_ms)).collect();
        assert_eq!(shape, [(0, 10 * MIN), (40 * MIN, 50 * MIN)]);
    }

    #[test]
    fn an_identifier_read_late_names_the_stretches_before_it_too() {
        let mut first = change(0, 7, None, Some(State::Idle), Cause::Baseline);
        if let Body::Session(change) = &mut first.body {
            change.session = None;
        }
        let records = [
            started(0),
            first,
            change(5 * MIN, 7, Some(State::Idle), Some(State::Busy), Cause::Change),
            stopped(9 * MIN),
        ];
        let found = segments(&records, &lifetimes(&records, 99 * MIN));
        assert_eq!(
            found.iter().map(Segment::label).collect::<Vec<_>>(),
            ["claude-7", "claude-7"]
        );
        // Failing example: another process with the same pid under another agent is not given the identifier.
        let mut other = change(0, 7, None, Some(State::Idle), Cause::Baseline);
        if let Body::Session(change) = &mut other.body {
            change.session = None;
            change.agent = "codex".into();
        }
        let records = [
            started(0),
            change(0, 7, None, Some(State::Idle), Cause::Baseline),
            other,
            stopped(9 * MIN),
        ];
        let labels: Vec<String> = segments(&records, &lifetimes(&records, 99 * MIN))
            .iter()
            .map(Segment::label)
            .collect();
        assert!(labels.contains(&"codex-pid7".to_string()), "{labels:?}");
    }

    #[test]
    fn a_session_still_alive_at_the_end_of_a_lifetime_is_closed_there() {
        let records = [
            started(0),
            change(2 * MIN, 9, None, Some(State::Waiting), Cause::Change),
            stopped(5 * MIN),
        ];
        let found = segments(&records, &lifetimes(&records, 99 * MIN));
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].state, found[0].start_ms, found[0].end_ms),
            (State::Waiting, 2 * MIN, 5 * MIN)
        );
        assert_eq!(found[0].label(), "claude-9");
    }
}
