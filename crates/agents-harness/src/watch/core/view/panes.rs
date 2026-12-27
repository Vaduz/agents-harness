//! The log panes below the body: the events and the access logs. A pane is also the unit that scrolls.
//!
//! Both put the newest at the bottom, the way a log scrolls in a terminal, and what does not fit is dropped one whole entry at a time from the oldest end,
//! never cut mid-entry.

use super::layout::inner_width;
use super::{Canvas, Clock, EVENT_PANE, PaneBudget, WatchView, pane_names_of};
use crate::msg;
use crate::watch::core::access_log::{AccessClass, access_class, format_ms};
use crate::watch::core::target_key::TargetKey;
use crate::watch::core::term::{Cell, event_line, render_cells};
use crate::watch::core::text_width::{truncate_display, wrap_display};
use crate::watch::core::types::{
    clone::{AccessPane, AccessRow},
    event::{Tone, WatchEvent},
    panel::WatchPanel,
};

/// Indent for wrapped continuations, aligned with the start of the text. An event row is `HH:MM:SS ✕ text`, so eleven columns; an access row is
/// `HH:MM:SS  text`, so ten.
const EVENT_INDENT: &str = "           ";
const ACCESS_INDENT: &str = "          ";

/// What fits in a pane: the rows to draw, and how many entries they come from.
#[derive(Debug, PartialEq, Eq)]
pub struct Fitted {
    pub lines: Vec<String>,
    pub entries: usize,
}

/// Fits entries into a pane. Nothing is cut mid-entry; whole entries are dropped from the oldest end: a cut leaves rows whose beginning is missing, and
/// nobody can tell what they continue. When even the newest entry alone exceeds the budget it is shown from its start, because a continuation without its
/// timestamp and opening words reads as nothing. `offset` counts entries back from the end, and the returned count is how many were shown, which is what
/// the scroll limit is computed from (the budget is in rows and the scrolling is in entries).
fn fit_groups(groups: &[Vec<String>], budget: usize, offset: usize) -> Fitted {
    if budget == 0 || groups.is_empty() {
        return Fitted {
            lines: Vec::new(),
            entries: 0,
        };
    }
    // Scrolling past the start still shows at least one entry.
    let end = groups.len().saturating_sub(offset).max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut entries = 0;
    for group in groups[..end].iter().rev() {
        if lines.len() + group.len() > budget {
            break;
        }
        lines.splice(0..0, group.iter().cloned());
        entries += 1;
    }
    if entries > 0 {
        return Fitted { lines, entries };
    }
    Fitted {
        lines: groups[end - 1].iter().take(budget).cloned().collect(),
        entries: 1,
    }
}

/// One event becomes several wrapped rows, kept bundled per entry so a bundle is never cut in half.
fn event_groups(events: &[WatchEvent], canvas: Canvas) -> Vec<Vec<String>> {
    // `event_line` starts with a two-column indent; inside the frame the border already does that job, so it is dropped.
    events
        .iter()
        .map(|event| {
            let line = event_line(
                &canvas.clock.time(event.at_ms),
                event.mark,
                &event.text,
                canvas.paint,
                event.tone,
            );
            wrap_display(&line[2..], inner_width(canvas.layout), EVENT_INDENT)
        })
        .collect()
}

fn access_tone(class: AccessClass) -> Tone {
    match class {
        AccessClass::Ok => Tone::Ok,
        AccessClass::Redirect | AccessClass::Unknown => Tone::Dim,
        AccessClass::ClientError => Tone::Warn,
        AccessClass::ServerError => Tone::Bad,
    }
}

/// The cells of one access row; `render_cells` does the alignment. The URL, whose length is unbounded, goes last: a column is sized to its widest cell, so a
/// long URL in a middle column would pad every row out to that width and wrap even the short ones.
fn access_cells(row: &AccessRow, clock: Clock) -> Vec<Cell> {
    let at = Cell::dim(row.at_ms.map_or_default(|at_ms| clock.time(at_ms)));
    let Some(method) = &row.method else {
        return vec![at, Cell::dim(row.target.clone())];
    };
    vec![
        at,
        Cell::dim(method.clone()),
        Cell::new(
            row.status.map_or_default(|status| status.to_string()),
            Some(access_tone(access_class(row.status))),
        )
        .right(),
        Cell::dim(format_ms(row.ms)).right(),
        Cell::plain(row.target.clone()),
    ]
}

/// One access row becomes several wrapped rows. The columns are sized across every row the pane holds, so scrolling does not move them sideways under the
/// reader. A line that did not parse (startup, an error) is shown raw and dim. The leading column is when the row was seen, blank for rows that were
/// already in the file before watching started.
fn access_groups(pane: &AccessPane, canvas: Canvas) -> Vec<Vec<String>> {
    // A long URL wraps rather than being cut, indented so the continuation sits under the text.
    let rows: Vec<Vec<Cell>> = pane.rows.iter().map(|row| access_cells(row, canvas.clock)).collect();
    render_cells(&rows, canvas.paint)
        .into_iter()
        .map(|line| wrap_display(&line, inner_width(canvas.layout), ACCESS_INDENT))
        .collect()
}

