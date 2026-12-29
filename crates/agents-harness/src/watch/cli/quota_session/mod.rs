//! **Opening a closed five-hour quota window**, and saying who will open the next one. The action that goes with the quota section.
//!
//! A window opens with its first message and closes five hours later, so time spent with it closed comes straight off the number of windows a day holds. Two ways of
//! dealing with that, chosen per CLI (→ `crate::watch::core::quota::session_config`):
//!
//! - **automatic**: open one whenever it is found closed, which keeps one running around the clock.
//! - **scheduled**: open one only at the listed times, and leave a closed window closed in between. A window opened at 04:00 is spent by the time the day starts, which is
//!   the whole reason the schedule exists.
//!
//! **Off by default.** Sending `claude -p` is a cost, so only the settings turn it on, and `--once` never reaches this (the screen loop calls `pass`; `--once` reads the
//! quota and draws).
//!
//! Whether to open one is decided in `watch::core::quota`, which is pure and takes the window's state as an argument, so the same decision serves both CLIs. This reads
//! the panel (the cards the quota reader put there), keeps what a send must remember, and starts the child with `process::background::stream`.
//!
//! The parts: **`command`** (what is sent and how the child is started), **`when`** (when a window is opened: automatic, and at the listed times), and **`send`** (the child in flight, how
//! it ended, and how failures are counted). This file holds what they share: the state kept per CLI, the time of one look, and the rows for the screen.

mod command;
mod send;
#[cfg(test)]
mod testing;
mod when;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use super::quota::{installed, no_session_window, window_state};
use crate::clock::utc_offset_minutes;
use crate::watch::core::quota::schedule::FiredTimes;
use crate::watch::core::quota::session::{OpenedWindow, QUOTA_SESSION_MAX_FAILURES, QuotaSessionHistory};
use crate::watch::core::quota::session_config::{QuotaSessionCli, QuotaSessionPlan};
use crate::watch::core::quota::session_mode::{ModeRowInput, quota_session_mode_row};
use crate::watch::core::section::Update;
use crate::watch::core::types::{
    event::{Mark, Tone, WatchEvent},
    panel::WatchPanel,
    quota::{QuotaCard, QuotaSessionFailure, QuotaSessionModeRow, QuotaSessionSend, QuotaSessionWindow},
};
use command::{StartSend, start_command};
use send::Running;

/// The time of one look: the instant and the offset of the watch's clock, which go together through everything a look does.
#[derive(Clone, Copy)]
struct Tick {
    now_ms: i64,
    offset: i32,
}

/// What has been done about one CLI so far, created on the first look at it.
#[derive(Default)]
struct CliState {
    opened: Option<OpenedWindow>,
    failures: u32,
    retry_at_ms: Option<i64>,
    last_failure: Option<QuotaSessionFailure>,
    fired: Option<FiredTimes>,
    sent_at_ms: Option<i64>,
    /// None until a look has been made.
    installed: Option<bool>,
    said_gave_up: bool,
    /// True once the event saying the quota has no five-hour window has been written, until a five-hour window shows up again.
    said_no_window: bool,
}

impl CliState {
    /// Whether too many attempts have failed in a row for another to be made until a window opens.
    fn gave_up(&self) -> bool {
        self.failures >= QUOTA_SESSION_MAX_FAILURES
    }

    /// The state of the sends for the row on the screen. `window` is read from the cards by the caller, and `sending` is whether this CLI's child is running.
    fn send_state(&self, window: Option<QuotaSessionWindow>, sending: bool) -> QuotaSessionSend {
        QuotaSessionSend {
            window,
            sent_at_ms: self.sent_at_ms,
            sending,
            last_failure: self.last_failure.clone(),
            retry_at_ms: self.retry_at_ms,
            gave_up: self.gave_up(),
        }
    }

    fn history(&self, sending: bool) -> QuotaSessionHistory {
        QuotaSessionHistory {
            opened: self.opened,
            failures: self.failures,
            retry_at_ms: self.retry_at_ms,
            sending,
        }
    }

    /// Forgets a run of failures. Called when a window reads open: whatever was wrong, something opened one, and the count exists to stop a broken CLI being run once a
    /// second, not to remember it for the rest of the day.
    fn forget_failures(&mut self) {
        self.failures = 0;
        self.retry_at_ms = None;
        self.said_gave_up = false;
    }
}

