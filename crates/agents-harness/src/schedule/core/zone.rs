//! The time zone, behind a trait: how far local time is from UTC at an instant, and the instant a local clock time falls on (→ docs/decisions/schedule.md#回は地方時の時計の時刻で決め夏時間の隙間とだぶりは決めた形で扱う).
//!
//! The real zone (`Machine`, in `crates/agents-harness/src/schedule/io/zone.rs`) reads the machine's (`localtime_r`). A decision table gives a fixed offset, or one with a transition, so that no test sets `TZ` (an environment variable is shared by the tests that run in parallel).

/// How far local time is from UTC at an instant.
pub trait Zone {
    /// Seconds to add to an epoch second to get the local wall clock second.
    fn offset(&self, epoch: i64) -> i64;
}

/// The wall clock seconds (counted as if local time were UTC) at an instant.
pub fn wall_of(zone: &dyn Zone, epoch: i64) -> i64 {
    epoch + zone.offset(epoch)
}

/// The instant at which the wall clock reads `wall`. When the clock reads it twice (the clock was put back), the first; when it never does (the clock was put forward over it), the instant the clock reaches the
/// time after the gap, which is where the round moves to.
pub fn epoch_of(zone: &dyn Zone, wall: i64) -> i64 {
    const DAY: i64 = 86_400;
    let before = wall - zone.offset(wall - DAY);
    let after = wall - zone.offset(wall + DAY);
    let valid = |epoch: i64| wall_of(zone, epoch) == wall;
    match (valid(before), valid(after)) {
        (true, true) => before.min(after),
        (true, false) => before,
        (false, true) => after,
        (false, false) => before,
    }
}

/// A zone for the decision tables: a fixed offset, or one that changes at an instant.
#[cfg(test)]
pub struct Fake {
    pub before: i64,
    pub after: i64,
    pub at: i64,
}

#[cfg(test)]
impl Fake {
    pub fn fixed(offset: i64) -> Fake {
        Fake {
            before: offset,
            after: offset,
            at: i64::MAX,
        }
    }
}

#[cfg(test)]
impl Zone for Fake {
    fn offset(&self, epoch: i64) -> i64 {
        if epoch < self.at { self.before } else { self.after }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    #[test]
    fn a_fixed_offset_round_trips_and_a_gap_moves_forward_and_an_overlap_takes_the_first() {
        // A fixed zone (+9): the wall clock second maps back to the instant it came from. Passing: any instant.
        let tokyo = Fake::fixed(9 * HOUR);
        for epoch in [0, 1_700_000_000, 1_700_086_399] {
            assert_eq!(epoch_of(&tokyo, wall_of(&tokyo, epoch)), epoch);
        }
        // Spring forward: at epoch 10_000 the offset goes from 0 to +1 h. The wall clock 02:30-equivalent in the gap (wall = 10_000 + 1800) is never read; it falls on the instant the clock reaches wall + 1 h.
        let spring = Fake {
            before: 0,
            after: HOUR,
            at: 10_000,
        };
        let in_gap = 10_000 + 1_800;
        assert_eq!(epoch_of(&spring, in_gap), in_gap);
        assert_eq!(wall_of(&spring, epoch_of(&spring, in_gap)), in_gap + HOUR);
        // Autumn: at epoch 10_000 the offset goes from +1 h to 0, so the walls 10_000..10_000 + 1 h are read twice. The first reading is the one in the +1 h part.
        let autumn = Fake {
            before: HOUR,
            after: 0,
            at: 10_000,
        };
        let twice = 10_000 + 600;
        assert_eq!(epoch_of(&autumn, twice), twice - HOUR);
        // A wall clock outside the changes reads back as itself. Passing: before and after, on both zones.
        assert_eq!(epoch_of(&spring, 5_000), 5_000);
        assert_eq!(epoch_of(&autumn, 100_000 + 5 * HOUR), 100_000 + 5 * HOUR);
    }
}
