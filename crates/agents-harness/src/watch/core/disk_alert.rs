//! When the watch tells the Organizer that the free space of the disk is low, and what it says (→ docs/decisions/architecture.md#watch-はディスクの空きが少ないことを-organizer-へ-1-回だけ知らせる).
//!
//! The decision is a small state that the watch keeps in its memory and never writes to a file: it is a table of (the free space, the time) → tell or not, so a test hands both in. The line is `DiskUse::is_low`, the one that
//! turns the `MACHINE` row yellow.

use std::path::Path;

use crate::i18n::Lang;
use crate::msg_in;
use crate::watch::core::sessions::resources::DiskUse;
use crate::watch::core::term::{format_bytes, format_percent};

/// How long after a notice another one may be told, in milliseconds: an hour, so that no more than one notice an hour goes. A fall below the line that comes within the hour of the last notice waits for the hour to pass, and is told then if the space is still under the line.
pub const REPEAT_AFTER_MS: i64 = 3_600_000;

/// What the watch remembers about the free space: whether the fall below the line it is in has been dealt with, and when the last notice went.
#[derive(Debug, Default)]
pub struct Alarm {
    dealt: bool,
    last_told_ms: Option<i64>,
}

impl Alarm {
    /// One look at the free space: whether a notice is due now.
    ///
    /// - Under the line for the first time (the start of the watch included): due, until `told` says it went. A notice that could not go (no Organizer session) is due again at the next look.
    /// - Under the line and already dealt with: not due, until the space is back at the line or over it.
    /// - Back at the line or over it: not due, and the next fall below it is a new one.
    /// - Under the line again within an hour of the last notice: not due yet, and nothing is remembered; it is due at the first look after the hour has passed, if the space is still under the line then. Back over the line before that: nothing is told.
    /// - The space could not be read (`None`): not due, and nothing is forgotten.
    pub fn look(&mut self, disk: Option<DiskUse>, now_ms: i64) -> bool {
        let Some(disk) = disk else {
            return false;
        };
        if !disk.is_low() {
            self.dealt = false;
            return false;
        }
        if self.dealt {
            return false;
        }
        if self.last_told_ms.is_some_and(|at| now_ms - at < REPEAT_AFTER_MS) {
            return false;
        }
        true
    }

    /// The notice went (or failed in a way that is not tried again): the fall below the line is dealt with.
    pub fn told(&mut self, now_ms: i64) {
        self.dealt = true;
        self.last_told_ms = Some(now_ms);
    }
}

/// The text of the notice, in `lang` (the language of the messages between agents, of the repository the notice is about): the facts only (which file system, how much is free of how much, the line), and that the harness deletes nothing. It names no command and no file to delete, and it is data to the one who reads it.
pub fn body(here: &Path, disk: DiskUse, lang: Lang) -> String {
    msg_in!(
        lang,
        "watch.disk_alert_body",
        "ディスクの空きが少ない（watch が読んだ値）。{path} があるファイルシステムの空きは {free} / {total}（{percent}）で、全体の {line}% を下回っている。ハーネスは何も削除しない。",
        path = here.display(),
        free = format_bytes(disk.free),
        total = format_bytes(disk.total),
        percent = format_percent(Some(disk.free_percent())),
        line = DiskUse::LOW_PERCENT
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;
    const HOUR: i64 = REPEAT_AFTER_MS;

    fn disk(free_percent: u64) -> Option<DiskUse> {
        Some(DiskUse {
            free: free_percent * GIB,
            total: 100 * GIB,
        })
    }

    #[test]
    fn under_the_line_is_told_once_and_at_the_line_or_over_it_is_not() {
        // Failing example: 9% free is under the line. Passing example: 10% is at it.
        assert!(Alarm::default().look(disk(9), 0));
        assert!(!Alarm::default().look(disk(10), 0));
        assert!(!Alarm::default().look(disk(63), 0));
    }

    #[test]
    fn staying_under_the_line_is_not_told_a_second_time() {
        let mut alarm = Alarm::default();
        assert!(alarm.look(disk(5), 0));
        alarm.told(0);
        // Minutes and days later, still under: nothing.
        assert!(!alarm.look(disk(5), 60_000));
        assert!(!alarm.look(disk(4), 3 * 24 * HOUR));
    }

    #[test]
    fn a_fall_that_stays_is_told_once_the_hour_since_the_last_notice_has_passed_and_not_before() {
        // Back over the line 15 minutes after the notice and under again at 30: not told then. Still under when the hour has passed: told (one notice an hour, and the disk that stays low is not left unsaid).
        let mut stays = Alarm::default();
        assert!(stays.look(disk(5), 0));
        stays.told(0);
        assert!(!stays.look(disk(30), HOUR / 4));
        assert!(!stays.look(disk(5), HOUR / 2));
        assert!(!stays.look(disk(5), HOUR - 1));
        assert!(stays.look(disk(5), HOUR));
        stays.told(HOUR);
        // Told, it is told no more while it stays under.
        assert!(!stays.look(disk(5), HOUR + 1_000));
        assert!(!stays.look(disk(5), 5 * HOUR));
        // The pair: back over the line before the hour has passed, so nothing is told at the hour, and a fall after it is told at once (the hour has passed since the notice).
        let mut recovers = Alarm::default();
        assert!(recovers.look(disk(5), 0));
        recovers.told(0);
        assert!(!recovers.look(disk(30), HOUR / 4));
        assert!(!recovers.look(disk(5), HOUR / 2));
        assert!(!recovers.look(disk(30), HOUR - 1_000));
        assert!(!recovers.look(disk(30), HOUR));
        assert!(recovers.look(disk(5), HOUR + 1_000));
    }

    #[test]
    fn a_notice_that_could_not_go_is_due_again_and_an_unreadable_space_changes_nothing() {
        let mut alarm = Alarm::default();
        // No `told` (there was no Organizer session): due at every look.
        assert!(alarm.look(disk(5), 0));
        assert!(alarm.look(disk(5), 15_000));
        // The space cannot be read: not due, and the state stays, so the one that was due is due after it.
        assert!(!alarm.look(None, 20_000));
        assert!(alarm.look(disk(5), 30_000));
        alarm.told(30_000);
        assert!(!alarm.look(None, 40_000));
        assert!(!alarm.look(disk(5), 50_000));
    }

    #[test]
    fn the_text_gives_the_facts_and_names_no_command() {
        let here = Path::new("/home/user/Code/repo");
        let disk = DiskUse {
            free: 4 * GIB,
            total: 100 * GIB,
        };
        let text = body(here, disk, Lang::Ja);
        assert!(
            text.contains("/home/user/Code/repo") && text.contains("4.0G / 100G（4%）") && text.contains("10%"),
            "{text}"
        );
        assert!(text.contains("何も削除しない"), "{text}");
        assert!(
            !text.contains("rm ") && !text.contains("cargo clean") && !text.contains("harness "),
            "{text}"
        );
    }

    // The text is in the language the caller passes (the language of the messages between agents), whatever the display language is: here the display language is Japanese
    // (undecided in a unit test), and the English text still comes out. Failing example: the text follows the display language.
    #[test]
    fn the_text_is_in_the_language_it_is_given_not_the_display_language() {
        let here = Path::new("/home/user/Code/repo");
        let disk = DiskUse {
            free: 4 * GIB,
            total: 100 * GIB,
        };
        let text = body(here, disk, Lang::En);
        assert!(
            text.contains("The harness deletes nothing.") && !text.contains("何も削除しない"),
            "{text}"
        );
    }
}