/// The action of the quota section: looks at the cards on the panel and, when a window is closed and the settings say to open it, sends one message. The screen loop
/// calls `pass` once per tick; `--once` never does.
pub struct QuotaSession {
    plans: Vec<QuotaSessionPlan>,
    cwd: PathBuf,
    states: BTreeMap<QuotaSessionCli, CliState>,
    updates: Sender<Update>,
    start: StartSend,
    installed: Box<dyn Fn(&str) -> bool + Send>,
    /// The offset of the watch's clock; None reads the machine's own.
    fixed_offset: Option<i32>,
    running: Option<Running>,
}

impl QuotaSession {
    /// The action for the settings, sending the events it makes to `updates`.
    pub fn new(plans: Vec<QuotaSessionPlan>, cwd: PathBuf, updates: Sender<Update>) -> QuotaSession {
        QuotaSession {
            plans,
            cwd,
            states: BTreeMap::new(),
            updates,
            start: Box::new(start_command),
            installed: Box::new(installed),
            fixed_offset: None,
            running: None,
        }
    }

    /// Whether a send is in flight.
    pub fn sending(&self) -> bool {
        self.running.is_some()
    }

    /// What has been done about the CLI, created on first use.
    fn state(&mut self, cli: QuotaSessionCli) -> &mut CliState {
        self.states.entry(cli).or_default()
    }

    fn offset(&self, now_ms: i64) -> i32 {
        self.fixed_offset.unwrap_or_else(|| utc_offset_minutes(now_ms))
    }

    fn event(&self, at_ms: i64, mark: Mark, text: String, tone: Option<Tone>) {
        let _ = self.updates.send(Update::Event(WatchEvent {
            at_ms,
            mark,
            text,
            tone,
        }));
    }

    /// One look. Collects the end of a send in flight, then decides for every CLI the settings are on for, and writes the rows the panel draws under the service rows
    /// (with the state of the sends, which the reader does not have). `busy` is true while another child of the watcher is running: only one runs at a time, and the
    /// owner of that is the screen loop. Returns whether a send was started.
    pub fn pass(&mut self, panel: &mut WatchPanel, now_ms: i64, busy: bool) -> bool {
        if self.plans.is_empty() || panel.quotas.is_empty() {
            return false;
        }
        self.collect(now_ms);
        let cards = panel.quotas.clone();
        let tick = Tick {
            now_ms,
            offset: self.offset(now_ms),
        };
        let mut started = false;
        for plan in self.plans.clone() {
            let can_start = !busy && self.running.is_none() && !started;
            started |= self.look_at(&plan, &cards, tick, can_start);
        }
        panel.quota_sessions = QuotaSessionCli::ALL
            .iter()
            .map(|&cli| self.row_for(cli, &cards, tick))
            .collect();
        started
    }

