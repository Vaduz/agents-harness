//! A send in flight: starting the child, collecting its output and its end, and counting the failures.

use std::sync::mpsc::{self, Receiver};

use super::QuotaSession;
use super::command::command_text;
use crate::msg;
use crate::process::background::{Line, STOP_GRACE, Streaming};
use crate::watch::core::output_cap::{MAX_OUTPUT_LINES, OutputTally};
use crate::watch::core::quota::session::{OpenedWindow, QUOTA_SESSION_RETRY_MS, QUOTA_WINDOW_MS};
use crate::watch::core::quota::session_config::QuotaSessionCli;
use crate::watch::core::types::{
    event::{Mark, Tone},
    quota::{QuotaFailureKind, QuotaSessionFailure},
};

/// One message is all this is, so a short wait is enough. Giving up costs nothing: the quota is read again on the next pass.
const SEND_TIMEOUT_MS: i64 = 2 * 60_000;

/// A send in flight.
pub(super) struct Running {
    cli: QuotaSessionCli,
    streaming: Streaming,
    lines: Receiver<Line>,
    started_ms: i64,
    said: String,
    tally: OutputTally,
}

impl QuotaSession {
    /// Whether the send in flight is this CLI's.
    pub(super) fn is_sending(&self, cli: QuotaSessionCli) -> bool {
        self.running.as_ref().is_some_and(|running| running.cli == cli)
    }

    /// Turns the lines a running send has written so far into events, up to `MAX_OUTPUT_LINES`.
    fn take_lines(&self, running: &mut Running, now_ms: i64) {
        while let Ok(line) = running.lines.try_recv() {
            if running.tally.admit() {
                self.event(now_ms, Mark::Info, format!("  {}", line.text), Some(Tone::Dim));
            } else if running.tally.dropped == 1 {
                self.event(
                    now_ms,
                    Mark::Info,
                    msg!(
                        "watch.quota.session.output_cut",
                        "  （出力は {limit} 行で切った）",
                        limit = MAX_OUTPUT_LINES
                    ),
                    Some(Tone::Dim),
                );
            }
        }
    }

    /// Reads what a running send wrote and, when it has ended or run out of time, records how it went.
    pub(super) fn collect(&mut self, now_ms: i64) {
        let Some(mut running) = self.running.take() else { return };
        self.take_lines(&mut running, now_ms);
        let took_ms = now_ms - running.started_ms;
        let ended = running.streaming.try_wait();
        if ended.is_some() {
            // The reader threads are finished (`try_wait` waits for them), so the last lines they sent are in the channel only now: the read above may have run before them, and
            // the end must not be recorded until every line is an event.
            self.take_lines(&mut running, now_ms);
        }
        let outcome = match ended {
            Some(Some(0)) => Some(Ok(())),
            Some(Some(code)) => Some(Err((
                QuotaFailureKind::Exited(i64::from(code)),
                msg!(
                    "watch.quota.session.exited",
                    "終了コード {code} で終わった",
                    code = code
                ),
            ))),
            Some(None) => Some(Err((
                QuotaFailureKind::Other,
                msg!("watch.quota.session.signalled", "シグナルで終了した"),
            ))),
            None if took_ms >= SEND_TIMEOUT_MS => {
                running.streaming.stop(STOP_GRACE);
                self.take_lines(&mut running, now_ms);
                Some(Err((
                    QuotaFailureKind::TimedOut,
                    msg!("watch.quota.session.timed_out", "タイムアウト"),
                )))
            }
            None => None,
        };
        let Some(outcome) = outcome else {
            self.running = Some(running);
            return;
        };
        let took = format!("{:.1}s", took_ms as f64 / 1_000.0);
        let state = self.state(running.cli);
        match outcome {
            Ok(()) => {
                // The window is believed from the clock, not from the figures: those are cached for up to a minute and the endpoint lags, and sending again in that gap
                // is the whole bug.
                state.opened = Some(OpenedWindow {
                    at_ms: running.started_ms,
                    resets_at_ms: running.started_ms + QUOTA_WINDOW_MS,
                });
                state.forget_failures();
                state.last_failure = None;
                self.event(
                    now_ms,
                    Mark::Step,
                    msg!(
                        "watch.quota.session.done",
                        "{said} が終わった {took}",
                        said = running.said,
                        took = took
                    ),
                    None,
                );
            }
            Err((kind, detail)) => {
                self.event(
                    now_ms,
                    Mark::Error,
                    msg!(
                        "watch.quota.session.failed",
                        "{said} が失敗 {took}: {detail}",
                        said = running.said,
                        took = took,
                        detail = detail
                    ),
                    None,
                );
                self.note_failure(running.cli, running.started_ms, kind, detail);
            }
        }
    }

