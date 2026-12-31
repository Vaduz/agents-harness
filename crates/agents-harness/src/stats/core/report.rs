//! The four totals of `harness stats`, made from the lines of the events log and the tasks. Pure: the transcripts (for tokens) come in as a function, the clock as a number.
//!
//! What cannot be known is said, not turned into 0: time before the log began is **no record**, time in which no writer was there is **not observed**, and tokens whose transcript is missing or empty are **unreadable**.
//! Codex has no `waiting` state in what the watch reads, so its waiting is **not observable**, and the table says so. The tokens leave out Claude's subagents.

mod days;
mod issues;
mod quota;

use super::labels::Labels;
use super::repository::Repository;
use super::tokens::{Counted, Usage};
use crate::events::core::record::{Record, State};
use crate::events::core::timeline::{Segment, lifetimes, segments};
use crate::iso;
use crate::period::Span;

/// How many of the longest waits are listed.
pub const WAIT_LIST: usize = 20;

/// A task as the tasks log tells it: one Issue held by one clone from an assignment to its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueRun {
    pub issue: String,
    pub clone: String,
    pub worker: u32,
    pub assigned_ms: i64,
    /// The last report before the task ended or now.
    pub reported_ms: Option<i64>,
    pub accepted_ms: Option<i64>,
    pub withdrawn_ms: Option<i64>,
    pub rejections: u32,
}

/// How far a task has come, for the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Accepted,
    Withdrawn,
    Reported,
    Working,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueRow {
    pub run: IssueRun,
    pub stage: Stage,
    /// From the assignment to the acceptance. None until it is accepted.
    pub total_ms: Option<i64>,
    /// From the last report to the acceptance.
    pub review_ms: Option<i64>,
    /// The tokens the sessions of the clone used between the assignment and the end (or now).
    pub tokens: Counted<Usage>,
}

/// One session on one local day: the milliseconds in each state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayRow {
    pub day: String,
    pub session: String,
    pub agent: String,
    pub clone: Option<String>,
    /// In the order of `State::ALL`.
    pub ms: [i64; 5],
}