    /// The row of one CLI, with the state of the sends.
    fn row_for(&self, cli: QuotaSessionCli, cards: &[QuotaCard], tick: Tick) -> QuotaSessionModeRow {
        let plan = self.plans.iter().find(|plan| plan.cli == cli);
        let fresh = CliState::default();
        let state = self.states.get(&cli).unwrap_or(&fresh);
        quota_session_mode_row(ModeRowInput {
            cli: cli.name().to_string(),
            at: plan.and_then(|plan| plan.at.clone()),
            on: plan.is_some(),
            // Not looked at is not the same as missing: installed until a look says otherwise.
            installed: state.installed.unwrap_or(true),
            no_window: no_session_window(cards, cli),
            send: state.send_state(
                window_state(cards, cli, tick.now_ms, state.opened),
                self.is_sending(cli),
            ),
            now_ms: tick.now_ms,
            offset_minutes: tick.offset,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use crate::watch::core::types::quota::QuotaSessionMode;
    use std::sync::atomic::Ordering;

    #[test]
    fn a_closed_window_starts_one_send_and_an_open_one_does_not() {
        let now = evening();
        let mut fixture = fixture(vec![auto(QuotaSessionCli::Claude)], "echo hello; exit 0");
        // Failing example first: a window that is running starts nothing.
        let mut running = running_window(now);
        assert!(!fixture.session.pass(&mut running, now, false));
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 0);
        // Passing example: a spent window starts the send, says why with the evidence, and the child's output becomes events.
        let mut panel = closed(now);
        assert!(fixture.session.pass(&mut panel, now, false));
        assert!(fixture.session.sending());
        assert_eq!(mode_row(&panel, "claude").mode, QuotaSessionMode::Auto);
        finish(&mut fixture, &mut panel, now);
        let said = texts(&fixture.events);
        assert!(
            said[0].contains("Claude") && said[0].contains("claude -p --setting-sources user --model haiku \"hi\""),
            "{said:?}"
        );
        assert!(said[0].contains("5h のウィンドウは 1 分前にリセットされた"), "{said:?}");
        assert!(said.iter().any(|text| text == "  hello"), "{said:?}");
        assert!(said.last().unwrap().contains("が終わった"), "{said:?}");
        // The window it opened is believed from the clock, though the quota still reads shut: no second send.
        assert!(!fixture.session.pass(&mut panel, now + MINUTE, false));
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 1);
        let row = mode_row(&panel, "claude");
        assert_eq!(
            (row.send.window.map(|window| window.open), row.send.sent_at_ms),
            (Some(true), Some(now))
        );
        // Codex is not on: its row is there and off.
        assert_eq!(mode_row(&panel, "codex").mode, QuotaSessionMode::Off);
    }

    #[test]
    fn a_line_that_reaches_the_channel_while_the_end_is_collected_is_an_event_before_the_end_is() {
        let now = evening();
        // The reader reads later than the grace after an end, so the line of a child that ends at once stays in the pipe until the end is collected, which puts it into the channel then. A slow machine only
        // makes the line arrive earlier, so it cannot make this fail.
        crate::process::stall_readers_past_the_grace();
        let mut fixture = fixture(vec![auto(QuotaSessionCli::Claude)], "echo late");
        let mut panel = closed(now);
        assert!(fixture.session.pass(&mut panel, now, false));
        finish(&mut fixture, &mut panel, now);
        let said = texts(&fixture.events);
        let late = said.iter().position(|text| text == "  late");
        let done = said.iter().position(|text| text.contains("が終わった"));
        assert!(late.is_some() && done.is_some() && late < done, "{said:?}");
        // Failing example: the same child ending with a failure code still has its line first.
        let mut failing = self::fixture(vec![auto(QuotaSessionCli::Claude)], "echo late; exit 3");
        let mut panel = closed(now);
        assert!(failing.session.pass(&mut panel, now, false));
        finish(&mut failing, &mut panel, now);
        let said = texts(&failing.events);
        let late = said.iter().position(|text| text == "  late");
        let failed = said.iter().position(|text| text.contains("が失敗"));
        assert!(late.is_some() && failed.is_some() && late < failed, "{said:?}");
    }

    #[test]
    fn nothing_starts_while_another_child_runs_and_nothing_is_lost_by_waiting() {
        let now = evening();
        let mut fixture = fixture(vec![auto(QuotaSessionCli::Claude)], "exit 0");
        let mut panel = closed(now);
        assert!(!fixture.session.pass(&mut panel, now, true), "busy: not started");
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 0);
        assert!(
            texts(&fixture.events).iter().all(|text| !text.contains("で開ける")),
            "no word of opening"
        );
        // Not busy any more: the same decision is made again and now it starts.
        assert!(fixture.session.pass(&mut panel, now + 1_000, false));
        finish(&mut fixture, &mut panel, now + 1_000);
    }

    #[test]
    fn nothing_is_sent_by_default_or_with_no_cards_or_for_a_cli_that_is_not_installed() {
        let now = evening();
        // Off by default: no plan, no send, however closed the windows are, and the rows are left to the reader.
        let mut off = fixture(Vec::new(), "exit 0");
        let mut panel = closed(now);
        assert!(!off.session.pass(&mut panel, now, false));
        assert!(panel.quota_sessions.is_empty());
        // No cards yet (the reader has not read): nothing is decided.
        let mut waiting = fixture(vec![auto(QuotaSessionCli::Claude)], "exit 0");
        assert!(!waiting.session.pass(&mut WatchPanel::empty(now, now, None), now, false));
        // A CLI that is not installed is said once and then left alone, and its row says why it is off.
        let mut missing = fixture(vec![auto(QuotaSessionCli::Claude)], "exit 0");
        missing.session.installed = Box::new(|_| false);
        let mut panel = closed(now);
        for second in 0..3 {
            assert!(!missing.session.pass(&mut panel, now + second * 1_000, false));
        }
        assert_eq!(missing.starts.load(Ordering::SeqCst), 0);
        let said = texts(&missing.events);
        assert_eq!(
            said.iter()
                .filter(|text| text.contains("インストールされていない"))
                .count(),
            1,
            "{said:?}"
        );
        let row = mode_row(&panel, "claude");
        assert_eq!((row.mode, row.note.is_some()), (QuotaSessionMode::Off, true));
    }

