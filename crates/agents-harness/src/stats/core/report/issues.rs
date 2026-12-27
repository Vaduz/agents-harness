//! The Issues: from the tasks log and the sessions of the clone, the time each took and the tokens used meanwhile. Pure.

use std::collections::BTreeSet;

use super::{Input, IssueRow, Stage, in_scope, overlap};
use crate::events::core::timeline::{Lifetime, Segment};
use crate::stats::core::tokens::{Counted, Usage};

/// The tokens the sessions found in `segments` used in `[from, to)`: the sum when every session can be read, otherwise unreadable. Before the log began there is no record.
pub(super) fn tokens_of(input: &Input, found: &[&Segment], from: i64, to: i64, lives: &[Lifetime]) -> Counted<Usage> {
    if input.begins_ms.is_none_or(|begins| from < begins) {
        return Counted::NoRecord;
    }
    let sessions: BTreeSet<&str> = found.iter().filter_map(|segment| segment.session.as_deref()).collect();
    if found.iter().any(|segment| segment.session.is_none()) {
        return Counted::Unreadable;
    }
    if sessions.is_empty() {
        // No session was seen. When the whole stretch was observed that is a real zero; otherwise something may have happened in the time nobody looked.
        let observed: i64 = lives
            .iter()
            .map(|life| overlap(life.start_ms, life.end_ms, from, to))
            .sum();
        return if observed >= to - from {
            Counted::Known(Usage::default())
        } else {
            Counted::Unreadable
        };
    }
    let mut sum = Usage::default();
    for session in sessions {
        match (input.tokens)(session, from, to) {
            Some(usage) => sum = sum.plus(usage),
            None => return Counted::Unreadable,
        }
    }
    Counted::Known(sum)
}

pub(super) fn issues(input: &Input, all: &[Segment], lives: &[Lifetime]) -> Vec<IssueRow> {
    let mut rows: Vec<IssueRow> = input
        .runs
        .iter()
        .filter(|run| in_scope(input.scope, Some(run.clone.as_str())))
        .filter(|run| {
            let end = run.accepted_ms.or(run.withdrawn_ms).unwrap_or(i64::MAX);
            run.assigned_ms < input.span.to_ms && end >= input.span.from_ms
        })
        .map(|run| {
            let end = run.accepted_ms.or(run.withdrawn_ms).unwrap_or(input.now_ms);
            let here: Vec<&Segment> = all
                .iter()
                .filter(|segment| segment.clone.as_deref() == Some(run.clone.as_str()))
                .filter(|segment| overlap(segment.start_ms, segment.end_ms, run.assigned_ms, end) > 0)
                .collect();
            IssueRow {
                run: run.clone(),
                stage: match (run.accepted_ms, run.withdrawn_ms, run.reported_ms) {
                    (Some(_), _, _) => Stage::Accepted,
                    (None, Some(_), _) => Stage::Withdrawn,
                    (None, None, Some(_)) => Stage::Reported,
                    _ => Stage::Working,
                },
                total_ms: run.accepted_ms.map(|accepted| accepted - run.assigned_ms),
                review_ms: run
                    .accepted_ms
                    .zip(run.reported_ms)
                    .map(|(accepted, reported)| accepted - reported),
                tokens: tokens_of(input, &here, run.assigned_ms, end, lives),
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        a.run
            .assigned_ms
            .cmp(&b.run.assigned_ms)
            .then(a.run.issue.cmp(&b.run.issue))
    });
    rows
}
