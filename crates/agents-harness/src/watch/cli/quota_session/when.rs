//! When a closed window is opened: whenever it is found closed (automatic), or only at the listed times (scheduled), and what is said about the next one.

use super::command::command_text;
use super::{QuotaSession, Tick};
use crate::msg;
use crate::watch::cli::quota::{no_session_window, window_state};
use crate::watch::core::quota::schedule::{
    ScheduleAction, ScheduledTime, arm_schedule, format_schedule_time, hour_minute_at, minute_of_day_at,
    next_schedule_time, schedule_tick,
};
use crate::watch::core::quota::session::quota_session_to_start;
use crate::watch::core::quota::session_config::{QuotaSessionCli, QuotaSessionPlan};
use crate::watch::core::types::{
    event::Mark,
    quota::{QuotaCard, QuotaSessionWindow},
};

impl QuotaSession {
    /// One CLI, one look. Returns whether a send was started.
    pub(super) fn look_at(
        &mut self,
        plan: &QuotaSessionPlan,
        cards: &[QuotaCard],
        tick: Tick,
        can_start: bool,
    ) -> bool {
        let cli = plan.cli;
        let sending = self.is_sending(cli);
        let state = self.states.entry(cli).or_default();
        let window = window_state(cards, cli, tick.now_ms, state.opened);
        // A window that is running is the answer to whatever went wrong before, whoever opened it.
        if window.is_some_and(|window| window.open) {
            state.forget_failures();
        }
        let first_look = state.installed.is_none();
        let present = *state.installed.get_or_insert_with(|| (self.installed)(cli.name()));
        if first_look && !present {
            // Said once and then let go. A machine with only one of the two CLIs is ordinary, and a line about it every second would bury everything else.
            self.event(
                tick.now_ms,
                Mark::Info,
                msg!(
                    "watch.quota.session.not_installed",
                    "quota: {cli} はインストールされていないので、{cli} の送信は無し",
                    cli = cli.name()
                ),
                None,
            );
        }
        // A quota that was read and holds no five-hour window has nothing to open, so neither mode sends: not the automatic one (a closed window is what it looks for) and not
        // the scheduled one (a listed time would only spend a message). Said once, so the log holds the reason without a line every second; it is said again if the window
        // goes and comes back. An unreadable quota is not this: `window_state` is None for it too, and the scheduled mode still fires on it.
        if present && no_session_window(cards, cli) {
            let state = self.state(cli);
            if !std::mem::replace(&mut state.said_no_window, true) {
                self.event(
                    tick.now_ms,
                    Mark::Info,
                    msg!(
                        "watch.quota.session.no_window",
                        "quota: {cli} の quota に 5h のウィンドウが無い（plan にウィンドウが無い）ので、{cli} の送信は無し",
                        cli = cli.label()
                    ),
                    None,
                );
            }
            return false;
        }
        self.state(cli).said_no_window = false;
        if !present || !can_start {
            // Nothing is decided while another child runs or this one is in flight, and nothing is consumed: the decision is made again on the next pass.
            if !can_start && !sending {
                self.arm_if_new(plan, tick);
            }
            return false;
        }
        match &plan.at {
            None => self.automatic(cli, cards, tick.now_ms),
            Some(times) => self.scheduled(cli, times, window, tick),
        }
    }

    /// A scheduled CLI is armed on the first look, even when nothing can start then, so a time that is already behind is not fired late.
    fn arm_if_new(&mut self, plan: &QuotaSessionPlan, tick: Tick) {
        if let Some(times) = &plan.at {
            let state = self.state(plan.cli);
            if state.fired.is_none() {
                state.fired = Some(arm_schedule(times, tick.now_ms, tick.offset));
            }
        }
    }

