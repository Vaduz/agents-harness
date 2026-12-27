//! The machine's time zone: the real `Zone`, which reads the local offset from the process (`crate::clock::utc_offset_minutes`). It lives here, not next to the trait in `core`, because it reads the machine (a `core` file does not read `crate::clock`).

use crate::schedule::core::zone::Zone;

/// The machine's time zone.
pub struct Machine;

impl Zone for Machine {
    fn offset(&self, epoch: i64) -> i64 {
        i64::from(crate::clock::utc_offset_minutes(epoch.saturating_mul(1000))) * 60
    }
}