/// The entries of the pane called `name`, each bundled as the rows it wraps to. This is the one place a pane's name decides what it holds: the event log for
/// `EVENT_PANE`, the access log of that server for any other. A name the panel has no pane for holds nothing.
fn pane_groups(panel: &WatchPanel, name: &str, canvas: Canvas) -> Vec<Vec<String>> {
    if name == EVENT_PANE {
        return event_groups(&panel.events, canvas);
    }
    panel
        .access
        .get(name)
        .map_or_default(|pane| access_groups(pane, canvas))
}

/// How many entries the pane called `name` holds: one per bundle of `pane_groups`, however many rows an entry wraps to. The scroll limit counts these.
pub fn pane_entry_count(panel: &WatchPanel, name: &str, canvas: Canvas) -> usize {
    pane_groups(panel, name, canvas).len()
}

/// How many rows (not entries) each pane holds. Counting entries would give a pane holding one long wrapped entry a share of one row, which would show only its
/// first line.
pub fn pane_rows(panel: &WatchPanel, canvas: Canvas) -> PaneBudget {
    pane_names_of(panel)
        .into_iter()
        .map(|name| {
            let rows = pane_groups(panel, &name, canvas).iter().map(Vec::len).sum();
            (name, rows)
        })
        .collect()
}

/// What the pane called `name` fits in `rows` rows when scrolled back `scroll` entries. Nothing is drawn for a pane that holds nothing.
pub fn pane_fit(panel: &WatchPanel, name: &str, canvas: Canvas, rows: usize, scroll: usize) -> Fitted {
    fit_groups(&pane_groups(panel, name, canvas), rows, scroll)
}

/// The pane heading, including which file is being read, so the screen says where it is looking.
fn access_title(name: &str, pane: &AccessPane, width: usize) -> String {
    match &pane.file {
        None => name.to_string(),
        Some(file) => format!(
            "{name}  {}",
            truncate_display(file, 16.max(width.saturating_sub(name.chars().count() + 12)))
        ),
    }
}

/// Adds the cursor and the scroll position to a heading. `↑N` appears only while scrolled back: showing it always would make "at the end" and "scrolled
/// back" look the same. Filling the frame is stated in the heading too, so the missing body has a visible reason and the way back is on screen.
fn pane_title(name: &str, title: &str, view: &WatchView) -> String {
    let cursor = if TargetKey::Pane(name).is_selected(view.selected.as_deref()) {
        "› "
    } else {
        ""
    };
    let scrolled = view.scroll_of(name);
    let back = if scrolled > 0 {
        format!("  ↑{scrolled}")
    } else {
        String::new()
    };
    let focused = if view.focus.as_deref() == Some(name) {
        format!("  {}", msg!("watch.panes.focused", "（全面表示中 - f か Esc で戻る）"))
    } else {
        String::new()
    };
    format!("{cursor}{title}{back}{focused}")
}