    #[test]
    fn a_quota_with_no_five_hour_window_sends_nothing_in_either_mode_and_says_why_once() {
        let now = evening();
        // Failing examples: Claude's card holds `7d` and `Fable 7d` and no `5h`, in the automatic mode and in the scheduled mode (a listed time that has come round). Neither
        // starts a child, neither says the session is closed, and each says once that there is no window and shows the row off with the reason.
        for (label, plan) in [
            ("automatic", auto(QuotaSessionCli::Claude)),
            (
                "scheduled",
                QuotaSessionPlan {
                    cli: QuotaSessionCli::Claude,
                    at: Some(vec![17 * 60]),
                },
            ),
        ] {
            let mut fixture = fixture(vec![plan], "exit 0");
            let mut panel = claude_without_five_hour(now);
            for second in 0..3 {
                assert!(
                    !fixture.session.pass(&mut panel, now + second * 1_000, false),
                    "{label}: started"
                );
            }
            // The listed time passes while the window is absent, in a later pass.
            assert!(
                !fixture.session.pass(&mut panel, now + 24 * 60 * MINUTE, false),
                "{label}"
            );
            assert_eq!(fixture.starts.load(Ordering::SeqCst), 0, "{label}");
            let said = texts(&fixture.events);
            assert!(
                said.iter().all(|text| !text.contains("閉じている")),
                "{label}: {said:?}"
            );
            assert!(said.iter().all(|text| !text.contains("で開ける")), "{label}: {said:?}");
            assert_eq!(
                said.iter()
                    .filter(|text| text.contains("5h のウィンドウが無い"))
                    .count(),
                1,
                "{label}: {said:?}"
            );
            let row = mode_row(&panel, "claude");
            assert_eq!(
                (row.mode, row.note.as_deref(), row.send.window),
                (QuotaSessionMode::Off, Some("5h のウィンドウ無し"), None),
                "{label}"
            );
        }
    }

    #[test]
    fn the_absence_of_a_five_hour_window_is_said_again_after_the_window_has_come_back() {
        let now = evening();
        let mut fixture = fixture(vec![auto(QuotaSessionCli::Claude)], "exit 0");
        let mut panel = claude_without_five_hour(now);
        assert!(!fixture.session.pass(&mut panel, now, false));
        // The window comes back, running: nothing to send, and the row is on again.
        let mut back = running_window(now + MINUTE);
        assert!(!fixture.session.pass(&mut back, now + MINUTE, false));
        assert_eq!(mode_row(&back, "claude").mode, QuotaSessionMode::Auto);
        // And goes again: said a second time.
        let mut gone = claude_without_five_hour(now + 2 * MINUTE);
        assert!(!fixture.session.pass(&mut gone, now + 2 * MINUTE, false));
        let said = texts(&fixture.events);
        assert_eq!(
            said.iter()
                .filter(|text| text.contains("5h のウィンドウが無い"))
                .count(),
            2,
            "{said:?}"
        );
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_scheduled_time_still_fires_when_the_quota_could_not_be_read() {
        let now = evening();
        // The other side of the rule: a card with no readable window is unknown, not absent, and a listed time is an instruction.
        let mut fixture = fixture(
            vec![QuotaSessionPlan {
                cli: QuotaSessionCli::Claude,
                at: Some(vec![17 * 60]),
            }],
            "exit 0",
        );
        let mut panel = closed(now);
        panel.quotas[0].windows = Vec::new();
        assert!(fixture.session.pass(&mut panel, now, false));
        finish(&mut fixture, &mut panel, now);
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 1);
    }
}
