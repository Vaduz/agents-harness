//! The quota section: the usage windows of a backend, and how the quota-opening session is set up for each CLI and what it has done.

use serde_json::{Value, json};

/// One usage window (a five-hour window, a weekly window).
#[derive(Clone, Debug, PartialEq)]
pub struct QuotaWindowView {
    pub name: String,
    pub used_percent: f64,
    /// When it resets (epoch ms), or None when that cannot be read.
    pub resets_at_ms: Option<i64>,
}

impl QuotaWindowView {
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "usedPercent": self.used_percent, "resetsAtMs": self.resets_at_ms })
    }
}

/// The quota for one backend. A failure leaves the reason in `error`.
#[derive(Clone, Debug, PartialEq)]
pub struct QuotaCard {
    pub label: String,
    pub plan: Option<String>,
    pub windows: Vec<QuotaWindowView>,
    pub error: Option<String>,
    /// When the value was actually measured. None means it has never been read.
    pub fetched_at_ms: Option<i64>,
    /// True when the value shown is the last successful one rather than a fresh read.
    pub stale: bool,
}

impl QuotaCard {
    pub fn to_json(&self) -> Value {
        json!({
            "label": self.label,
            "plan": self.plan,
            "windows": self.windows.iter().map(QuotaWindowView::to_json).collect::<Vec<_>>(),
            "error": self.error,
            "fetchedAtMs": self.fetched_at_ms,
            "stale": self.stale,
        })
    }
}

named_enum! {
    /// How the watcher opens a CLI's five-hour window. `Auto` opens it whenever it is found closed, `Manual` only at the listed times, and `Off` means
    /// the watcher sends nothing for this CLI.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum QuotaSessionMode {
        Auto => "auto",
        Manual => "manual",
        Off => "off",
    }
}

/// The five-hour window as the last read saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuotaSessionWindow {
    pub open: bool,
    pub closes_at_ms: Option<i64>,
}

/// How the last attempt to start a session failed, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaSessionFailure {
    pub at_ms: i64,
    /// The failure in the words of the display language, which is what the event log holds.
    pub detail: String,
    /// What kind of failure it was, which the short name under the service row is chosen by. The words in `detail` are not looked at for that, because they change with the display
    /// language.
    pub kind: QuotaFailureKind,
}

/// The kinds of failure that get a short name; every other one is shown in its own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuotaFailureKind {
    /// The child ended with this non-zero exit code.
    Exited(i64),
    /// The child ran past the time limit and was stopped.
    TimedOut,
    /// Anything else (killed by a signal, could not be started).
    Other,
}

/// How the quota-opening session is set up for one CLI. A row of its own rather than a field of `ServiceCard`, because a service card is what a
/// status page said and this is what this machine is configured to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaSessionModeRow {
    /// The CLI it belongs to (`claude`), which is what puts it under the right service row.
    pub cli: String,
    pub mode: QuotaSessionMode,
    /// Why it is off, where the switch alone does not say it (`not installed`).
    pub note: Option<String>,
    /// The next listed time, in minutes since midnight. None outside the scheduled mode.
    pub next_at_minutes: Option<u32>,
    /// What this watcher has done about the CLI. Every part of it is empty on an off row.
    pub send: QuotaSessionSend,
}

/// What the watcher knows of the sends for one CLI: the window, the last start, whether one is in flight, and how the last attempt went. The fields the screen reads
/// together, so a row and the input it is built from carry them as one value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotaSessionSend {
    /// None before the first read.
    pub window: Option<QuotaSessionWindow>,
    /// When a session was last started, for the `sent HH:MM` tail.
    pub sent_at_ms: Option<i64>,
    /// True only while an attempt is in flight.
    pub sending: bool,
    pub last_failure: Option<QuotaSessionFailure>,
    /// When the next attempt is due after a failure. None when none is owed.
    pub retry_at_ms: Option<i64>,
    /// True once too many have failed in a row and nothing more is tried until a window opens.
    pub gave_up: bool,
}

