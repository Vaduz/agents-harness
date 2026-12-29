//! **The line under a service row** saying how this machine opens that CLI's five-hour window, and the row it is drawn from. Pure: the clock arrives as arguments.
//!
//! It goes under the service rather than next to the quota figures because the Claude row is where a person looks for Claude. The quota section answers "how much is
//! left"; this answers "and who opens the next window", which is a property of this watcher, not of the usage.

use super::schedule::{ScheduledTime, format_schedule_time, hour_minute_at, next_schedule_time};
use super::session::QUOTA_SESSION_RETRY_MS;
use crate::msg;
use crate::watch::core::types::{
    event::Tone,
    quota::{QuotaFailureKind, QuotaSessionFailure, QuotaSessionMode, QuotaSessionModeRow, QuotaSessionSend},
};

/// The colour for a usage percentage. Crit from ninety, bad above eighty, warn above fifty. Ninety gets its own colour because that is where the answer stops being
/// "carry on".
pub fn quota_tone(percent: f64) -> Tone {
    if percent >= 90.0 {
        Tone::Crit
    } else if percent > 80.0 {
        Tone::Bad
    } else if percent > 50.0 {
        Tone::Warn
    } else {
        Tone::Ok
    }
}

/// How many characters of a failure's own words fit. The line has sixty-four columns for everything, and the verbatim reason is in the event log either way.
const DETAIL_WIDTH: usize = 12;

/// A failure in as few columns as it can be said in. The two that actually happen get a name, chosen by the kind of the failure and not by its words, which change with the
/// display language; anything else is cut, because an unknown reason must not decide the width of the line.
fn short_detail(failure: &QuotaSessionFailure) -> String {
    match failure.kind {
        QuotaFailureKind::Exited(code) => msg!("watch.quota.line.exit", "終了 {code}", code = code),
        QuotaFailureKind::TimedOut => msg!("watch.quota.line.timed_out", "タイムアウト"),
        QuotaFailureKind::Other if failure.detail.chars().count() <= DETAIL_WIDTH => failure.detail.clone(),
        QuotaFailureKind::Other => format!("{}…", failure.detail.chars().take(DETAIL_WIDTH - 1).collect::<String>()),
    }
}

/// What went wrong last, for either mode.
///
/// **This is the difference between a watcher that is working and one that is not.** Without it, a CLI that failed every attempt showed `sending` for ever, and the
/// only sign of trouble was in the event log, scrolled away minutes later. Having given up, the reason is dropped: what the reader needs then is that nothing more
/// will be tried, and the reason is in the log in full.
fn failure_detail(row: &QuotaSessionModeRow, offset_minutes: i32) -> Vec<String> {
    let Some(failure) = &row.send.last_failure else {
        return Vec::new();
    };
    let when = hour_minute_at(failure.at_ms, offset_minutes);
    if row.send.gave_up {
        return vec![
            msg!("watch.quota.line.failed", "失敗 {when}", when = when),
            msg!("watch.quota.line.gave_up", "このウィンドウでは再試行しない"),
        ];
    }
    let next = match row.send.retry_at_ms {
        Some(retry_at_ms) => msg!(
            "watch.quota.line.retry",
            "再試行 {at}",
            at = hour_minute_at(retry_at_ms, offset_minutes)
        ),
        None => msg!("watch.quota.line.retrying", "再試行する"),
    };
    vec![
        msg!(
            "watch.quota.line.failed_with",
            "失敗 {when}（{detail}）",
            when = when,
            detail = short_detail(failure)
        ),
        next,
    ]
}

/// What the automatic mode is waiting for. An open window is waiting for it to close, and a closed one is being opened right now: that is what automatic means.
fn auto_detail(row: &QuotaSessionModeRow, offset_minutes: i32) -> Vec<String> {
    let Some(window) = row.send.window else {
        return Vec::new();
    };
    if window.open {
        return vec![match window.closes_at_ms {
            Some(closes_at_ms) => msg!(
                "watch.quota.line.closes_at",
                "次の更新はウィンドウが閉じるとき（{at}）",
                at = hour_minute_at(closes_at_ms, offset_minutes)
            ),
            None => msg!("watch.quota.line.closes", "次の更新はウィンドウが閉じるとき"),
        }];
    }
    if row.send.sending {
        return vec![msg!(
            "watch.quota.line.now_sending",
            "今すぐ更新（ウィンドウが閉じている・送信中）"
        )];
    }
    let failed = failure_detail(row, offset_minutes);
    if failed.is_empty() {
        vec![msg!("watch.quota.line.now", "今すぐ更新（ウィンドウが閉じている）")]
    } else {
        failed
    }
}