    /// Writes down a failed attempt, and says once when there will be no more of them. Timed from **when the attempt started**, not from when its answer came back.
    fn note_failure(&mut self, cli: QuotaSessionCli, at_ms: i64, kind: QuotaFailureKind, detail: String) {
        let state = self.state(cli);
        state.failures += 1;
        state.last_failure = Some(QuotaSessionFailure { at_ms, detail, kind });
        let capped = state.gave_up();
        state.retry_at_ms = if capped {
            None
        } else {
            Some(at_ms + QUOTA_SESSION_RETRY_MS)
        };
        let say_gave_up = capped && !state.said_gave_up;
        let failures = state.failures;
        if say_gave_up {
            state.said_gave_up = true;
            // Said once. The failure itself is already one line per attempt; this is the line that explains the silence that follows it.
            self.event(
                at_ms,
                Mark::Warn,
                msg!(
                    "watch.quota.session.gave_up",
                    "quota: {cli} が {failures} 回続けて失敗。ウィンドウが開くまで何もしない",
                    cli = cli.name(),
                    failures = failures
                ),
                None,
            );
        }
    }

    /// Starts the send. Returns whether a child is now running. A child that cannot be started is a failure like any other.
    pub(super) fn send(&mut self, cli: QuotaSessionCli, now_ms: i64) -> bool {
        self.state(cli).sent_at_ms = Some(now_ms);
        let (sender, lines) = mpsc::channel();
        match (self.start)(cli, &self.cwd.clone(), sender) {
            Ok(streaming) => {
                self.running = Some(Running {
                    cli,
                    streaming,
                    lines,
                    started_ms: now_ms,
                    said: command_text(cli),
                    tally: OutputTally::default(),
                });
                true
            }
            Err(error) => {
                let said = command_text(cli);
                self.event(
                    now_ms,
                    Mark::Error,
                    msg!(
                        "watch.quota.session.not_started",
                        "{said} を起動できなかった: {detail}",
                        said = said,
                        detail = error.to_string()
                    ),
                    None,
                );
                self.note_failure(cli, now_ms, QuotaFailureKind::Other, error.to_string());
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::cli::quota_session::testing::*;
    use crate::watch::core::quota::session_mode::quota_session_line;
    use std::io;
    use std::sync::atomic::Ordering;

    #[test]
    fn a_failing_cli_is_retried_ten_minutes_apart_and_given_up_on_after_three() {
        let mut now = evening();
        let mut fixture = fixture(vec![auto(QuotaSessionCli::Claude)], "echo broken; exit 3");
        let mut starts = Vec::new();
        for step in 0..6 {
            let mut panel = closed(now);
            let started = fixture.session.pass(&mut panel, now, false);
            starts.push(started);
            finish(&mut fixture, &mut panel, now);
            let row = mode_row(&panel, "claude");
            if step == 0 {
                // After the first failure: the reason is on the row, and the next attempt is owed ten minutes from the start.
                assert_eq!(
                    row.send.last_failure.as_ref().map(|failure| failure.detail.as_str()),
                    Some("終了コード 3 で終わった")
                );
                assert_eq!(row.send.retry_at_ms, Some(now + 10 * MINUTE));
                // Not due yet: the next look sends nothing.
                assert!(
                    !fixture
                        .session
                        .pass(&mut closed(now + 5 * MINUTE), now + 5 * MINUTE, false)
                );
            }
            now += 11 * MINUTE;
        }
        // Three attempts, then nothing more however much later.
        assert_eq!(starts, [true, true, true, false, false, false]);
        assert_eq!(fixture.starts.load(Ordering::SeqCst), 3);
        let said = texts(&fixture.events);
        let gave_up = said.iter().filter(|text| text.contains("3 回続けて失敗")).count();
        assert_eq!(gave_up, 1, "said once: {said:?}");
        let mut panel = closed(now);
        fixture.session.pass(&mut panel, now, false);
        let row = mode_row(&panel, "claude");
        assert!(row.send.gave_up && row.send.retry_at_ms.is_none());
        // A window that reads open is the answer to whatever went wrong: the count starts again.
        let mut open = running_window(now);
        fixture.session.pass(&mut open, now, false);
        assert!(!mode_row(&open, "claude").send.gave_up);
        assert!(
            fixture
                .session
                .pass(&mut closed(now + 6 * 60 * MINUTE), now + 6 * 60 * MINUTE, false)
        );
        finish(&mut fixture, &mut closed(now), now);
    }

    #[test]
    fn a_child_that_cannot_be_started_is_a_failure_like_any_other() {
        let now = evening();
        let mut fixture = fixture(vec![auto(QuotaSessionCli::Claude)], "exit 0");
        fixture.session.start = Box::new(|_, _, _| Err(io::Error::from(io::ErrorKind::NotFound)));
        let mut panel = closed(now);
        assert!(!fixture.session.pass(&mut panel, now, false));
        let row = mode_row(&panel, "claude");
        assert_eq!(row.send.last_failure.map(|failure| failure.at_ms), Some(now));
        assert_eq!(row.send.retry_at_ms, Some(now + 10 * MINUTE));
        assert!(
            texts(&fixture.events)
                .iter()
                .any(|text| text.contains("を起動できなかった"))
        );
    }

    #[test]
    fn a_send_that_runs_too_long_is_stopped() {
        let now = evening();
        let mut fixture = fixture(vec![auto(QuotaSessionCli::Claude)], "sleep 30");
        let mut panel = closed(now);
        assert!(fixture.session.pass(&mut panel, now, false));
        // Two minutes later by the watch's clock, the child is stopped and the attempt is a failure.
        fixture.session.pass(&mut panel, now + SEND_TIMEOUT_MS, false);
        assert!(!fixture.session.sending());
        let row = mode_row(&panel, "claude");
        assert_eq!(
            row.send.last_failure.map(|failure| failure.detail),
            Some("タイムアウト".to_string())
        );
    }

    /// The words under the service row for the failure `fixture` produces, as the row shows them after one attempt at `now_ms + after_ms`.
    fn failure_line(mut fixture: Fixture, now: i64, after_ms: i64) -> String {
        let mut panel = closed(now);
        fixture.session.pass(&mut panel, now, false);
        if after_ms > 0 {
            fixture.session.pass(&mut panel, now + after_ms, false);
        }
        finish(&mut fixture, &mut panel, now + after_ms);
        let row = mode_row(&panel, "claude");
        quota_session_line(&row, now + after_ms, 9 * 60)
    }

    #[test]
    fn the_mode_line_names_an_exit_code_and_a_timeout_in_the_display_language() {
        let now = evening();
        // Failing example (the pair of the two below): the exit code is named by what the failure is, so the line says `終了 3` and not the first twelve characters of the sentence
        // that the log holds.
        let exited = failure_line(fixture(vec![auto(QuotaSessionCli::Claude)], "exit 3"), now, 0);
        assert!(exited.contains("（終了 3）"), "{exited}");
        // Passing examples: a send that runs too long is named, and a child that cannot be started keeps the operating system's words, cut.
        let timed_out = failure_line(
            fixture(vec![auto(QuotaSessionCli::Claude)], "sleep 30"),
            now,
            SEND_TIMEOUT_MS,
        );
        assert!(timed_out.contains("（タイムアウト）"), "{timed_out}");
        let mut missing = fixture(vec![auto(QuotaSessionCli::Claude)], "exit 0");
        missing.session.start = Box::new(|_, _, _| Err(io::Error::from(io::ErrorKind::NotFound)));
        let not_started = failure_line(missing, now, 0);
        assert!(not_started.contains("（entity not …）"), "{not_started}");
    }
}