impl QuotaSessionModeRow {
    pub fn to_json(&self) -> Value {
        json!({
            "cli": self.cli,
            "mode": self.mode.as_str(),
            "note": self.note,
            "window": self.send.window.map(|window| json!({ "open": window.open, "closesAtMs": window.closes_at_ms })),
            "nextAtMinutes": self.next_at_minutes,
            "sentAtMs": self.send.sent_at_ms,
            "sending": self.send.sending,
            "lastFailure": self.send.last_failure.as_ref().map(|failure| json!({ "atMs": failure.at_ms, "detail": failure.detail })),
            "retryAtMs": self.send.retry_at_ms,
            "gaveUp": self.send.gave_up,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON of a quota-session row is flat: the send's own fields sit beside `cli` and `mode`, not under a key of their own, and the key names are camelCase.
    #[test]
    fn a_quota_session_row_renders_flat_in_every_shape() {
        use crate::test_support::session_mode_row;
        let failure = QuotaSessionFailure {
            at_ms: 1_000,
            detail: "終了コード 1 で終わった".to_string(),
            kind: QuotaFailureKind::Exited(1),
        };
        let failed_json = json!({ "atMs": 1_000, "detail": "終了コード 1 で終わった" });
        let cases = [
            (
                "off",
                session_mode_row("codex", QuotaSessionMode::Off),
                json!({
                    "cli": "codex", "mode": "off", "note": null, "window": null, "nextAtMinutes": null,
                    "sentAtMs": null, "sending": false, "lastFailure": null, "retryAtMs": null, "gaveUp": false,
                }),
            ),
            (
                "auto with a window open",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: Some(QuotaSessionWindow {
                            open: true,
                            closes_at_ms: Some(9_000),
                        }),
                        ..Default::default()
                    },
                    ..session_mode_row("claude", QuotaSessionMode::Auto)
                },
                json!({
                    "cli": "claude", "mode": "auto", "note": null, "window": { "open": true, "closesAtMs": 9_000 },
                    "nextAtMinutes": null, "sentAtMs": null, "sending": false, "lastFailure": null, "retryAtMs": null,
                    "gaveUp": false,
                }),
            ),
            (
                "manual, sending",
                QuotaSessionModeRow {
                    next_at_minutes: Some(840),
                    send: QuotaSessionSend {
                        sent_at_ms: Some(500),
                        sending: true,
                        ..Default::default()
                    },
                    ..session_mode_row("claude", QuotaSessionMode::Manual)
                },
                json!({
                    "cli": "claude", "mode": "manual", "note": null, "window": null, "nextAtMinutes": 840,
                    "sentAtMs": 500, "sending": true, "lastFailure": null, "retryAtMs": null, "gaveUp": false,
                }),
            ),
            (
                "a failure with a retry due",
                QuotaSessionModeRow {
                    send: QuotaSessionSend {
                        window: Some(QuotaSessionWindow {
                            open: false,
                            closes_at_ms: None,
                        }),
                        last_failure: Some(failure.clone()),
                        retry_at_ms: Some(601_000),
                        ..Default::default()
                    },
                    ..session_mode_row("claude", QuotaSessionMode::Auto)
                },
                json!({
                    "cli": "claude", "mode": "auto", "note": null, "window": { "open": false, "closesAtMs": null },
                    "nextAtMinutes": null, "sentAtMs": null, "sending": false, "lastFailure": failed_json,
                    "retryAtMs": 601_000, "gaveUp": false,
                }),
            ),
            (
                "gave up, not installed",
                QuotaSessionModeRow {
                    note: Some("未導入".to_string()),
                    send: QuotaSessionSend {
                        last_failure: Some(failure),
                        gave_up: true,
                        ..Default::default()
                    },
                    ..session_mode_row("claude", QuotaSessionMode::Off)
                },
                json!({
                    "cli": "claude", "mode": "off", "note": "未導入", "window": null, "nextAtMinutes": null,
                    "sentAtMs": null, "sending": false, "lastFailure": failed_json, "retryAtMs": null, "gaveUp": true,
                }),
            ),
        ];
        for (why, row, want) in cases {
            assert_eq!(row.to_json(), want, "{why}");
        }
    }
}
