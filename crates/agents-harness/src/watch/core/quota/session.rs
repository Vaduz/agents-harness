//! Whether the **five-hour session window is open**, and whether to open it. Pure: no filesystem, no process, no clock (the time is passed in).
//!
//! The window opens with the first message and closes five hours later. While nobody sends anything it stays shut, and the next message opens it, so time spent with
//! it closed is **windows lost from the day's allowance**. A watcher that runs for half a day or more can notice it is shut and send one message to open it.
//!
//! **The two backends report a shut window differently**, which is the whole difficulty. Measured on 2026-09-16 against both:
//!
//! - **Claude** gives a fixed boundary. A closed window shows a reset time that has passed (`reset 0min ago`), or none at all, and an open one shows the boundary it
//!   will end at.
//! - **Codex** gives no boundary until a window is running. With nothing open it reports `0%` used and a reset time of **exactly five hours from now**, which moves
//!   with the clock: two readings 85 seconds apart came back 85 seconds apart. One message froze it.
//!
//! So a reset time in the future does **not** mean the window is open, and the usage percentage says nothing either (one `hi` rounds to 0%). What separates the two
//! is how far ahead the reset is: a running window ends less than five hours from now, and Codex's "nothing is running" shape is five hours to the second.

use crate::msg;
use crate::watch::core::quota::window::FIVE_HOUR_NAME;
use crate::watch::core::types::quota::{QuotaCard, QuotaWindowView};

/// How long a window lasts once it is open.
pub const QUOTA_WINDOW_MS: i64 = 5 * 60 * 60_000;

/// How close to a full window a reset time may be and still count as "no window running".
///
/// Measured rather than guessed: Codex's reset came back 1.6 seconds short of five hours from the moment the answer was received, which is the round trip. Thirty
/// seconds covers that and a clock that disagrees with the server's by a few, and is far short of anything a running window looks like. A window opened half a
/// minute ago is the only thing this can mistake, and the record of what this watch opened covers exactly that case.
const NOT_STARTED_TOLERANCE_MS: i64 = 30_000;

/// The shortest gap before trying again **after a send that failed**. A send that worked is never retried: the window it opened is remembered instead.
pub const QUOTA_SESSION_RETRY_MS: i64 = 10 * 60_000;

/// How many failures in a row before giving up until the window changes. Ten minutes apart, so this is half an hour of trying: a CLI that has failed three times
/// is not going to work on the fourth, and the log would fill with it for the rest of the day.
pub const QUOTA_SESSION_MAX_FAILURES: u32 = 3;

/// The **shape** in which a window looked closed, which becomes the reason in the event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClosedShape {
    NoReset,
    ResetPassed,
    NotStarted,
}

/// The record of a window **this watch opened**.
///
/// It does not wait for the quota to agree. The figures are cached for up to a minute and the endpoint itself lags, so for a while after a message the window still
/// reads as shut; sending again then is exactly the bug this exists to prevent. `resets_at_ms` starts as the clock says (five hours from the send), and a reading is
/// believed over it only once one shows a window that is genuinely running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenedWindow {
    /// When the message that opened it was sent.
    pub at_ms: i64,
    /// When that window ends.
    pub resets_at_ms: i64,
}

/// The shape in which a window looks closed, or None when it is open. A card with **no** five-hour window is not a shape of this: it is decided before this is asked
/// (→ `SessionWindow::Absent`).
///
/// `fetched_at_ms` is when the figures were read, which is what the reset time is relative to. Passing `now_ms` for it would read a minute-old cache as a window that
/// has already run for a minute.
fn closed_shape(window: &QuotaWindowView, now_ms: i64, fetched_at_ms: Option<i64>) -> Option<ClosedShape> {
    let Some(resets_at_ms) = window.resets_at_ms else {
        return Some(ClosedShape::NoReset);
    };
    if resets_at_ms <= now_ms {
        return Some(ClosedShape::ResetPassed);
    }
    // Five hours to the second ahead of the moment it was read: nothing is running yet.
    if resets_at_ms - fetched_at_ms.unwrap_or(now_ms) >= QUOTA_WINDOW_MS - NOT_STARTED_TOLERANCE_MS {
        return Some(ClosedShape::NotStarted);
    }
    None
}