/// What is not known about a local day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayNote {
    pub day: String,
    /// The part of the day (inside the span) before the log began.
    pub no_record_ms: i64,
    /// The part in which no writer was there.
    pub unobserved_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wait {
    pub session: String,
    pub agent: String,
    pub clone: Option<String>,
    pub start_ms: i64,
    pub ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaCycle {
    pub resets_ms: Option<i64>,
    pub start_ms: i64,
    pub end_ms: i64,
    pub first_percent: f64,
    pub last_percent: f64,
    pub max_percent: f64,
    pub tokens: Counted<Usage>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaSeries {
    pub backend: String,
    pub window: String,
    /// The readings inside the span, in time order.
    pub points: Vec<(i64, f64)>,
    pub cycles: Vec<QuotaCycle>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub span: Span,
    pub now_ms: i64,
    pub offset_minutes: i32,
    /// When the log began: None when it has no line.
    pub begins_ms: Option<i64>,
    /// How many lines of the log could not be read.
    pub skipped_lines: usize,
    pub issues: Vec<IssueRow>,
    pub days: Vec<DayRow>,
    pub day_notes: Vec<DayNote>,
    pub waits: Vec<Wait>,
    pub wait_total_ms: i64,
    pub wait_count: usize,
    /// Whether a Codex session was in the report: its waiting is not observable.
    pub codex_present: bool,
    pub quota: Vec<QuotaSeries>,
    /// The sentence that says the records of the repository are another's, when they are: the Issues are not shown.
    pub foreign: Option<String>,
}

/// The tasks of one repository's log.
pub struct Log {
    pub repository: Repository,
    pub runs: Vec<IssueRun>,
}

/// What the report is made from.
pub struct Input<'a> {
    pub span: Span,
    pub now_ms: i64,
    pub offset_minutes: i32,
    pub begins_ms: Option<i64>,
    pub skipped_lines: usize,
    /// The log, in time order.
    pub records: &'a [Record],
    /// The repository the report is about. None: the whole machine.
    pub scope: Option<&'a Repository>,
    /// The tasks logs the Issues are read from.
    pub logs: Vec<Log>,
    /// The tokens a session used in `[from, to)`: the identifier, from, to. None when its record cannot be read.
    pub tokens: &'a dyn Fn(&str, i64, i64) -> Option<Usage>,
}

/// The local date (`YYYY-MM-DD`) of `at_ms`.
pub fn day_label(at_ms: i64, offset_minutes: i32) -> String {
    iso::format_date(at_ms + i64::from(offset_minutes) * 60_000)
}

pub(super) fn overlap(a_start: i64, a_end: i64, b_start: i64, b_end: i64) -> i64 {
    (a_end.min(b_end) - a_start.max(b_start)).max(0)
}

fn state_index(state: State) -> usize {
    State::ALL.iter().position(|known| *known == state).unwrap_or(0)
}

pub fn build(input: &Input) -> Report {
    let lives = lifetimes(input.records, input.now_ms);
    let all = segments(input.records, &lives);
    let mut scoped: Vec<Segment> = match input.scope {
        Some(repository) => repository.parts(&all),
        None => all.clone(),
    };
    let mut issues = issues::issues(input, &all, &lives);
    let codex_present = scoped.iter().any(|segment| {
        segment.agent == "codex" && overlap(segment.start_ms, segment.end_ms, input.span.from_ms, input.span.to_ms) > 0
    });
    let quota = quota::quota(input, &scoped, &lives);
    // The whole machine can hold two clones of one name, which the tables must not show as one.
    if input.scope.is_none() {
        Labels::of(input, &scoped, &issues).apply(input, &mut scoped, &mut issues);
    }
    let (days, day_notes) = days::session_days(input, &scoped, &lives);
    let (waits, wait_total_ms, wait_count) = days::waits(input, &scoped);
    Report {
        span: input.span,
        now_ms: input.now_ms,
        offset_minutes: input.offset_minutes,
        begins_ms: input.begins_ms,
        skipped_lines: input.skipped_lines,
        issues: issues.into_iter().map(|issue| issue.row).collect(),
        days,
        day_notes,
        waits,
        wait_total_ms,
        wait_count,
        codex_present,
        quota,
        foreign: None,
    }
}

/// A report with something in each of the four totals, for the tests of the renderers: made by `build` from a hand-made log of one Claude session (waiting 10 minutes), one Codex session, one accepted Issue, one
/// whose tokens cannot be read, and a quota window of two cycles. The log begins 6 hours into the day, so the first 6 hours are no record.
#[cfg(test)]
pub fn sample() -> Report {
    use crate::events::core::record::{Body, Cause, Lifecycle, QuotaPoint, SessionChange};
    let base = iso::parse("2026-11-10T00:00:00Z").unwrap();
    let h = 3_600_000;
    let min = 60_000;
    let line = |at_ms: i64, body: Body| Record { at_ms, body };
    let session = |at_ms: i64, pid: u32, agent: &str, name: &str, from: Option<State>, to: Option<State>| {
        line(
            at_ms,
            Body::Session(SessionChange {
                agent: agent.into(),
                session: Some(format!("{agent}-{name}")),
                pid,
                clone: Some(format!("repo{pid}")),
                cwd: format!("/w/repo{pid}"),
                role: None,
                from,
                to,
                cause: if from.is_none() { Cause::Baseline } else { Cause::Change },
            }),
        )
    };
    let quota = |at_ms: i64, percent: f64, resets: i64| {
        line(
            at_ms,
            Body::Quota(QuotaPoint {
                backend: "claude".into(),
                window: "5h".into(),
                used_percent: percent,
                resets_at_ms: Some(resets),
            }),
        )
    };
    let records = vec![
        line(base + 6 * h, Body::Watch(Lifecycle::Started)),
        session(base + 6 * h, 2, "claude", "<aaaa>", None, Some(State::Idle)),
        session(base + 6 * h, 3, "codex", "bbbb", None, Some(State::Busy)),
        session(
            base + 8 * h,
            2,
            "claude",
            "<aaaa>",
            Some(State::Idle),
            Some(State::Waiting),
        ),
        session(
            base + 8 * h + 10 * min,
            2,
            "claude",
            "<aaaa>",
            Some(State::Waiting),
            Some(State::Busy),
        ),
        quota(base + 7 * h, 10.0, base + 11 * h),
        quota(base + 9 * h, 40.0, base + 11 * h),
        quota(base + 12 * h, 5.0, base + 16 * h),
        line(base + 20 * h, Body::Watch(Lifecycle::Stopped)),
    ];
    let tokens = |session: &str, _: i64, _: i64| {
        (session == "claude-<aaaa>").then_some(Usage {
            input: 1_200,
            output: 3_400,
            cache_read: 50_000,
            cache_write: 700,
        })
    };
    let ok = IssueRun {
        issue: "656".into(),
        clone: "repo2".into(),
        worker: 2,
        assigned_ms: base + 7 * h,
        reported_ms: Some(base + 9 * h),
        accepted_ms: Some(base + 10 * h),
        withdrawn_ms: None,
        rejections: 1,
    };
    let unreadable = IssueRun {
        issue: "657".into(),
        clone: "repo3".into(),
        worker: 3,
        assigned_ms: base + 7 * h,
        reported_ms: None,
        accepted_ms: None,
        withdrawn_ms: None,
        rejections: 0,
    };
    let mut made = Input {
        span: Span {
            from_ms: base,
            to_ms: base + 24 * h,
        },
        now_ms: base + 24 * h,
        offset_minutes: 0,
        begins_ms: Some(base + 6 * h),
        skipped_lines: 0,
        records: &records,
        scope: None,
        logs: vec![log(vec![ok, unreadable])],
        tokens: &tokens,
    };
    made.skipped_lines = 2;
    build(&made)
}

/// A log of the repository whose clones are under `/w`, for the tests.
#[cfg(test)]
fn log(runs: Vec<IssueRun>) -> Log {
    Log {
        repository: Repository {
            clones: ["repo", "repo2", "repo3"]
                .map(|name| format!("/w/{name}").into())
                .to_vec(),
            ..Repository::default()
        },
        runs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::core::record::{Body, Cause, Lifecycle, QuotaPoint, SessionChange};

    const H: i64 = 3_600_000;
    const MIN: i64 = 60_000;

    /// 2026-11-10T00:00:00Z.
    fn day0() -> i64 {
        iso::parse("2026-11-10T00:00:00Z").unwrap()
    }

    fn rec(at_ms: i64, body: Body) -> Record {
        Record { at_ms, body }
    }

    fn change(at_ms: i64, pid: u32, agent: &str, clone: &str, from: Option<State>, to: Option<State>) -> Record {
        rec(
            at_ms,
            Body::Session(SessionChange {
                agent: agent.into(),
                session: Some(format!("{agent}-{pid}")),
                pid,
                clone: Some(clone.into()),
                cwd: format!("/w/{clone}"),
                role: None,
                from,
                to,
                cause: if from.is_none() { Cause::Baseline } else { Cause::Change },
            }),
        )
    }

    fn start(at_ms: i64) -> Record {
        rec(at_ms, Body::Watch(Lifecycle::Started))
    }

    fn stop(at_ms: i64) -> Record {
        rec(at_ms, Body::Watch(Lifecycle::Stopped))
    }

    fn no_tokens(_: &str, _: i64, _: i64) -> Option<Usage> {
        None
    }

    fn input<'a>(
        records: &'a [Record],
        span: Span,
        scope: Option<&'a Repository>,
        tokens: &'a dyn Fn(&str, i64, i64) -> Option<Usage>,
    ) -> Input<'a> {
        Input {
            span,
            now_ms: span.to_ms,
            offset_minutes: 0,
            begins_ms: records.first().map(|record| record.at_ms),
            skipped_lines: 0,
            records,
            scope,
            logs: Vec::new(),
            tokens,
        }
    }

    fn whole_day() -> Span {
        Span {
            from_ms: day0(),
            to_ms: day0() + 24 * H,
        }
    }

    #[test]
    fn the_hours_of_each_state_are_added_up_per_session_and_day_and_split_at_local_midnight() {
        // At UTC+9 the local day 2026-11-10 starts at 15:00 UTC the day before. A session busy from 20:00 UTC (05:00 local) to 22:00 UTC on 11-09 is on the local day 11-10, and its idle after that carries into 11-10 local too.
        let t0 = day0() - 4 * H;
        let records = [
            start(t0),
            change(t0, 1, "claude", "repo2", None, Some(State::Busy)),
            change(t0 + 2 * H, 1, "claude", "repo2", Some(State::Busy), Some(State::Idle)),
            stop(t0 + 3 * H),
        ];
        let span = Span {
            from_ms: day0() - 9 * H,
            to_ms: day0() + 15 * H,
        };
        let mut made = input(&records, span, None, &no_tokens);
        made.offset_minutes = 540;
        let report = build(&made);
        assert_eq!(report.days.len(), 1);
        let row = &report.days[0];
        assert_eq!((row.day.as_str(), row.session.as_str()), ("2026-11-10", "claude-1"));
        assert_eq!(row.ms[state_index(State::Busy)], 2 * H);
        assert_eq!(row.ms[state_index(State::Idle)], H);
        assert_eq!(row.ms[state_index(State::Waiting)], 0);
    }

    #[test]
    fn time_before_the_log_began_is_no_record_and_time_without_a_writer_is_not_observed_and_neither_is_idle() {
        // The log begins at 06:00 and the writer is there until 08:00, then nobody until 20:00, when it comes back and stays to 22:00 and stops.
        let base = day0();
        let records = [
            start(base + 6 * H),
            change(base + 6 * H, 1, "claude", "repo2", None, Some(State::Idle)),
            stop(base + 8 * H),
            start(base + 20 * H),
            change(base + 20 * H, 1, "claude", "repo2", None, Some(State::Idle)),
            stop(base + 22 * H),
        ];
        let report = build(&input(&records, whole_day(), None, &no_tokens));
        let note = &report.day_notes[0];
        assert_eq!(note.no_record_ms, 6 * H);
        // 08:00–20:00 and 22:00–24:00.
        assert_eq!(note.unobserved_ms, 14 * H);
        // Idle is only the 2 + 2 hours seen.
        assert_eq!(report.days[0].ms[state_index(State::Idle)], 4 * H);
    }

    #[test]
    fn a_span_wholly_before_the_log_is_all_no_record() {
        let records = [start(day0() + 30 * H)];
        let report = build(&input(&records, whole_day(), None, &no_tokens));
        assert_eq!(report.day_notes[0].no_record_ms, 24 * H);
        assert_eq!(report.day_notes[0].unobserved_ms, 0);
        assert!(report.days.is_empty());
    }

    #[test]
    fn the_waits_are_totalled_and_listed_longest_first_and_a_codex_session_is_flagged_because_its_waiting_cannot_be_seen()
     {
        let base = day0();
        let records = [
            start(base),
            change(base, 1, "claude", "repo2", None, Some(State::Idle)),
            change(base + H, 1, "claude", "repo2", Some(State::Idle), Some(State::Waiting)),
            change(
                base + H + 10 * MIN,
                1,
                "claude",
                "repo2",
                Some(State::Waiting),
                Some(State::Busy),
            ),
            change(
                base + 2 * H,
                1,
                "claude",
                "repo2",
                Some(State::Busy),
                Some(State::Waiting),
            ),
            change(
                base + 2 * H + 45 * MIN,
                1,
                "claude",
                "repo2",
                Some(State::Waiting),
                Some(State::Idle),
            ),
            change(base, 2, "codex", "repo3", None, Some(State::Idle)),
            stop(base + 5 * H),
        ];
        let report = build(&input(&records, whole_day(), None, &no_tokens));
        assert_eq!(report.wait_total_ms, 55 * MIN);
        assert_eq!(report.wait_count, 2);
        assert_eq!(
            report.waits.iter().map(|wait| wait.ms).collect::<Vec<_>>(),
            [45 * MIN, 10 * MIN]
        );
        assert_eq!(report.waits[0].start_ms, base + 2 * H);
        assert_eq!(report.waits[0].session, "claude-1");
        assert!(report.codex_present);
    }

    #[test]
    fn a_report_about_some_clones_leaves_the_sessions_of_the_others_out() {
        let base = day0();
        let records = [
            start(base),
            change(base, 1, "claude", "repo2", None, Some(State::Busy)),
            change(base, 2, "claude", "repo3", None, Some(State::Busy)),
            stop(base + H),
        ];
        let scope = Repository {
            clones: vec!["/w/repo2".into()],
            ..Repository::default()
        };
        let report = build(&input(&records, whole_day(), Some(&scope), &no_tokens));
        assert_eq!(
            report.days.iter().map(|row| row.session.as_str()).collect::<Vec<_>>(),
            ["claude-1"]
        );
        let everything = build(&input(&records, whole_day(), None, &no_tokens));
        assert_eq!(everything.days.len(), 2);
    }

    fn run(issue: &str, assigned: i64, reported: Option<i64>, accepted: Option<i64>, rejections: u32) -> IssueRun {
        IssueRun {
            issue: issue.into(),
            clone: "repo2".into(),
            worker: 2,
            assigned_ms: assigned,
            reported_ms: reported,
            accepted_ms: accepted,
            withdrawn_ms: None,
            rejections,
        }
    }

    #[test]
    fn an_issue_has_its_total_its_review_time_its_rejections_and_the_tokens_of_the_sessions_of_its_clone() {
        let base = day0();
        let records = [
            start(base),
            change(base, 1, "claude", "repo2", None, Some(State::Busy)),
            stop(base + 6 * H),
        ];
        let tokens = |session: &str, from: i64, to: i64| {
            assert_eq!(session, "claude-1");
            assert_eq!((from, to), (base + H, base + 4 * H));
            Some(Usage {
                input: 10,
                output: 20,
                cache_read: 30,
                cache_write: 40,
            })
        };
        let mut made = input(&records, whole_day(), None, &tokens);
        made.logs = vec![log(vec![run(
            "656",
            base + H,
            Some(base + 3 * H),
            Some(base + 4 * H),
            2,
        )])];
        let report = build(&made);
        let row = &report.issues[0];
        assert_eq!(row.stage, Stage::Accepted);
        assert_eq!((row.total_ms, row.review_ms), (Some(3 * H), Some(H)));
        assert_eq!(row.run.rejections, 2);
        assert_eq!(
            row.tokens
                .clone_known()
                .map(|usage| usage.input + usage.output + usage.cache_read + usage.cache_write),
            Some(100)
        );
    }

    impl Counted<Usage> {
        fn clone_known(&self) -> Option<Usage> {
            match self {
                Counted::Known(usage) => Some(*usage),
                _ => None,
            }
        }
    }

    #[test]
    fn tokens_are_unreadable_when_a_transcript_cannot_be_read_and_no_record_before_the_log_began_and_never_zero_for_either()
     {
        let base = day0();
        let records = [
            start(base + 2 * H),
            change(base + 2 * H, 1, "claude", "repo2", None, Some(State::Busy)),
            stop(base + 6 * H),
        ];
        let mut made = input(&records, whole_day(), None, &no_tokens);
        made.logs = vec![log(vec![
            run("1", base + 3 * H, None, Some(base + 4 * H), 0),
            run("2", base + H, None, Some(base + H + 30 * MIN), 0),
        ])];
        let report = build(&made);
        assert_eq!(report.issues[0].run.issue, "2");
        assert_eq!(report.issues[0].tokens, Counted::NoRecord);
        assert_eq!(report.issues[1].tokens, Counted::Unreadable);
    }

    #[test]
    fn an_issue_not_yet_accepted_has_no_total_and_is_in_the_stage_the_log_left_it() {
        let base = day0();
        let records = [start(base)];
        let mut made = input(&records, whole_day(), None, &no_tokens);
        made.logs = vec![log(vec![
            run("1", base + H, Some(base + 2 * H), None, 0),
            run("2", base + H, None, None, 0),
        ])];
        let report = build(&made);
        assert_eq!(
            report.issues.iter().map(|row| row.stage).collect::<Vec<_>>(),
            [Stage::Reported, Stage::Working]
        );
        assert!(report.issues.iter().all(|row| row.total_ms.is_none()));
    }

    #[test]
    fn a_quota_window_is_a_series_of_cycles_by_reset_time_with_the_tokens_of_the_same_backend() {
        let base = day0();
        let resets = base + 5 * H;
        let point = |at: i64, percent: f64, resets_at: i64| {
            rec(
                at,
                Body::Quota(QuotaPoint {
                    backend: "claude".into(),
                    window: "5h".into(),
                    used_percent: percent,
                    resets_at_ms: Some(resets_at),
                }),
            )
        };
        let records = [
            start(base),
            change(base, 1, "claude", "repo2", None, Some(State::Busy)),
            change(base, 2, "codex", "repo3", None, Some(State::Busy)),
            point(base + H, 10.0, resets),
            point(base + 2 * H, 30.0, resets),
            point(base + 3 * H, 25.0, resets),
            point(base + 6 * H, 5.0, resets + 5 * H),
            stop(base + 12 * H),
        ];
        let tokens = |session: &str, _from: i64, _to: i64| {
            assert_eq!(session, "claude-1", "only the sessions of the backend are asked");
            Some(Usage {
                output: 7,
                ..Usage::default()
            })
        };
        let report = build(&input(&records, whole_day(), None, &tokens));
        assert_eq!(report.quota.len(), 1);
        let series = &report.quota[0];
        assert_eq!((series.backend.as_str(), series.window.as_str()), ("claude", "5h"));
        assert_eq!(series.points.len(), 4);
        assert_eq!(series.cycles.len(), 2);
        let first = &series.cycles[0];
        assert_eq!(
            (first.first_percent, first.last_percent, first.max_percent),
            (10.0, 25.0, 30.0)
        );
        assert_eq!(
            first.tokens,
            Counted::Known(Usage {
                output: 7,
                ..Usage::default()
            })
        );
    }

    #[test]
    fn readings_whose_reset_time_only_drifts_by_seconds_are_one_cycle() {
        let base = day0();
        let reset = base + 5 * H;
        let point = |at: i64, percent: f64, resets_at: i64| {
            rec(
                at,
                Body::Quota(QuotaPoint {
                    backend: "codex".into(),
                    window: "5h".into(),
                    used_percent: percent,
                    resets_at_ms: Some(resets_at),
                }),
            )
        };
        let records = [
            start(base),
            point(base + H, 10.0, reset),
            point(base + 2 * H, 12.0, reset + 3_000),
            point(base + 3 * H, 13.0, reset - 4_000),
            point(base + 6 * H, 1.0, reset + 5 * H),
            stop(base + 12 * H),
        ];
        let report = build(&input(&records, whole_day(), None, &no_tokens));
        // Failing example: three cycles, as the readings of the first window would be if every drift were a new cycle.
        assert_eq!(report.quota[0].cycles.len(), 2);
        assert_eq!(report.quota[0].cycles[0].last_percent, 13.0);
    }
}
