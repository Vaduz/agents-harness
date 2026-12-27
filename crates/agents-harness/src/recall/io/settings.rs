//! The two settings of `[recall]`: whether the conversations are kept, and for how many days (→ docs/decisions/recall.md#既定は保管し残す期間は-365-日).

use crate::config::{self, defaults, value::Value};

/// The default of `keep_days`.
pub const KEEP_DAYS: u64 = 365;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    /// How many days after the last write of a session its file is kept; 0 keeps it for ever.
    pub keep_days: u64,
}

/// The settings in `values` (a number that is not a count of days gives the default).
pub fn of(values: &[(String, Value)]) -> Settings {
    Settings {
        enabled: config::typed::flag(values, "ENABLED"),
        keep_days: match config::typed::get(values, "KEEP_DAYS") {
            Some(Value::Int(days)) if *days >= 0 => *days as u64,
            _ => KEEP_DAYS,
        },
    }
}

/// The settings of this clone.
pub fn read() -> Settings {
    of(&config::section::values("recall", &defaults::defaults("recall")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_keep_everything_for_a_year_and_a_wrong_number_gives_the_default() {
        let shipped: Vec<(String, Value)> = defaults::defaults("recall")
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect();
        let defaults = of(&shipped);
        assert_eq!(
            defaults,
            Settings {
                enabled: true,
                keep_days: 365
            }
        );
        let given = |days: i64, enabled: bool| {
            of(&[
                ("ENABLED".to_string(), Value::Bool(enabled)),
                ("KEEP_DAYS".to_string(), Value::Int(days)),
            ])
        };
        assert_eq!(
            given(30, false),
            Settings {
                enabled: false,
                keep_days: 30
            }
        );
        assert_eq!(given(0, true).keep_days, 0);
        // Failing: a negative number.
        assert_eq!(given(-1, true).keep_days, 365);
    }
}