/// Whether the window is open: the figures say so, **or** this watch opened one that has not ended yet and the figures have not caught up.
pub fn quota_session_open(
    window: &QuotaWindowView,
    now_ms: i64,
    fetched_at_ms: Option<i64>,
    opened: Option<OpenedWindow>,
) -> bool {
    if closed_shape(window, now_ms, fetched_at_ms).is_none() {
        return true;
    }
    opened.is_some_and(|opened| opened.resets_at_ms > now_ms)
}

/// The five-hour window of a card, or None when it has none.
fn session_window(card: &QuotaCard) -> Option<&QuotaWindowView> {
    card.windows.iter().find(|window| window.name == FIVE_HOUR_NAME)
}

/// What the cards say about one backend's five-hour window. **Three answers, because they call for three different things.**
///
/// - `Unread`: no card, or a card none of whose windows could be read. An unreadable window and a closed one look the same, so nothing is decided (the answer when it is
///   unknown is no), and a scheduled send still fires: a schedule is an instruction.
/// - `Absent`: the card was read, it has windows, and **none is called five hours**. The plan has no such window (measured on 2026-11-01: Claude's `Max 20x` card held only
///   `7d` and `Fable 7d`), so there is nothing to open and a message would only be spent. Neither mode sends.
/// - `Present`: the window to decide from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SessionWindow<'a> {
    Unread,
    Absent,
    Present(&'a QuotaWindowView),
}

/// The five-hour window of one backend among the cards: the shape every decision about opening a window starts from, whichever CLI it is about.
pub fn session_window_of<'a>(cards: &'a [QuotaCard], label: &str) -> SessionWindow<'a> {
    let Some(card) = cards.iter().find(|card| card.label == label) else {
        return SessionWindow::Unread;
    };
    if card.windows.is_empty() {
        return SessionWindow::Unread;
    }
    match session_window(card) {
        Some(window) => SessionWindow::Present(window),
        None => SessionWindow::Absent,
    }
}

/// When the figures behind a backend's card were read, or None where it has no card.
pub fn session_fetched_at(cards: &[QuotaCard], label: &str) -> Option<i64> {
    cards.iter().find(|card| card.label == label)?.fetched_at_ms
}

/// One line of **evidence** for reading it as closed, kept in the event log so that a decision nobody was there to watch can be checked afterwards.
fn why_closed(shape: ClosedShape, window: &QuotaWindowView, now_ms: i64) -> String {
    let used = format!("{}", window.used_percent.round());
    match shape {
        ClosedShape::NoReset => msg!(
            "watch.quota.why.no_reset",
            "5h のウィンドウにリセット時刻が無い（使用 {used}%）",
            used = used
        ),
        ClosedShape::NotStarted => msg!(
            "watch.quota.why.not_started",
            "5h のウィンドウはまだ始まっていない（使用 {used}%）",
            used = used
        ),
        ClosedShape::ResetPassed => {
            let minutes = ((now_ms - window.resets_at_ms.unwrap_or(now_ms)) as f64 / 60_000.0).round() as i64;
            msg!(
                "watch.quota.why.reset_passed",
                "5h のウィンドウは {minutes} 分前にリセットされた（使用 {used}%）",
                minutes = minutes,
                used = used
            )
        }
    }
}

/// What the watcher has done about one CLI so far, as the decision needs it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuotaSessionHistory {
    /// The window this watch opened, or None when it has opened none that is still running.
    pub opened: Option<OpenedWindow>,
    /// Failures in a row. Reset by a window that reads open, whoever opened it.
    pub failures: u32,
    /// When the next attempt after a failure is due, or None when none is owed.
    pub retry_at_ms: Option<i64>,
    /// True while an attempt is in flight. Nothing is decided while one is.
    pub sending: bool,
}

/// What comes back when the answer is yes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaSessionStart {
    /// The line of evidence to put in the event.
    pub why: String,
    /// What to remember **if the send works**, so the same window is never opened twice.
    pub opened: OpenedWindow,
}

