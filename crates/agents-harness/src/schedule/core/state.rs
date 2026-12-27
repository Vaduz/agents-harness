//! What the schedule log says now, folded from its lines: per request, which definitions are approved and since when, how far its rounds have been handled, and what was last sent (→ docs/decisions/schedule.md#記録は追記だけの-1-つのファイルで承認と配信の両方を持つ).

use std::collections::{BTreeMap, BTreeSet};

use super::record::{Line, Why};
use crate::iso;

/// The message of a request that was written last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentRound {
    pub at: String,
    pub slot: String,
    pub message: String,
    pub to: String,
}

/// What the log says about one request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemState {
    /// The approved definitions (hash → the instant of the first approval, epoch seconds). The rounds of a definition start to count at that instant.
    pub approved: BTreeMap<String, i64>,
    /// The definitions the watch already said wait for approval.
    pub seen: BTreeSet<String>,
    /// The instant of the newest round that was taken or missed. Every round up to it is handled.
    pub through: Option<i64>,
    pub sent: Option<SentRound>,
    /// The newest failure (the round, and why).
    pub failed: Option<(String, String)>,
    /// The newest miss (the round, how many rounds, and why).
    pub missed: Option<(String, u32, Why)>,
}

fn epoch_of_at(at: &str) -> Option<i64> {
    iso::parse(at).map(|ms| ms.div_euclid(1000))
}

/// The state of every request the log names, from lines oldest first.
pub fn fold(lines: &[Line]) -> BTreeMap<String, ItemState> {
    let mut states: BTreeMap<String, ItemState> = BTreeMap::new();
    fold_into(&mut states, lines);
    states
}

/// Applies `lines` (oldest first, after the ones already applied) to `states`: `fold` of a log is `fold_into` of its parts in order.
pub fn fold_into(states: &mut BTreeMap<String, ItemState>, lines: &[Line]) {
    for line in lines {
        match line {
            Line::Approved { at, name, hash } => {
                if let Some(epoch) = epoch_of_at(at) {
                    states
                        .entry(name.clone())
                        .or_default()
                        .approved
                        .entry(hash.clone())
                        .or_insert(epoch);
                }
            }
            Line::UnapprovedSeen { name, hash, .. } => {
                states.entry(name.clone()).or_default().seen.insert(hash.clone());
            }
            Line::Delivering { name, slot_epoch, .. } | Line::Missed { name, slot_epoch, .. } => {
                let state = states.entry(name.clone()).or_default();
                state.through = Some(state.through.map_or(*slot_epoch, |through| through.max(*slot_epoch)));
                if let Line::Missed { slot, count, why, .. } = line {
                    state.missed = Some((slot.clone(), *count, *why));
                }
            }
            Line::Sent {
                at,
                name,
                slot,
                message,
                to,
            } => {
                states.entry(name.clone()).or_default().sent = Some(SentRound {
                    at: at.clone(),
                    slot: slot.clone(),
                    message: message.clone(),
                    to: to.clone(),
                });
            }
            Line::Failed { name, slot, reason, .. } => {
                states.entry(name.clone()).or_default().failed = Some((slot.clone(), reason.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "2026-11-11T00:00:00.000Z";

    fn line_approved(name: &str, hash: &str, at: &str) -> Line {
        Line::Approved {
            at: at.into(),
            name: name.into(),
            hash: hash.into(),
        }
    }

    #[test]
    fn approvals_are_kept_per_definition_from_the_first_time_and_handled_rounds_only_move_forward() {
        let lines = vec![
            line_approved("a", "h1", AT),
            line_approved("a", "h1", "2026-11-12T00:00:00.000Z"),
            line_approved("a", "h2", "2026-11-13T00:00:00.000Z"),
            Line::Delivering {
                at: AT.into(),
                name: "a".into(),
                hash: "h1".into(),
                slot: "s2".into(),
                slot_epoch: 200,
                late_seconds: 0,
                skipped: 0,
            },
            // A clock put back writes an earlier round after a later one. Passing: through stays at 200.
            Line::Missed {
                at: AT.into(),
                name: "a".into(),
                hash: "h1".into(),
                slot: "s1".into(),
                slot_epoch: 100,
                count: 1,
                why: Why::TooLate,
            },
            Line::UnapprovedSeen {
                at: AT.into(),
                name: "b".into(),
                hash: "h9".into(),
            },
        ];
        let states = fold(&lines);
        let a = &states["a"];
        assert_eq!(a.approved["h1"], 1_794_355_200);
        assert_eq!(a.approved["h2"], 1_794_355_200 + 2 * 86_400);
        assert_eq!(a.through, Some(200));
        assert_eq!(a.missed, Some(("s1".into(), 1, Why::TooLate)));
        assert!(states["b"].approved.is_empty() && states["b"].seen.contains("h9"));
        assert!(!states.contains_key("c"));
    }
}
