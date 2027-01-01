//! How the screen looks. Pure formatting only: no disk, no process, no clock (`now` arrives as an argument).
//!
//! The point is that this is **not** a server status table. What the terminal is watched for is not only how things are now but **when something
//! arrived and what changed because of it**, so one panel folds the sections together and events flow separately as timestamped rows. Colour
//! disappears entirely under `Paint::new(false)`, and width is measured with colour stripped.
//!
//! Split by meaning:
//!   - `layout` — the frame's width and each pane's share, from the terminal's size
//!   - `blocks` — the tables in the body (servers, quotas)
//!   - `session_block` — the session table in the body
//!   - `cloud_block` — the Workers in cloud sessions
//!   - `services` — the services table and the line under each row
//!   - `lines` — the single rows in the body (repository, ssh-agent, CLI versions)
//!   - `panes` — the log panes below (events, access logs)
//!   - `panel` — assembling the body and the panes into one screen
//!   - `outer_lines` — rows outside the frame (the bottom line, the heartbeat)
//!   - `session_note` — what a session row says about itself
//!
//! This file holds only the vocabulary two or more of those share.

pub mod blocks;
pub mod cloud_block;
pub mod layout;
pub mod lines;
pub mod outer_lines;
pub mod panel;
pub mod panes;
pub mod services;
pub mod session_block;
pub mod session_note;

use std::collections::BTreeMap;

use super::term::{Paint, format_uptime};
use super::types::panel::WatchPanel;

/// The name of the pane that always exists: the watcher's own event log.
pub const EVENT_PANE: &str = "event";

/// The watcher's own name, as the frame's title says it.
const SELF_NAME: &str = "harness watch";

/// The name with the version after it (`harness watch 2.0.1`). No version gives the bare name: a heading reading `harness watch null` would be
/// worse than one that does not say.
pub fn self_title(version: Option<&str>) -> String {
    match version {
        Some(version) if !version.is_empty() => format!("{SELF_NAME} {version}"),
        _ => SELF_NAME.to_string(),
    }
}

/// Pane names in the order they appear on screen: the event log first, then the servers in the order the panel lists them, then any other access pane.
pub fn pane_names_of(panel: &WatchPanel) -> Vec<String> {
    let mut names = vec![EVENT_PANE.to_string()];
    for server in &panel.servers {
        if panel.access.contains_key(&server.server) && !names.contains(&server.server) {
            names.push(server.server.clone());
        }
    }
    for name in panel.access.keys() {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

/// The widths allotted from the terminal's own width, decided in one place so every column trims consistently. The frame spans the terminal, and
/// the spare width goes to the columns worth reading; a narrow terminal shrinks them to a minimum and truncates from there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchLayout {
    /// The frame's width (the terminal minus the borders and the space beside them).
    pub width: usize,
    /// Width available for the name of a degraded component.
    pub service: usize,
    /// Width available for a commit subject.
    pub subject: usize,
    /// Length of a quota bar.
    pub bar: usize,
    /// The terminal's height, which the panel and the logs have to fit inside.
    pub height: usize,
    /// Rows for the event pane. None means fit it to whatever height is left.
    pub log_lines: Option<usize>,
    /// Rows for each access pane. None means the same.
    pub access_lines: Option<usize>,
}

/// What the interaction looks like: what is selected, how far each pane is scrolled back, and which pane fills the frame. A watcher nobody is
/// typing at (a pipe, a single run) is drawn with nothing selected and nothing scrolled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WatchView {
    pub selected: Option<String>,
    pub scroll: BTreeMap<String, usize>,
    /// The pane filling the frame, or None for the usual folded screen.
    pub focus: Option<String>,
}

impl WatchView {
    pub fn scroll_of(&self, pane: &str) -> usize {
        self.scroll.get(pane).copied().unwrap_or(0)
    }
}

/// Rows (or entries) given to each pane, keyed by pane name.
pub type PaneBudget = BTreeMap<String, usize>;

/// How times are rendered: a fixed offset from UTC in minutes. The core never picks a time zone; the caller builds one from the host's offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub offset_minutes: i32,
}

impl Clock {
    pub fn new(offset_minutes: i32) -> Clock {
        Clock { offset_minutes }
    }

    /// `HH:MM:SS`.
    pub fn time(self, at_ms: i64) -> String {
        time_of_day(at_ms, self.offset_minutes)
    }

    /// `HH:MM`, where seconds would be noise.
    pub fn hour_minute(self, at_ms: i64) -> String {
        self.time(at_ms)[..5].to_string()
    }
}

/// What every drawing function needs besides the data: the colour switch, the widths, and how times are rendered. They travel together as one value, so a
/// function takes `canvas` rather than three arguments, and the order of them cannot differ from one function to the next.
#[derive(Clone, Copy, Debug)]
pub struct Canvas<'a> {
    pub paint: Paint,
    pub layout: &'a WatchLayout,
    pub clock: Clock,
}

impl<'a> Canvas<'a> {
    pub fn new(paint: Paint, layout: &'a WatchLayout, clock: Clock) -> Canvas<'a> {
        Canvas { paint, layout, clock }
    }
}

/// `HH:MM:SS` of an epoch time in the time zone given as an offset from UTC in minutes.
fn time_of_day(at_ms: i64, offset_minutes: i32) -> String {
    let local = at_ms + i64::from(offset_minutes) * 60_000;
    let in_day = local.rem_euclid(crate::iso::DAY_MS);
    format!(
        "{:02}:{:02}:{:02}",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1_000 % 60
    )
}

/// The gap between two times as `1h22m`. The unknown is `-`, and the future is `0s`.
pub fn since(now_ms: i64, then_ms: Option<i64>) -> String {
    let Some(then) = then_ms else {
        return "-".to_string();
    };
    let seconds = (((now_ms - then) as f64) / 1_000.0).round().max(0.0) as u64;
    format_uptime(Some(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_787_136_127_000;

    #[test]
    fn the_clock_uses_the_offset_given_and_wraps_across_midnight() {
        assert_eq!(time_of_day(0, 0), "00:00:00");
        assert_eq!(time_of_day(3_661_000, 0), "01:01:01");
        assert_eq!(time_of_day(0, 9 * 60), "09:00:00");
        assert_eq!(time_of_day(0, -5 * 60), "19:00:00");
        assert_eq!(time_of_day(1_000, -30), "23:30:01");
        assert_eq!(Clock::new(9 * 60).hour_minute(NOW), Clock::new(9 * 60).time(NOW)[..5]);
        assert_eq!(Clock::new(0).hour_minute(3_661_000), "01:01");
    }

    #[test]
    fn since_rounds_and_says_dash_for_the_unknown() {
        assert_eq!(since(NOW, Some(NOW - 4_320_000)), "1h12m");
        assert_eq!(since(NOW, Some(NOW - 660_000)), "11m");
        assert_eq!(since(NOW, None), "-");
        // The future is not negative time.
        assert_eq!(since(NOW, Some(NOW + 5_000)), "0s");
    }

    #[test]
    fn the_title_has_the_bare_name_when_there_is_no_version() {
        assert_eq!(self_title(Some("2.0.1")), "harness watch 2.0.1");
        assert_eq!(self_title(None), "harness watch");
        assert_eq!(self_title(Some("")), "harness watch");
    }
}