/// Whether to open the session window now, or None for no. `label` is the backend whose window it is (`Claude`, `Codex`), so one decision serves both CLIs.
///
/// With no card, or a card whose windows could not be read at all, nothing is decided: an unreadable window and a closed one are indistinguishable, and **the answer
/// when it is unknown is no**. A card that was read and has **no five-hour window** is no as well, for the opposite reason: it is known, and there is nothing to open.
pub fn quota_session_to_start(
    cards: &[QuotaCard],
    label: &str,
    now_ms: i64,
    history: &QuotaSessionHistory,
) -> Option<QuotaSessionStart> {
    let SessionWindow::Present(window) = session_window_of(cards, label) else {
        return None;
    };
    if history.sending {
        return None;
    }
    let shape = closed_shape(window, now_ms, session_fetched_at(cards, label))?;
    // One send per window, by construction: what this watch opened is believed before the figures.
    if history.opened.is_some_and(|opened| opened.resets_at_ms > now_ms) {
        return None;
    }
    if history.failures >= QUOTA_SESSION_MAX_FAILURES {
        return None;
    }
    if history.retry_at_ms.is_some_and(|retry_at_ms| now_ms < retry_at_ms) {
        return None;
    }
    Some(QuotaSessionStart {
        why: why_closed(shape, window, now_ms),
        opened: OpenedWindow {
            at_ms: now_ms,
            resets_at_ms: now_ms + QUOTA_WINDOW_MS,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso;

    fn now() -> i64 {
        iso::parse("2026-09-16T17:00:00+09:00").unwrap()
    }
    const MINUTE: i64 = 60_000;

    fn window(used_percent: f64, resets_at_ms: Option<i64>) -> QuotaWindowView {
        QuotaWindowView {
            name: "5h".to_string(),
            used_percent,
            resets_at_ms,
        }
    }

    fn running() -> QuotaWindowView {
        window(26.0, Some(now() + 120 * MINUTE))
    }
    fn not_started() -> QuotaWindowView {
        window(0.0, Some(now() + QUOTA_WINDOW_MS))
    }
    fn spent() -> QuotaWindowView {
        window(37.0, Some(now() - MINUTE))
    }

    #[test]
    fn the_shape_a_window_looks_closed_in() {
        // The rows the whole rule exists for: the two backends' different shapes for a window that is not running (measured on 2026-09-16).
        type Case = (&'static str, QuotaWindowView, Option<i64>, Option<ClosedShape>);
        let cases: Vec<Case> = vec![
            (
                "a window with no reset time",
                window(0.0, None),
                Some(now()),
                Some(ClosedShape::NoReset),
            ),
            (
                "Claude's spent window",
                spent(),
                Some(now()),
                Some(ClosedShape::ResetPassed),
            ),
            (
                "Codex with nothing running: five hours ahead, 0% used",
                not_started(),
                Some(now()),
                Some(ClosedShape::NotStarted),
            ),
            (
                "the same, a round trip short of five hours",
                window(0.0, Some(now() + QUOTA_WINDOW_MS - 1_600)),
                Some(now()),
                Some(ClosedShape::NotStarted),
            ),
            (
                // The row that says why the reset is measured from when the figures were read: a minute-old cache of Codex's shape says
                // "five hours from a minute ago", which against the current time reads as a window that has run for a minute.
                "the same, read from a cache a minute old",
                window(0.0, Some(now() - MINUTE + QUOTA_WINDOW_MS)),
                Some(now() - MINUTE),
                Some(ClosedShape::NotStarted),
            ),
            ("a window running with two hours to go", running(), Some(now()), None),
            (
                // The percentage decides nothing: one `hi` rounds to zero.
                "a window running with nothing used",
                window(0.0, Some(now() + 240 * MINUTE)),
                Some(now()),
                None,
            ),
            (
                "a window running and nearly full",
                window(98.0, Some(now() + MINUTE)),
                Some(now()),
                None,
            ),
        ];
        for (name, window, fetched_at_ms, want) in cases {
            assert_eq!(closed_shape(&window, now(), fetched_at_ms), want, "{name}");
        }
        // Without the time the figures were read, the current time stands in; figures old enough to have drifted then read as open.
        assert_eq!(closed_shape(&not_started(), now(), None), Some(ClosedShape::NotStarted));
        assert_eq!(
            closed_shape(&window(0.0, Some(now() - MINUTE + QUOTA_WINDOW_MS)), now(), None),
            None
        );
    }

    #[test]
    fn a_window_is_open_when_the_figures_say_so_or_this_watch_opened_one() {
        let opened = OpenedWindow {
            at_ms: now() - MINUTE,
            resets_at_ms: now() - MINUTE + QUOTA_WINDOW_MS,
        };
        assert!(quota_session_open(&running(), now(), Some(now()), None));
        assert!(!quota_session_open(&not_started(), now(), Some(now()), None));
        // The figures are cached for up to a minute and the endpoint lags behind the message: the window this watch opened is believed until the clock says it ended.
        assert!(quota_session_open(&not_started(), now(), Some(now()), Some(opened)));
        let over = OpenedWindow {
            at_ms: now() - QUOTA_WINDOW_MS - MINUTE,
            resets_at_ms: now() - MINUTE,
        };
        assert!(!quota_session_open(&not_started(), now(), Some(now()), Some(over)));
    }

    fn card(windows: Vec<QuotaWindowView>, fetched_at_ms: Option<i64>) -> Vec<QuotaCard> {
        let mut card = crate::test_support::quota_card();
        card.plan = Some("Max 5x".to_string());
        card.windows = windows;
        card.fetched_at_ms = fetched_at_ms;
        vec![card]
    }

    fn ask(windows: Vec<QuotaWindowView>, history: QuotaSessionHistory) -> Option<QuotaSessionStart> {
        quota_session_to_start(&card(windows, Some(now())), "Claude", now(), &history)
    }

    #[test]
    fn a_send_is_decided_from_the_window_and_what_was_done_before() {
        let clean = QuotaSessionHistory::default();
        let opened_running = OpenedWindow {
            at_ms: now() - MINUTE,
            resets_at_ms: now() + QUOTA_WINDOW_MS - MINUTE,
        };
        let opened_over = OpenedWindow {
            at_ms: now() - QUOTA_WINDOW_MS,
            resets_at_ms: now() - MINUTE,
        };
        let cases: Vec<(&str, Vec<QuotaWindowView>, QuotaSessionHistory, bool)> = vec![
            ("Claude's window has been spent", vec![spent()], clean, true),
            ("the window has no reset time", vec![window(0.0, None)], clean, true),
            ("Codex's shape with nothing running", vec![not_started()], clean, true),
            ("a window is running", vec![running()], clean, false),
            (
                "a window is running with nothing used",
                vec![window(0.0, Some(now() + 240 * MINUTE))],
                clean,
                false,
            ),
            (
                // Once per window, by construction: four messages went into one window overnight before this existed.
                "this watch opened a window that is still running",
                vec![not_started()],
                QuotaSessionHistory {
                    opened: Some(opened_running),
                    ..clean
                },
                false,
            ),
            (
                "the window this watch opened has ended",
                vec![spent()],
                QuotaSessionHistory {
                    opened: Some(opened_over),
                    ..clean
                },
                true,
            ),
            (
                "an attempt is already in flight",
                vec![spent()],
                QuotaSessionHistory { sending: true, ..clean },
                false,
            ),
            (
                "a failed attempt is not due to be retried yet",
                vec![spent()],
                QuotaSessionHistory {
                    failures: 1,
                    retry_at_ms: Some(now() + MINUTE),
                    ..clean
                },
                false,
            ),
            (
                "the retry is due",
                vec![spent()],
                QuotaSessionHistory {
                    failures: 1,
                    retry_at_ms: Some(now() - MINUTE),
                    ..clean
                },
                true,
            ),
            (
                // Ten minutes apart, so this is half an hour of trying.
                "too many have failed in a row",
                vec![spent()],
                QuotaSessionHistory {
                    failures: QUOTA_SESSION_MAX_FAILURES,
                    ..clean
                },
                false,
            ),
        ];
        for (name, windows, history, send) in cases {
            assert_eq!(ask(windows, history).is_some(), send, "{name}");
        }
    }

    fn weekly(name: &str) -> QuotaWindowView {
        QuotaWindowView {
            name: name.to_string(),
            used_percent: 12.0,
            resets_at_ms: Some(now() + 3 * 24 * 60 * MINUTE),
        }
    }

    fn codex_card(windows: Vec<QuotaWindowView>) -> Vec<QuotaCard> {
        let mut cards = card(windows, Some(now()));
        cards[0].label = "Codex".to_string();
        cards
    }

    #[test]
    fn an_unknown_window_is_never_a_reason_to_send() {
        let clean = QuotaSessionHistory::default();
        // Failing examples: no card at all, and a card whose windows could not be read. An unreadable window and a closed one look the same, and the answer is no.
        assert_eq!(quota_session_to_start(&[], "Claude", now(), &clean), None);
        assert_eq!(ask(Vec::new(), clean), None);
        // Another backend's card is not this one's.
        assert_eq!(
            quota_session_to_start(&card(vec![spent()], Some(now())), "Codex", now(), &clean),
            None
        );
    }

    #[test]
    fn a_card_with_no_five_hour_window_has_nothing_to_open() {
        let clean = QuotaSessionHistory::default();
        // The card measured on 2026-11-01 (Claude, plan `Max 20x`): readable, with `7d` and `Fable 7d` and no `5h`. Closed is not what this is; there is no window to open, so
        // no history of failures or of sends changes the answer either.
        let only_weekly = || vec![weekly("7d"), weekly("Fable 7d")];
        assert_eq!(ask(only_weekly(), clean), None);
        assert_eq!(
            ask(
                only_weekly(),
                QuotaSessionHistory {
                    failures: 1,
                    retry_at_ms: Some(now() - MINUTE),
                    ..clean
                }
            ),
            None
        );
        assert_eq!(
            quota_session_to_start(&codex_card(only_weekly()), "Codex", now(), &clean),
            None,
            "Codex with only a weekly window is the same case"
        );
        // Passing examples: the same card with a five-hour window in it still decides from that window, for either backend, whichever place it has in the card.
        let with_five_hour = |mut windows: Vec<QuotaWindowView>, five_hour: QuotaWindowView| {
            windows.insert(1, five_hour);
            windows
        };
        assert!(ask(with_five_hour(only_weekly(), spent()), clean).is_some());
        assert!(ask(with_five_hour(only_weekly(), running()), clean).is_none());
        assert!(
            quota_session_to_start(&codex_card(vec![spent(), weekly("7d")]), "Codex", now(), &clean).is_some(),
            "Codex's spent window still opens"
        );
        assert!(
            quota_session_to_start(&codex_card(vec![not_started(), weekly("7d")]), "Codex", now(), &clean).is_some(),
            "Codex's shape with nothing running still opens"
        );
    }

    #[test]
    fn the_start_remembers_a_window_five_hours_from_the_send() {
        assert_eq!(
            ask(vec![spent()], QuotaSessionHistory::default()).unwrap().opened,
            OpenedWindow {
                at_ms: now(),
                resets_at_ms: now() + QUOTA_WINDOW_MS
            }
        );
    }

    #[test]
    fn the_evidence_for_each_shape_goes_in_the_event() {
        let why = |windows: Vec<QuotaWindowView>| ask(windows, QuotaSessionHistory::default()).unwrap().why;
        assert_eq!(
            why(vec![spent()]),
            "5h のウィンドウは 1 分前にリセットされた（使用 37%）"
        );
        assert_eq!(
            why(vec![window(4.0, None)]),
            "5h のウィンドウにリセット時刻が無い（使用 4%）"
        );
        assert_eq!(
            why(vec![not_started()]),
            "5h のウィンドウはまだ始まっていない（使用 0%）"
        );
    }

    #[test]
    fn the_window_and_the_read_time_are_found_by_backend() {
        let cards = card(vec![window(10.0, None)], Some(7));
        assert_eq!(
            session_window_of(&cards, "Claude"),
            SessionWindow::Present(&window(10.0, None))
        );
        assert_eq!(session_fetched_at(&cards, "Claude"), Some(7));
        assert_eq!(session_window_of(&cards, "Codex"), SessionWindow::Unread);
        assert_eq!(session_fetched_at(&cards, "Codex"), None);
        assert_eq!(
            session_window_of(&card(Vec::new(), None), "Claude"),
            SessionWindow::Unread
        );
        // Read, with windows, and none of them five hours: not the same as unread.
        assert_eq!(
            session_window_of(&card(vec![weekly("7d"), weekly("Fable 7d")], Some(7)), "Claude"),
            SessionWindow::Absent
        );
    }
}