/// The heading of one pane: the event log, or a server's access log.
pub fn heading_for(name: &str, access: Option<&AccessPane>, view: &WatchView, width: usize) -> String {
    if name == EVENT_PANE {
        return pane_title(name, &msg!("watch.panes.event_log", "イベントログ"), view);
    }
    let access_name = msg!("watch.panes.access", "{name} の access", name = name);
    let title = match access {
        Some(pane) => access_title(&access_name, pane, width),
        None => access_name,
    };
    pane_title(name, &title, view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{access_raw, access_request};
    use crate::watch::core::term::Paint;
    use crate::watch::core::text_width::display_width;
    use crate::watch::core::types::event::Mark;
    use crate::watch::core::view::WatchLayout;
    use crate::watch::core::view::layout::watch_layout;

    const NOW: i64 = 1_787_136_127_000;

    fn fitted(lines: &[&str], entries: usize) -> Fitted {
        Fitted {
            lines: lines.iter().map(ToString::to_string).collect(),
            entries,
        }
    }

    fn group(name: &str, rows: usize) -> Vec<String> {
        (0..rows).map(|at| format!("{name}{at}")).collect()
    }

    #[test]
    fn fit_groups_drops_whole_entries_from_the_oldest_end() {
        let groups = vec![group("a", 2), group("b", 1), group("c", 2)];
        // Budget 3: the newest entry (2 rows) and the one before (1 row); the oldest is dropped whole.
        assert_eq!(fit_groups(&groups, 3, 0), fitted(&["b0", "c0", "c1"], 2));
        // Budget 4 never takes half of "a": it stops at the entry that does not fit.
        assert_eq!(fit_groups(&groups, 4, 0).entries, 2);
        // Scrolled back by one entry.
        assert_eq!(fit_groups(&groups, 3, 1), fitted(&["a0", "a1", "b0"], 2));
        // Scrolling past the start still shows one entry.
        assert_eq!(fit_groups(&groups, 3, 99).entries, 1);
        // The newest entry alone over the budget: shown from its start, cut to the budget.
        assert_eq!(fit_groups(&[group("x", 5)], 2, 0), fitted(&["x0", "x1"], 1));
        // Failing examples: no budget and no entries show nothing.
        assert_eq!(fit_groups(&groups, 0, 0), fitted(&[], 0));
        assert_eq!(fit_groups(&[], 5, 0), fitted(&[], 0));
    }

    #[test]
    fn an_event_wraps_under_its_text_and_stays_one_bundle() {
        let layout = watch_layout(Some(80), None, None, None);
        let event = WatchEvent {
            at_ms: NOW,
            mark: Mark::Warn,
            text: format!("git fetch failed: {} END", "x".repeat(300)),
            tone: None,
        };
        let groups = event_groups(&[event], Canvas::new(Paint::new(false), &layout, Clock::new(0)));
        assert_eq!(groups.len(), 1);
        assert!(groups[0].len() > 3);
        assert!(
            groups[0]
                .iter()
                .all(|row| display_width(row) <= inner_width_of(&layout))
        );
        assert!(groups[0][1].starts_with(EVENT_INDENT));
        assert!(groups[0].last().unwrap().ends_with("xEND") || groups[0].last().unwrap().ends_with("END"));
        assert!(!groups[0].join("").contains('…'));
    }

    /// The rows the pane called `web` draws for this access pane, with room for `rows` of them.
    fn access_lines(pane: &AccessPane, layout: &WatchLayout, rows: usize) -> Vec<String> {
        let mut panel = WatchPanel::empty(NOW, NOW, None);
        panel.access.insert("web".to_string(), pane.clone());
        pane_fit(
            &panel,
            "web",
            Canvas::new(Paint::new(false), layout, Clock::new(0)),
            rows,
            0,
        )
        .lines
    }

    fn inner_width_of(layout: &WatchLayout) -> usize {
        inner_width(layout)
    }

    #[test]
    fn access_rows_align_by_column_with_the_url_last_and_an_unparsed_line_stays_raw() {
        let layout = watch_layout(Some(160), None, None, None);
        let pane = AccessPane {
            file: Some("/tmp/dev-web/log.txt".to_string()),
            rows: vec![
                access_request(NOW - 60_000, "/easy/", 200, 741),
                access_request(NOW - 30_000, "/missing/", 404, 12),
            ],
        };
        let rows = access_lines(&pane, &layout, 10);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].contains("GET  200  741ms  /easy/"), "{rows:?}");
        assert!(rows[1].contains("404") && rows[1].contains(" 12ms"), "{rows:?}");
        // The time the row was seen leads it.
        assert!(rows[0].starts_with("10:41:07"), "{rows:?}");
        // A line that did not parse is shown raw, with a blank where the time would be.
        let raw = AccessPane {
            file: None,
            rows: vec![access_raw("Ready in 75ms")],
        };
        let rows = access_lines(&raw, &layout, 10);
        assert_eq!(rows, ["  Ready in 75ms"]);
        // An empty pane draws nothing.
        assert!(
            access_lines(
                &AccessPane {
                    file: None,
                    rows: Vec::new()
                },
                &layout,
                10
            )
            .is_empty()
        );
    }

    #[test]
    fn status_classes_and_durations() {
        for (status, class) in [
            (None, AccessClass::Unknown),
            (Some(200), AccessClass::Ok),
            (Some(302), AccessClass::Redirect),
            (Some(404), AccessClass::ClientError),
            (Some(503), AccessClass::ServerError),
        ] {
            assert_eq!(access_class(status), class);
        }
        for (ms, text) in [
            (None, ""),
            (Some(741), "741ms"),
            (Some(999), "999ms"),
            (Some(2_500), "2.5s"),
        ] {
            assert_eq!(format_ms(ms), text);
        }
    }

    #[test]
    fn headings_carry_the_file_the_cursor_the_scroll_and_the_focus() {
        let pane = AccessPane {
            file: Some("/tmp/dev-web/log.txt".to_string()),
            rows: Vec::new(),
        };
        let none = WatchView::default();
        let title = heading_for("web", Some(&pane), &none, 160);
        assert!(
            title.starts_with("web")
                && title.contains("/tmp/dev-web/log.txt")
                && !title.contains('›')
                && !title.contains('↑'),
            "{title}"
        );
        let mut view = WatchView {
            selected: Some("pane:web".to_string()),
            focus: Some("web".to_string()),
            ..WatchView::default()
        };
        view.scroll.insert("web".to_string(), 10);
        let title = heading_for("web", Some(&pane), &view, 160);
        assert!(
            title.starts_with("› ") && title.contains("↑10") && title.contains("Esc"),
            "{title}"
        );
        assert_eq!(
            access_title(
                "web",
                &AccessPane {
                    file: None,
                    rows: Vec::new()
                },
                100
            ),
            "web"
        );
        // Event pane: its own heading, cursor only when selected.
        assert!(!heading_for(EVENT_PANE, None, &none, 100).contains('›'));
        let selected = WatchView {
            selected: Some("pane:event".to_string()),
            ..WatchView::default()
        };
        assert!(heading_for(EVENT_PANE, None, &selected, 100).starts_with("› "));
    }
}