/// What the scheduled mode is waiting for: the next listed time, and for a few minutes after a firing, the time it sent at.
///
/// The `sent` tail is **only** shown here, not in the automatic mode. There, a message is followed immediately by the window opening, and the new closing time on this
/// same line is a better report of it; here nothing else on the screen would change, and a line that reads `next refresh 14:00` alone gives no sign that 09:00 happened.
fn manual_detail(row: &QuotaSessionModeRow, now_ms: i64, offset_minutes: i32) -> Vec<String> {
    // A pending failure **replaces** the next listed time rather than joining it: three facts do not fit in sixty-four columns, and a firing that did not open the
    // window is the more urgent of the two. The next time is written to the event log after every firing anyway.
    let failed = failure_detail(row, offset_minutes);
    if !failed.is_empty() {
        return failed;
    }
    let mut detail = Vec::new();
    if let Some(next) = row.next_at_minutes {
        detail.push(msg!(
            "watch.quota.line.next_at",
            "次の更新 {at}",
            at = format_schedule_time(next)
        ));
    }
    if let Some(sent_at_ms) = row.send.sent_at_ms
        && now_ms - sent_at_ms < QUOTA_SESSION_RETRY_MS
    {
        detail.push(msg!(
            "watch.quota.line.sent",
            "送信 {at}",
            at = hour_minute_at(sent_at_ms, offset_minutes)
        ));
    }
    detail
}

/// The whole line (`session: manual · next refresh 14:00`). Kept short enough that it fits an eighty-column terminal once the service section's indent is added.
pub fn quota_session_line(row: &QuotaSessionModeRow, now_ms: i64, offset_minutes: i32) -> String {
    let detail = match row.mode {
        QuotaSessionMode::Auto => auto_detail(row, offset_minutes),
        QuotaSessionMode::Manual => manual_detail(row, now_ms, offset_minutes),
        QuotaSessionMode::Off => Vec::new(),
    };
    let head = match &row.note {
        Some(note) => msg!(
            "watch.quota.line.head_note",
            "session: {mode}（{note}）",
            mode = row.mode.as_str(),
            note = note
        ),
        None => msg!("watch.quota.line.head", "session: {mode}", mode = row.mode.as_str()),
    };
    std::iter::once(head).chain(detail).collect::<Vec<_>>().join(" · ")
}

/// What a quota-session row is built from.
pub struct ModeRowInput {
    pub cli: String,
    /// The listed times, None for the automatic mode. The whole row is off when `on` is false.
    pub at: Option<Vec<ScheduledTime>>,
    pub on: bool,
    /// Whether the CLI can be run here. A switch that is on for a CLI that is not installed is off in practice, and the line says which of the two it is.
    pub installed: bool,
    /// Whether the quota was read and has no five-hour window. Nothing is sent for such a CLI in either mode, so the row is off and says why.
    pub no_window: bool,
    /// What the watcher knows of the sends for this CLI.
    pub send: QuotaSessionSend,
    pub now_ms: i64,
    pub offset_minutes: i32,
}

