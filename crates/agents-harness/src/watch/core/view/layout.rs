//! The frame's width and each pane's share, from the terminal's size. The shapes (`WatchLayout`, `PaneBudget`) belong to `view`; this file is
//! only the arithmetic. The pane split divides among however many access panes there are, which is one per server.

use super::{EVENT_PANE, PaneBudget, WatchLayout};
use crate::watch::core::term::chrome_lines;

/// The narrowest frame that still holds together. A terminal below this overflows sideways.
const FRAME_MIN_WIDTH: usize = 72;
/// Used when the terminal's size cannot be read (a pipe, a redirect to a file).
const FALLBACK_COLUMNS: usize = 100;
const FALLBACK_ROWS: usize = 30;
/// The cap when rows are chosen automatically. However tall the terminal, no more than this.
const MAX_AUTO_LOG_LINES: usize = 20;
/// The share the event pane takes; the rest is divided among the access panes. Events appear a few times a minute while access rows stream by, so the
/// events are the ones worth showing more of.
const EVENT_SHARE: f64 = 0.5;

/// Decides the widths from the terminal's columns and rows, falling back to a default for what cannot be read.
pub fn watch_layout(
    columns: Option<usize>,
    rows: Option<usize>,
    log_lines: Option<usize>,
    access_lines: Option<usize>,
) -> WatchLayout {
    let width = FRAME_MIN_WIDTH.max(columns.unwrap_or(FALLBACK_COLUMNS).saturating_sub(2));
    WatchLayout {
        width,
        service: 16.max(width.saturating_sub(54)),
        subject: 24.max(width.saturating_sub(42)),
        bar: 12.max(24.min((width as f64 / 5.0).round() as usize)),
        height: 12.max(rows.unwrap_or(FALLBACK_ROWS)),
        log_lines,
        access_lines,
    }
}

/// How many panes hold at least one row. Only those get a divider drawn.
fn with_lines(have: &PaneBudget) -> usize {
    have.values().filter(|rows| **rows > 0).count()
}

fn no_rows(have: &PaneBudget) -> PaneBudget {
    have.keys().map(|name| (name.clone(), 0)).collect()
}

/// Divides the terminal's height among the panes. An explicit `--log` or `--access` wins; otherwise the remaining height is split. `have` is how
/// many rows each pane actually holds, and no pane is given more than that. A focused pane takes the whole frame: no body, no other panes.
pub fn pane_budget(layout: &WatchLayout, body_lines: usize, have: &PaneBudget, focus: Option<&str>) -> PaneBudget {
    let mut budget = no_rows(have);
    if let Some(focus) = focus {
        let room = layout.height.saturating_sub(chrome_lines(1));
        budget.insert(focus.to_string(), room.min(have.get(focus).copied().unwrap_or(0)));
        return budget;
    }
    // Only panes that hold something are counted for dividers: a pane with no rows is dropped by the frame entirely. Undercounting is worse (the frame
    // overflows and the screen scrolls every second), so what is counted is "does it hold anything".
    let room = layout
        .height
        .saturating_sub(body_lines + chrome_lines(with_lines(have)));
    let access: Vec<&String> = have.keys().filter(|name| name.as_str() != EVENT_PANE).collect();
    let access_rows: usize = access.iter().map(|name| have[*name]).sum();
    // With no access rows at all, the events take the whole height rather than half of it.
    let share = if access_rows > 0 { EVENT_SHARE } else { 1.0 };
    let auto = MAX_AUTO_LOG_LINES.min((room as f64 * share).round() as usize);
    let event = layout
        .log_lines
        .unwrap_or(auto)
        .min(have.get(EVENT_PANE).copied().unwrap_or(0));
    let rest = room.saturating_sub(event);
    let per_access = layout
        .access_lines
        .unwrap_or_else(|| MAX_AUTO_LOG_LINES.min(rest / access.len().max(1)));
    budget.insert(EVENT_PANE.to_string(), event);
    for name in access {
        budget.insert(name.clone(), per_access.min(have[name]));
    }
    budget
}

/// How much further a pane can still be scrolled back, which caps the key repeat.
pub fn scroll_max_of(have: usize, shown: usize) -> usize {
    have.saturating_sub(shown)
}

/// The width available inside the frame, which is what wrapping measures against.
pub fn inner_width(layout: &WatchLayout) -> usize {
    layout.width.saturating_sub(4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn have(event: usize, access: &[(&str, usize)]) -> PaneBudget {
        let mut have = PaneBudget::new();
        have.insert(EVENT_PANE.to_string(), event);
        for (name, rows) in access {
            have.insert((*name).to_string(), *rows);
        }
        have
    }

    #[test]
    fn the_layout_follows_the_terminal_and_falls_back_when_it_cannot_be_read() {
        // 120 columns: a 118-wide frame.
        let wide = watch_layout(Some(120), None, None, None);
        assert_eq!(
            (wide.width, wide.service, wide.subject, wide.bar, wide.height),
            (118, 64, 76, 24, 30)
        );
        // The narrowest frame is 72 wide, and a pipe (no size) gets 100x30.
        assert_eq!(watch_layout(Some(40), Some(5), None, None).width, 72);
        assert_eq!(watch_layout(Some(40), Some(5), None, None).height, 12);
        let none = watch_layout(None, None, None, None);
        assert_eq!((none.width, none.height), (98, 30));
        assert_eq!(watch_layout(Some(80), None, None, None).bar, 16);
    }

    #[test]
    fn the_event_pane_takes_half_of_the_room_and_at_most_twenty_rows() {
        let layout = watch_layout(Some(120), Some(40), None, None);
        let budget = pane_budget(&layout, 10, &have(30, &[("web", 30), ("admin", 30)]), None);
        // room = 40 - 10 - (4 + 3) = 23; the events take round(11.5) = 12 and each access pane half of the rest.
        assert_eq!((budget["event"], budget["web"], budget["admin"]), (12, 5, 5));
        // With no access rows the events take the whole room, up to the cap.
        let alone = pane_budget(&layout, 5, &have(100, &[("web", 0)]), None);
        assert_eq!(alone["event"], 20);
        // No pane gets more than it holds.
        assert_eq!(pane_budget(&layout, 5, &have(3, &[]), None)["event"], 3);
    }

    #[test]
    fn explicit_row_counts_win_and_a_focused_pane_takes_the_frame() {
        let layout = watch_layout(Some(120), Some(40), Some(2), Some(1));
        let budget = pane_budget(&layout, 10, &have(30, &[("web", 30)]), None);
        assert_eq!((budget["event"], budget["web"]), (2, 1));
        let focused = pane_budget(&layout, 10, &have(50, &[("web", 30)]), Some("event"));
        assert_eq!((focused["event"], focused["web"]), (35, 0));
        // Failing example: a body taller than the terminal leaves the panes nothing, not an underflow.
        let tall = pane_budget(
            &watch_layout(Some(120), Some(12), None, None),
            40,
            &have(5, &[("web", 5)]),
            None,
        );
        assert_eq!((tall["event"], tall["web"]), (0, 0));
    }

    #[test]
    fn the_scroll_limit_counts_what_is_off_screen() {
        assert_eq!(scroll_max_of(10, 3), 7);
        assert_eq!(scroll_max_of(2, 5), 0);
    }
}
