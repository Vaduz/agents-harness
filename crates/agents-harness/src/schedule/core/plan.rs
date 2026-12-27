//! What is due now: from the requests the settings write and the state the log folds to, the actions the watch takes (→ docs/decisions/schedule.md#逃した回は最新の-1-回だけを届け古い回は取り戻さない).
//!
//! A pure function of the requests, the state, the instant and the zone. A request whose definition the owner has not approved is only said once to wait. For an approved one, the rounds that fell after the approval and after
//! the newest round already handled are the candidates; the newest of them is delivered when it is not older than `late_hours` (with how many before it were passed over), and otherwise only recorded as missed.
//! Every round up to it is then handled, so the older ones are never made up one by one. Whether the Organizer's session is there, and whether the last message is still unread, are the executor's to read (`watch::cli::schedule_delivery`).

use std::collections::BTreeMap;

use super::record::Why;
use super::slots::{Slot, due};
use super::spec::{Settings, hash};
use super::state::ItemState;
use super::text::ON_TIME_MINUTES;
use super::zone::Zone;

/// One thing the watch does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Say that a definition waits for the owner's approval.
    Unapproved { name: String, hash: String },
    /// Deliver the round `slot`; `skipped` rounds before it are passed over.
    Deliver {
        name: String,
        hash: String,
        slot: Slot,
        skipped: u32,
        late_seconds: i64,
    },
    /// Do not deliver: record `count` rounds, the newest `slot`, as missed.
    Miss {
        name: String,
        hash: String,
        slot: Slot,
        count: u32,
        why: Why,
    },
}