/// Folds what the watcher knows into the row the screen draws. Pure, so the wording and the arithmetic behind it can both be pinned down as a table.
pub fn quota_session_mode_row(input: ModeRowInput) -> QuotaSessionModeRow {
    let mode = if !input.on || !input.installed || input.no_window {
        QuotaSessionMode::Off
    } else if input.at.is_none() {
        QuotaSessionMode::Auto
    } else {
        QuotaSessionMode::Manual
    };
    let note = if !input.installed {
        Some(msg!("watch.quota.line.not_installed", "未導入"))
    } else if input.on && input.no_window {
        Some(msg!("watch.quota.line.no_window", "5h のウィンドウ無し"))
    } else {
        None
    };
    let next_at_minutes = match (&mode, &input.at) {
        (QuotaSessionMode::Manual, Some(at)) => next_schedule_time(at, input.now_ms, input.offset_minutes),
        _ => None,
    };
    // A switch that is off carries none of the rest: the line says `session: off` and nothing else, and a stale window or a failure from before it was turned off
    // would read as current.
    let off = mode == QuotaSessionMode::Off;
    QuotaSessionModeRow {
        cli: input.cli,
        mode,
        note,
        next_at_minutes,
        send: if off { QuotaSessionSend::default() } else { input.send },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso;
    use crate::watch::core::types::quota::QuotaSessionWindow;

    const OFFSET: i32 = 9 * 60;

    /// 2026-09-16 09:02 at UTC+9, the offset every expectation below is written for.
    fn now() -> i64 {
        iso::parse("2026-09-16T00:02:00Z").unwrap()
    }
    fn at(time: &str) -> i64 {
        iso::parse(&format!("2026-09-16T{time}+09:00")).unwrap()
    }

    fn row(mode: QuotaSessionMode) -> QuotaSessionModeRow {
        crate::test_support::session_mode_row("claude", mode)
    }

    fn open(closes_at_ms: Option<i64>) -> Option<QuotaSessionWindow> {
        Some(QuotaSessionWindow {
            open: true,
            closes_at_ms,
        })
    }
    fn closed() -> Option<QuotaSessionWindow> {
        Some(QuotaSessionWindow {
            open: false,
            closes_at_ms: None,
        })
    }
    fn failure(time: &str, kind: QuotaFailureKind, detail: &str) -> Option<QuotaSessionFailure> {
        Some(QuotaSessionFailure {
            at_ms: at(time),
            detail: detail.to_string(),
            kind,
        })
    }

    /// The shapes of the line and the words it says. The wording is the source (Japanese) text.
    fn cases() -> Vec<(&'static str, QuotaSessionModeRow, &'static str)> {
        use QuotaSessionMode::{Auto, Manual, Off};
        vec![
            (
                "the setting exists and is not on, which is worth a line of its own",
                row(Off),
                "session: off",
            ),
            (
                "automatic and a window open: the next one begins when this one ends",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: open(Some(at("13:12:00"))),
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 次の更新はウィンドウが閉じるとき（13:12）",
            ),
            (
                "open, but the quota gave no reset time",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: open(None),
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 次の更新はウィンドウが閉じるとき",
            ),
            (
                "automatic with nothing open is the case it acts on",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: closed(),
                        sending: true,
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 今すぐ更新（ウィンドウが閉じている・送信中）",
            ),
            (
                // `sending` used to be shown whenever the window was shut, so a CLI that failed every attempt read as busy sending for ever.
                "shut, and nothing in flight at this instant",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: closed(),
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 今すぐ更新（ウィンドウが閉じている）",
            ),
            (
                "a failed attempt says so, and when the next one is due",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: closed(),
                        last_failure: failure("17:08:00", QuotaFailureKind::Exited(1), "終了コード 1 で終わった"),
                        retry_at_ms: Some(at("17:18:00")),
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 失敗 17:08（終了 1） · 再試行 17:18",
            ),
            (
                "a send that ran too long is named, whatever its words say",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: closed(),
                        last_failure: failure("17:08:00", QuotaFailureKind::TimedOut, "ran too long"),
                        retry_at_ms: Some(at("17:18:00")),
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 失敗 17:08（タイムアウト） · 再試行 17:18",
            ),
            (
                "after too many in a row there is no next attempt to name",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: closed(),
                        last_failure: failure("17:08:00", QuotaFailureKind::TimedOut, "タイムアウト"),
                        gave_up: true,
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 失敗 17:08 · このウィンドウでは再試行しない",
            ),
            (
                "a listed time that did not open the window replaces both the next time and the sent tail",
                QuotaSessionModeRow {
                    next_at_minutes: Some(840),
                    send: QuotaSessionSend {
                        window: closed(),
                        sent_at_ms: Some(at("09:00:00")),
                        last_failure: failure("09:00:00", QuotaFailureKind::Exited(1), "終了コード 1 で終わった"),
                        retry_at_ms: Some(at("09:10:00")),
                        ..Default::default()
                    },
                    ..row(Manual)
                },
                "session: manual · 失敗 09:00（終了 1） · 再試行 09:10",
            ),
            (
                "the quota has not been read yet, so it says nothing it does not know",
                row(Auto),
                "session: auto",
            ),
            (
                "the schedule, waiting",
                QuotaSessionModeRow {
                    next_at_minutes: Some(840),
                    ..row(Manual)
                },
                "session: manual · 次の更新 14:00",
            ),
            (
                "just after a firing, since nothing else on the screen would show it happened",
                QuotaSessionModeRow {
                    next_at_minutes: Some(840),
                    send: QuotaSessionSend {
                        sent_at_ms: Some(now()),
                        ..Default::default()
                    },
                    ..row(Manual)
                },
                "session: manual · 次の更新 14:00 · 送信 09:02",
            ),
            (
                "the tail ages out, rather than sitting there all day",
                QuotaSessionModeRow {
                    next_at_minutes: Some(840),
                    send: QuotaSessionSend {
                        sent_at_ms: Some(now() - 11 * 60_000),
                        ..Default::default()
                    },
                    ..row(Manual)
                },
                "session: manual · 次の更新 14:00",
            ),
            (
                "no `sent` tail in the automatic mode",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: open(Some(at("13:12:00"))),
                        sent_at_ms: Some(now()),
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 次の更新はウィンドウが閉じるとき（13:12）",
            ),
            (
                "a failure's own words are cut, not allowed to decide the width",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: closed(),
                        last_failure: failure("17:08:00", QuotaFailureKind::Other, "this reason is very long indeed"),
                        retry_at_ms: Some(at("17:18:00")),
                        ..Default::default()
                    },
                    ..row(Auto)
                },
                "session: auto · 失敗 17:08（this reason…） · 再試行 17:18",
            ),
        ]
    }

    #[test]
    fn the_line_says_how_the_window_is_opened_and_what_it_waits_for() {
        for (why, input, want) in cases() {
            assert_eq!(quota_session_line(&input, now(), OFFSET), want, "{why}");
        }
    }

    /// The display columns of a row: a character of the East Asian wide ranges takes two.
    fn columns(text: &str) -> usize {
        text.chars()
            .map(|ch| match ch as u32 {
                0x1100..=0x115F
                | 0x2E80..=0xA4CF
                | 0xAC00..=0xD7A3
                | 0xF900..=0xFAFF
                | 0xFE30..=0xFE6F
                | 0xFF00..=0xFF60 => 2,
                _ => 1,
            })
            .sum()
    }

    #[test]
    fn the_line_fits_an_eighty_column_terminal_in_every_shape() {
        // The service section indents this line twelve columns, and the frame costs four more, so eighty is the number it has to come in under. A rewording that
        // grew past it would wrap and cost a row on every screen.
        for (why, input, _) in cases() {
            let line = quota_session_line(&input, now(), OFFSET);
            assert!(
                columns(&line) + 12 + 4 <= 80,
                "{why}: {line} ({} columns)",
                columns(&line)
            );
        }
    }

    #[test]
    fn a_not_installed_cli_is_off_and_the_line_says_so() {
        let built = quota_session_mode_row(ModeRowInput {
            at: Some(vec![840]),
            installed: false,
            ..input()
        });
        assert_eq!(built.mode, QuotaSessionMode::Off);
        assert_eq!(quota_session_line(&built, now(), OFFSET), "session: off（未導入）");
    }

    #[test]
    fn a_quota_with_no_five_hour_window_is_off_in_both_modes_and_the_line_says_why() {
        // Failing examples: the automatic and the scheduled mode on a card that has no five-hour window. Passing examples: the same two with the window, and a switch that is
        // off, which has nothing to explain.
        for at in [None, Some(vec![840])] {
            let none = quota_session_mode_row(ModeRowInput {
                at: at.clone(),
                no_window: true,
                ..input()
            });
            assert_eq!(none.mode, QuotaSessionMode::Off);
            assert_eq!(
                quota_session_line(&none, now(), OFFSET),
                "session: off（5h のウィンドウ無し）"
            );
            let some = quota_session_mode_row(ModeRowInput { at, ..input() });
            assert_ne!(some.mode, QuotaSessionMode::Off);
        }
        let switched_off = quota_session_mode_row(ModeRowInput {
            on: false,
            no_window: true,
            ..input()
        });
        assert_eq!(quota_session_line(&switched_off, now(), OFFSET), "session: off");
    }

    fn input() -> ModeRowInput {
        ModeRowInput {
            cli: "claude".to_string(),
            at: None,
            on: true,
            installed: true,
            no_window: false,
            send: QuotaSessionSend::default(),
            now_ms: now(),
            offset_minutes: OFFSET,
        }
    }

    #[test]
    fn the_mode_comes_from_the_switch_and_the_times() {
        assert_eq!(quota_session_mode_row(input()).mode, QuotaSessionMode::Auto);
        let manual = quota_session_mode_row(ModeRowInput {
            at: Some(vec![360, 840]),
            ..input()
        });
        // The next time is worked out in the watch's clock.
        assert_eq!(
            (manual.mode, manual.next_at_minutes),
            (QuotaSessionMode::Manual, Some(840))
        );
    }

    #[test]
    fn an_off_row_carries_nothing_else() {
        let built = quota_session_mode_row(ModeRowInput {
            at: Some(vec![840]),
            on: false,
            send: QuotaSessionSend {
                window: open(Some(now())),
                sent_at_ms: Some(now()),
                sending: true,
                last_failure: failure("09:00:00", QuotaFailureKind::Exited(1), "終了コード 1 で終わった"),
                retry_at_ms: Some(now()),
                gave_up: true,
            },
            ..input()
        });
        assert_eq!(built, row(QuotaSessionMode::Off));
    }

    #[test]
    fn the_tone_of_a_percentage_has_its_boundaries_at_fifty_eighty_and_ninety() {
        let cases = [
            (0.0, Tone::Ok),
            (50.0, Tone::Ok),
            (50.1, Tone::Warn),
            (80.0, Tone::Warn),
            (80.1, Tone::Bad),
            (89.9, Tone::Bad),
            (90.0, Tone::Crit),
            (100.0, Tone::Crit),
        ];
        for (percent, want) in cases {
            assert_eq!(quota_tone(percent), want, "{percent}");
        }
    }
}
