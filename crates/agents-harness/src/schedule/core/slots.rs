//! The rounds of a request: the instants it falls on, and the label a round is told by (→ docs/decisions/schedule.md#回は地方時の時計の時刻で決め夏時間の隙間とだぶりは決めた形で扱う).
//!
//! A round is a wall clock time of a local day (`2026-11-11T09:00`), so it is the same round whenever the log is read, and a clock put back cannot make an earlier round fall again: what the log has handled is
//! compared by the instant of the round, never by the time it was handled.

use super::spec::{Item, When};
use super::zone::{Zone, epoch_of, wall_of};
use crate::iso::civil_from_days;

/// How many local days a search looks back or forward: a request that falls on one weekday only falls again within seven days, and one more day covers the day of the search itself and a change of the offset.
const SPAN_DAYS: i64 = 8;

/// One round: the instant, and its label (the local wall clock time to the minute).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub epoch: i64,
    pub label: String,
}

/// The minutes of a day at which `when` falls, on the day whose weekday is `weekday` (0 is Monday).
fn minutes_on(when: &When, weekday: usize) -> Vec<u32> {
    match when {
        When::At { minute, days } => {
            if days & (1 << weekday) != 0 {
                vec![*minute]
            } else {
                Vec::new()
            }
        }
        When::Every { hours } => (0..24).step_by(*hours as usize).map(|hour| hour * 60).collect(),
    }
}

fn label_of(day: i64, minute: u32) -> String {
    let (year, month, date) = civil_from_days(day);
    format!("{year:04}-{month:02}-{date:02}T{:02}:{:02}", minute / 60, minute % 60)
}

/// The rounds of `item` on the local days from `from_day` to `to_day`, oldest first.
fn between(item: &Item, zone: &dyn Zone, from_day: i64, to_day: i64) -> Vec<Slot> {
    let mut found = Vec::new();
    for day in from_day..=to_day {
        let weekday = (day + 3).rem_euclid(7) as usize;
        for minute in minutes_on(&item.when, weekday) {
            let wall = day * 86_400 + i64::from(minute) * 60;
            found.push(Slot {
                epoch: epoch_of(zone, wall),
                label: label_of(day, minute),
            });
        }
    }
    found.sort_by_key(|slot| slot.epoch);
    found
}

/// The rounds that have fallen by `now` (an epoch second) and are later than `after`, oldest first. `after` is the instant of the newest round the log has handled, or the instant the request was approved.
pub fn due(item: &Item, zone: &dyn Zone, now: i64, after: i64) -> Vec<Slot> {
    let today = wall_of(zone, now).div_euclid(86_400);
    between(item, zone, today - SPAN_DAYS, today)
        .into_iter()
        .filter(|slot| slot.epoch > after && slot.epoch <= now)
        .collect()
}

/// The first round after `now`, if one falls within the days searched.
pub fn next(item: &Item, zone: &dyn Zone, now: i64) -> Option<Slot> {
    let today = wall_of(zone, now).div_euclid(86_400);
    between(item, zone, today, today + SPAN_DAYS)
        .into_iter()
        .find(|slot| slot.epoch > now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::core::zone::Fake;

    const HOUR: i64 = 3600;
    // 2026-11-11 00:00:00 UTC; a Wednesday.
    const DAY0: i64 = 1_794_355_200;

    fn at(minute: u32, days: u8) -> Item {
        Item {
            name: "a".into(),
            when: When::At { minute, days },
            message: "m".into(),
        }
    }

    fn labels(slots: &[Slot]) -> Vec<&str> {
        slots.iter().map(|slot| slot.label.as_str()).collect()
    }

    #[test]
    fn a_daily_round_is_due_once_its_time_has_come_and_not_before() {
        let tokyo = Fake::fixed(9 * HOUR);
        let item = at(9 * 60, 0b0111_1111);
        // The wall clock in Tokyo is 09:00 when it is 00:00 UTC. Failing: one second before. Passing: at the time, and later the same day.
        let before = due(&item, &tokyo, DAY0 - 1, DAY0 - 3 * 86_400);
        assert_eq!(labels(&before).last(), Some(&"2026-11-10T09:00"));
        let exact = due(&item, &tokyo, DAY0, DAY0 - 1);
        assert_eq!(labels(&exact), ["2026-11-11T09:00"]);
        let later = due(&item, &tokyo, DAY0 + 5 * HOUR, DAY0 - 1);
        assert_eq!(labels(&later), ["2026-11-11T09:00"]);
        assert!(due(&item, &tokyo, DAY0 - 1, DAY0 - 1 - 1000).is_empty());
    }

    #[test]
    fn a_round_at_or_before_what_was_handled_is_not_due_again_and_the_days_filter() {
        let tokyo = Fake::fixed(9 * HOUR);
        let item = at(9 * 60, 0b0111_1111);
        // After the round of the 11th was handled, the next one is the 12th's. Failing: the 11th again.
        assert!(due(&item, &tokyo, DAY0 + 10 * HOUR, DAY0).is_empty());
        assert_eq!(
            labels(&due(&item, &tokyo, DAY0 + 86_400 + HOUR, DAY0)),
            ["2026-11-12T09:00"]
        );
        // Only Mondays (bit 0) and Wednesdays (bit 2): the 11th is a Wednesday and the 12th is not.
        let days = at(9 * 60, 0b0000_0101);
        let found = due(&days, &tokyo, DAY0 + 3 * 86_400, DAY0 - 1);
        assert_eq!(labels(&found), ["2026-11-11T09:00"]);
    }

    #[test]
    fn every_n_hours_counts_from_the_local_midnight_and_next_is_the_following_round() {
        let tokyo = Fake::fixed(9 * HOUR);
        let item = Item {
            name: "a".into(),
            when: When::Every { hours: 6 },
            message: "m".into(),
        };
        // 00:00 UTC is 09:00 in Tokyo, so the rounds are at 06:00, 12:00, 18:00 and 00:00 there; the newest by then is 06:00 of the 11th.
        let found = due(&item, &tokyo, DAY0, DAY0 - 8 * HOUR);
        assert_eq!(labels(&found), ["2026-11-11T06:00"]);
        let next = next(&item, &tokyo, DAY0).unwrap();
        assert_eq!(next.label, "2026-11-11T12:00");
        assert_eq!(next.epoch, DAY0 + 3 * HOUR);
    }

    #[test]
    fn a_round_in_the_gap_moves_forward_and_one_in_the_overlap_falls_once() {
        // Spring forward at epoch DAY0 (0 to +1 h): the round at wall 00:30 of the 11th (DAY0 + 1800) does not exist, so it falls where the clock reaches 01:30. Failing: it does not fall at all.
        let spring = Fake {
            before: 0,
            after: HOUR,
            at: DAY0,
        };
        let item = at(30, 0b0111_1111);
        let found = due(&item, &spring, DAY0 + 2 * HOUR, DAY0 - 1);
        assert_eq!(labels(&found), ["2026-11-11T00:30"]);
        // Autumn (+1 h to 0 at DAY0 + 90 min): the round at wall 01:00 is read twice and falls once, on its first reading.
        let autumn = Fake {
            before: HOUR,
            after: 0,
            at: DAY0 + 90 * 60,
        };
        let one = at(60, 0b0111_1111);
        let found = due(&one, &autumn, DAY0 + 4 * HOUR, DAY0 - 1);
        assert_eq!(labels(&found), ["2026-11-11T01:00"]);
    }
}
