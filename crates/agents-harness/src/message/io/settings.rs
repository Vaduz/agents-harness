//! The two retention numbers of `[harness]` (`message_keep_days`, `message_log_lines`), read once and kept inside sane bounds.

use crate::config::{self, defaults};

/// How many days a message file is kept, and how many lines the log keeps.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Retention {
    pub days: u64,
    pub lines: usize,
}

/// The numbers kept inside bounds: at least 1 day, and at least 10 lines (a log shorter than that could not hold the events of one message).
pub fn bounded(days: i64, lines: i64) -> Retention {
    Retention {
        days: u64::try_from(days).unwrap_or(0).max(1),
        lines: usize::try_from(lines).unwrap_or(0).max(10),
    }
}

/// The numbers from the settings of this clone. A setting that cannot be read gives the defaults: pruning is housekeeping, and must not stop a message.
pub fn read() -> Retention {
    let section = defaults::defaults("harness");
    let values = config::section::values("harness", &section);
    bounded(
        config::typed::int(&values, "MESSAGE_KEEP_DAYS"),
        config::typed::int(&values, "MESSAGE_LOG_LINES"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_are_kept_inside_their_bounds() {
        for (days, lines, want) in [
            (14, 1000, Retention { days: 14, lines: 1000 }),
            (0, 0, Retention { days: 1, lines: 10 }),
            (-5, -5, Retention { days: 1, lines: 10 }),
            (1, 10, Retention { days: 1, lines: 10 }),
        ] {
            assert_eq!(bounded(days, lines), want, "{days} {lines}");
        }
    }

    #[test]
    fn the_defaults_are_what_the_settings_return_when_nothing_is_written() {
        let section = defaults::defaults("harness");
        let values = config::section::values("harness", &section);
        assert_eq!(config::typed::int(&values, "MESSAGE_KEEP_DAYS"), 14);
        assert_eq!(config::typed::int(&values, "MESSAGE_LOG_LINES"), 1000);
    }
}