    /// Opens it whenever it is closed. Two never run at once: an attempt in flight stops the decision, and a send that worked is remembered as a window that is open.
    fn automatic(&mut self, cli: QuotaSessionCli, cards: &[QuotaCard], now_ms: i64) -> bool {
        let history = self.state(cli).history(false);
        let Some(start) = quota_session_to_start(cards, cli.label(), now_ms, &history) else {
            return false;
        };
        let said = command_text(cli);
        self.event(
            now_ms,
            Mark::Prompt,
            msg!(
                "watch.quota.session.closed",
                "{label} の quota セッションが閉じている（{why}）。{said} で開ける ...",
                label = cli.label(),
                why = start.why,
                said = said
            ),
            None,
        );
        self.send(cli, now_ms)
    }

    /// Opens one only at the listed times.
    fn scheduled(
        &mut self,
        cli: QuotaSessionCli,
        times: &[ScheduledTime],
        window: Option<QuotaSessionWindow>,
        tick: Tick,
    ) -> bool {
        let state = self.state(cli);
        let arming = state.fired.is_none();
        let fired = state
            .fired
            .get_or_insert_with(|| arm_schedule(times, tick.now_ms, tick.offset))
            .clone();
        // With no window to read, the listed time still fires: a schedule is an instruction, and the cost of being wrong is one message, where the cost of skipping is the
        // day's window.
        let action = schedule_tick(
            times,
            &fired,
            tick.now_ms,
            tick.offset,
            window.is_some_and(|window| window.open),
        );
        // Said once at startup, and again after each firing, so the log always holds the answer to "when will it next send something": but not twice for a startup that
        // fires straight away.
        let started = match action {
            ScheduleAction::Idle => {
                if arming {
                    self.say_next(cli, times, tick);
                }
                return false;
            }
            ScheduleAction::Open { at, fired } => {
                self.state(cli).fired = Some(fired);
                self.open_at(cli, at, tick.now_ms)
            }
            ScheduleAction::Skip { at, fired } => {
                self.state(cli).fired = Some(fired);
                self.skip_at(cli, at, window, tick);
                false
            }
        };
        self.say_next(cli, times, tick);
        started
    }

    /// A listed time has come round and the window is closed: sends. Returns whether a child is now running.
    fn open_at(&mut self, cli: QuotaSessionCli, at: ScheduledTime, now_ms: i64) -> bool {
        self.event(
            now_ms,
            Mark::Prompt,
            msg!(
                "watch.quota.session.scheduled_open",
                "quota: {cli} {when} — {said} でウィンドウを開ける ...",
                cli = cli.name(),
                when = format_schedule_time(at),
                said = command_text(cli)
            ),
            None,
        );
        self.send(cli, now_ms)
    }

    /// A listed time has come round and the window is already open: says so and sends nothing. A message cannot reset an open window, so sending one would only spend it.
    fn skip_at(&self, cli: QuotaSessionCli, at: ScheduledTime, window: Option<QuotaSessionWindow>, tick: Tick) {
        let until = match window.and_then(|window| window.closes_at_ms) {
            Some(closes_at_ms) => msg!(
                "watch.quota.session.until",
                " {at} まで",
                at = hour_minute_at(closes_at_ms, tick.offset)
            ),
            None => String::new(),
        };
        self.event(
            tick.now_ms,
            Mark::Info,
            msg!(
                "watch.quota.session.skipped",
                "quota: {cli} {when} — ウィンドウはすでに開いている{until}、送信なし",
                cli = cli.name(),
                when = format_schedule_time(at),
                until = until
            ),
            None,
        );
    }