/// The actions for every request, in the order the settings list them.
pub fn plan(settings: &Settings, states: &BTreeMap<String, ItemState>, now: i64, zone: &dyn Zone) -> Vec<Action> {
    let empty = ItemState::default();
    let mut actions = Vec::new();
    for item in &settings.items {
        let state = states.get(&item.name).unwrap_or(&empty);
        let hash = hash(item);
        let Some(approved_at) = state.approved.get(&hash).copied() else {
            if !state.seen.contains(&hash) {
                actions.push(Action::Unapproved {
                    name: item.name.clone(),
                    hash,
                });
            }
            continue;
        };
        let after = state.through.map_or(approved_at, |through| through.max(approved_at));
        let mut rounds = due(item, zone, now, after);
        let Some(newest) = rounds.pop() else {
            continue;
        };
        let count = rounds.len() as u32 + 1;
        let late_seconds = now - newest.epoch;
        let allowed = i64::from(settings.late_hours) * 3600;
        if late_seconds > allowed.max(ON_TIME_MINUTES * 60) {
            actions.push(Action::Miss {
                name: item.name.clone(),
                hash,
                slot: newest,
                count,
                why: Why::TooLate,
            });
        } else {
            actions.push(Action::Deliver {
                name: item.name.clone(),
                hash,
                slot: newest,
                skipped: count - 1,
                late_seconds,
            });
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::core::record::Line;
    use crate::schedule::core::spec::{Item, When};
    use crate::schedule::core::state::fold;
    use crate::schedule::core::zone::Fake;

    const HOUR: i64 = 3600;
    // 2026-11-11 00:00:00 UTC (a Wednesday), which is 09:00 in the zone +9 used here.
    const DAY0: i64 = 1_794_355_200;

    fn daily(hour: u32, message: &str) -> Item {
        Item {
            name: "daily".into(),
            when: When::At {
                minute: hour * 60,
                days: 0b0111_1111,
            },
            message: message.into(),
        }
    }

    fn settings(items: Vec<Item>, late_hours: u32) -> Settings {
        Settings {
            items,
            late_hours,
            problems: Vec::new(),
        }
    }

    fn iso(epoch: i64) -> String {
        crate::iso::format(epoch * 1000)
    }

    fn approved(item: &Item, at: i64) -> Line {
        Line::Approved {
            at: iso(at),
            name: item.name.clone(),
            hash: hash(item),
        }
    }

    /// What the executor writes for an action, so that the next plan sees it.
    fn written(action: &Action, now: i64) -> Line {
        match action {
            Action::Unapproved { name, hash } => Line::UnapprovedSeen {
                at: iso(now),
                name: name.clone(),
                hash: hash.clone(),
            },
            Action::Deliver {
                name,
                hash,
                slot,
                skipped,
                late_seconds,
            } => Line::Delivering {
                at: iso(now),
                name: name.clone(),
                hash: hash.clone(),
                slot: slot.label.clone(),
                slot_epoch: slot.epoch,
                late_seconds: *late_seconds,
                skipped: *skipped,
            },
            Action::Miss {
                name,
                hash,
                slot,
                count,
                why,
            } => Line::Missed {
                at: iso(now),
                name: name.clone(),
                hash: hash.clone(),
                slot: slot.label.clone(),
                slot_epoch: slot.epoch,
                count: *count,
                why: *why,
            },
        }
    }

    fn run(settings: &Settings, lines: &[Line], now: i64) -> Vec<Action> {
        plan(settings, &fold(lines), now, &Fake::fixed(9 * HOUR))
    }

    #[test]
    fn a_round_that_has_come_is_delivered_and_one_that_has_not_is_not() {
        let item = daily(9, "点検する");
        let set = settings(vec![item.clone()], 12);
        let lines = vec![approved(&item, DAY0 - 2 * HOUR)];
        // Failing: 09:00 in the zone has not come one second before. Passing: at the time, and the round carries no lateness.
        assert!(run(&set, &lines, DAY0 - 1).is_empty());
        let now = run(&set, &lines, DAY0 + 20);
        assert!(
            matches!(&now[..], [Action::Deliver { slot, skipped: 0, late_seconds: 20, .. }] if slot.label == "2026-11-11T09:00")
        );
    }

    #[test]
    fn nothing_before_the_approval_is_due_and_nothing_is_due_without_one() {
        let item = daily(9, "x");
        let set = settings(vec![item.clone()], 12);
        // Approved at 10:00 for the round of 09:00 that same day: it is not delivered; the next day's is. Failing: delivered at once as a late round.
        let lines = vec![approved(&item, DAY0 + HOUR)];
        assert!(run(&set, &lines, DAY0 + 2 * HOUR).is_empty());
        assert_eq!(run(&set, &lines, DAY0 + 86_400 + 5).len(), 1);
        // Not approved: only the notice, once. After it is written, nothing. A definition that changed is a new one to approve, whatever the old one was.
        let none = run(&set, &[], DAY0 + 5);
        assert!(matches!(&none[..], [Action::Unapproved { .. }]));
        let seen = vec![written(&none[0], DAY0 + 5)];
        assert!(run(&set, &seen, DAY0 + 9).is_empty());
        let old = daily(9, "old text");
        let lines = vec![
            approved(&old, DAY0 - 2 * HOUR),
            written(
                &Action::Unapproved {
                    name: "daily".into(),
                    hash: hash(&old),
                },
                DAY0,
            ),
        ];
        let changed = run(&set, &lines, DAY0 + 20);
        assert!(matches!(&changed[..], [Action::Unapproved { hash: h, .. }] if *h == hash(&item)));
    }

    #[test]
    fn missed_rounds_are_passed_over_once_and_only_the_newest_is_delivered_when_it_is_not_too_old() {
        let item = daily(9, "x");
        let set = settings(vec![item.clone()], 12);
        // Approved four days before; the watch was not running. Now 11:00 on the 11th: the newest round (09:00) is 2 h late and delivered, passing over three before it. Failing: one delivery per missed round.
        let lines = vec![approved(&item, DAY0 - 4 * 86_400 + HOUR)];
        let now = DAY0 + 2 * HOUR;
        let first = run(&set, &lines, now);
        assert!(matches!(
            &first[..],
            [Action::Deliver {
                skipped: 3,
                late_seconds: 7200,
                ..
            }]
        ));
        // After it is taken, nothing is due again, and a clock put back before the round does not make it due again.
        let mut taken = lines.clone();
        taken.push(written(&first[0], now));
        assert!(run(&set, &taken, now + 60).is_empty());
        assert!(run(&set, &taken, DAY0 - 3 * HOUR).is_empty());
    }

    #[test]
    fn a_round_older_than_late_hours_is_only_recorded_and_zero_allows_only_the_round_on_time() {
        let item = daily(9, "x");
        let lines = vec![approved(&item, DAY0 - 3 * 86_400)];
        // 14 h after the newest round (09:00 on the 11th is DAY0; now is 23:00): 12 h is the limit. Failing: delivered. Passing: a miss that counts every round passed over, which a second plan does not repeat.
        let set = settings(vec![item.clone()], 12);
        let now = DAY0 + 14 * HOUR;
        let miss = run(&set, &lines, now);
        assert!(matches!(
            &miss[..],
            [Action::Miss {
                count: 3,
                why: Why::TooLate,
                ..
            }]
        ));
        let mut after = lines.clone();
        after.push(written(&miss[0], now));
        assert!(run(&set, &after, now + 60).is_empty());
        // With 0, a round 2 h late is a miss and one 30 s late is delivered.
        let strict = settings(vec![item.clone()], 0);
        let two_late = vec![approved(&item, DAY0 - HOUR)];
        assert!(matches!(
            &run(&strict, &two_late, DAY0 + 2 * HOUR)[..],
            [Action::Miss { .. }]
        ));
        assert!(matches!(
            &run(&strict, &two_late, DAY0 + 30)[..],
            [Action::Deliver { .. }]
        ));
    }

    #[test]
    fn requests_are_independent_and_no_request_does_nothing() {
        let (a, mut b) = (daily(9, "a"), daily(9, "b"));
        b.name = "other".into();
        let lines = vec![approved(&a, DAY0 - HOUR)];
        let set = settings(vec![a, b], 12);
        // One approved and due, one not approved: a delivery for the first and a notice for the second, in the order written.
        let actions = run(&set, &lines, DAY0 + 10);
        assert!(
            matches!(&actions[..], [Action::Deliver { name: first, .. }, Action::Unapproved { name: second, .. }] if first == "daily" && second == "other")
        );
        assert!(run(&settings(Vec::new(), 12), &lines, DAY0 + 10).is_empty());
    }
}
