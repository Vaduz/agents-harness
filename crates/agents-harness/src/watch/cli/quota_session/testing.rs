//! The shared material of the tests of the quota send: a panel whose windows are open or spent, a session whose "CLI" is a script, and the waits and reads the tests share.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use super::QuotaSession;
use crate::iso;
use crate::process;
use crate::watch::core::quota::session_config::{QuotaSessionCli, QuotaSessionPlan};
use crate::watch::core::section::Update;
use crate::watch::core::types::{
    panel::WatchPanel,
    quota::{QuotaCard, QuotaSessionModeRow, QuotaWindowView},
};

pub(super) const MINUTE: i64 = 60_000;

pub(super) fn at(text: &str) -> i64 {
    iso::parse(text).unwrap()
}

/// 17:00 at UTC+9.
pub(super) fn evening() -> i64 {
    at("2026-09-16T08:00:00Z")
}

fn card(label: &str, resets_at_ms: Option<i64>, now_ms: i64) -> QuotaCard {
    let mut card = crate::test_support::quota_card();
    card.label = label.to_string();
    card.windows = vec![QuotaWindowView {
        name: "5h".to_string(),
        used_percent: 10.0,
        resets_at_ms,
    }];
    card.fetched_at_ms = Some(now_ms);
    card
}

/// A panel whose Claude and Codex windows are both spent at `now_ms`.
fn panel_with(now_ms: i64, resets_at_ms: Option<i64>) -> WatchPanel {
    let mut panel = WatchPanel::empty(now_ms, now_ms, None);
    panel.quotas = vec![
        card("Claude", resets_at_ms, now_ms),
        card("Codex", resets_at_ms, now_ms),
    ];
    panel
}

pub(super) fn closed(now_ms: i64) -> WatchPanel {
    panel_with(now_ms, Some(now_ms - MINUTE))
}

/// A panel whose Claude card was read and holds only the weekly windows (`7d` and `Fable 7d`), the shape measured on 2026-11-01 for a plan with no five-hour window; Codex's
/// card is spent as in `closed`.
pub(super) fn claude_without_five_hour(now_ms: i64) -> WatchPanel {
    let mut panel = closed(now_ms);
    panel.quotas[0].plan = Some("Max 20x".to_string());
    panel.quotas[0].windows = ["7d", "Fable 7d"]
        .iter()
        .map(|name| QuotaWindowView {
            name: name.to_string(),
            used_percent: 20.0,
            resets_at_ms: Some(now_ms + 3 * 24 * 60 * MINUTE),
        })
        .collect();
    panel
}

pub(super) fn running_window(now_ms: i64) -> WatchPanel {
    panel_with(now_ms, Some(now_ms + 120 * MINUTE))
}

pub(super) struct Fixture {
    pub(super) session: QuotaSession,
    pub(super) events: Receiver<Update>,
    pub(super) starts: Arc<AtomicUsize>,
}

/// A session whose "CLI" is `script` run by `sh`, so the table needs no real claude or codex. `starts` counts how many times a child was started.
pub(super) fn fixture(plans: Vec<QuotaSessionPlan>, script: &'static str) -> Fixture {
    let (updates, events) = mpsc::channel();
    let starts = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&starts);
    let mut session = QuotaSession::new(plans, std::env::temp_dir(), updates);
    session.fixed_offset = Some(9 * 60);
    session.installed = Box::new(|_| true);
    session.start = Box::new(move |_, _, lines| {
        counter.fetch_add(1, Ordering::SeqCst);
        process::background::stream(Command::new("sh").args(["-c", script]), lines)
    });
    Fixture {
        session,
        events,
        starts,
    }
}

pub(super) fn auto(cli: QuotaSessionCli) -> QuotaSessionPlan {
    QuotaSessionPlan { cli, at: None }
}

pub(super) fn texts(events: &Receiver<Update>) -> Vec<String> {
    events
        .try_iter()
        .filter_map(|update| match update {
            Update::Event(event) => Some(event.text),
            _ => None,
        })
        .collect()
}

/// Passes at `now_ms` until the send in flight has ended (the child is real, so this waits in real time).
pub(super) fn finish(fixture: &mut Fixture, panel: &mut WatchPanel, now_ms: i64) {
    let until = Instant::now() + crate::test_support::EVENT_LIMIT;
    while fixture.session.sending() {
        assert!(Instant::now() < until, "the send did not end");
        thread::sleep(Duration::from_millis(20));
        fixture.session.pass(panel, now_ms, false);
    }
}

pub(super) fn mode_row(panel: &WatchPanel, cli: &str) -> QuotaSessionModeRow {
    panel.quota_sessions.iter().find(|row| row.cli == cli).unwrap().clone()
}