    /// Says when the next one is due. A time that is not still ahead today is tomorrow's, and the line says so: with one time a day listed, firing at 11:56 and then reading
    /// "next scheduled session 11:56" looks like a mistake rather than like tomorrow.
    fn say_next(&self, cli: QuotaSessionCli, times: &[ScheduledTime], tick: Tick) {
        let Some(next) = next_schedule_time(times, tick.now_ms, tick.offset) else {
            return;
        };
        let tomorrow = if next <= minute_of_day_at(tick.now_ms, tick.offset) {
            msg!("watch.quota.session.tomorrow", "（明日）")
        } else {
            String::new()
        };
        self.event(
            tick.now_ms,
            Mark::Info,
            msg!(
                "watch.quota.session.next",
                "quota: {cli} の次の指定の時刻 {at}{tomorrow}",
                cli = cli.name(),
                at = format_schedule_time(next),
                tomorrow = tomorrow
            ),
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::watch::cli::quota_session::testing::*;
    use crate::watch::core::quota::schedule::ScheduledTime;
    use crate::watch::core::quota::session_config::{QuotaSessionCli, QuotaSessionPlan};
    use crate::watch::core::types::quota::QuotaSessionMode;
    use std::sync::atomic::Ordering;

    #[test]
    fn a_listed_time_sends_once_a_day_and_nothing_between() {
        // 09:00:30 at UTC+9 on the 16th, so the 09:00 minute has not passed when the watch looks.
        let morning = at("2026-09-16T00:00:30Z");
        let plan = QuotaSessionPlan {
            cli: QuotaSessionCli::Claude,
            at: Some(vec![540, 840]),
        };
        let mut fixture = fixture(vec![plan], "exit 0");
        let mut panel = closed(morning);
        assert!(fixture.session.pass(&mut panel, morning, false), "09:00 fires");
        finish(&mut fixture, &mut panel, morning);
        let said = texts(&fixture.events);
        assert!(
            said.iter()
                .any(|text| text.contains("09:00") && text.contains("でウィンドウを開ける")),
            "{said:?}"
        );
        assert!(
            said.iter().any(|text| text.contains("次の指定の時刻 14:00")),
            "{said:?}"
        );
        // Between the listed times a closed window stays closed, and the same time does not fire twice. (The window this watch opened reads open, too.)
        let later = morning + 2 * 60 * MINUTE;
        assert!(!fixture.session.pass(&mut closed(later), later, false));
        // 14:00 the same day fires again; the window opened at 09:00 has ended by then (14:01 is past 09:00:30 + 5 hours).
        let afternoon = at("2026-09-16T05:01:00Z");
        let mut panel = closed(afternoon);
        assert!(fixture.session.pass(&mut panel, afternoon, false), "14:00 fires");
        finish(&mut fixture, &mut panel, afternoon);
        // The next day 09:00 fires again.
        let next_day = at("2026-09-17T00:00:10Z");
        let mut panel = closed(next_day);
        assert!(fixture.session.pass(&mut panel, next_day, false));
        finish(&mut fixture, &mut panel, next_day);
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 3);
        let row = mode_row(&panel, "claude");
        assert_eq!(row.mode, QuotaSessionMode::Manual);
    }

    #[test]
    fn a_listed_time_with_the_window_open_sends_nothing_and_says_so() {
        let morning = at("2026-09-16T00:00:30Z");
        let plan = QuotaSessionPlan {
            cli: QuotaSessionCli::Claude,
            at: Some(vec![540]),
        };
        let mut fixture = fixture(vec![plan], "exit 0");
        let mut panel = running_window(morning);
        assert!(!fixture.session.pass(&mut panel, morning, false));
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 0);
        let said = texts(&fixture.events);
        assert!(
            said.iter()
                .any(|text| text.contains("ウィンドウはすでに開いている") && text.contains("送信なし")),
            "{said:?}"
        );
        // A watch started in the afternoon does not make up the morning.
        let afternoon = at("2026-09-16T06:00:00Z");
        let mut late = fixture_with_times(&[540]);
        assert!(!late.session.pass(&mut closed(afternoon), afternoon, false));
        assert_eq!(late.starts.load(Ordering::SeqCst), 0);
    }

    fn fixture_with_times(times: &[ScheduledTime]) -> Fixture {
        fixture(
            vec![QuotaSessionPlan {
                cli: QuotaSessionCli::Claude,
                at: Some(times.to_vec()),
            }],
            "exit 0",
        )
    }
}
