//! The tables in the panel body: servers, quotas, sessions.
//!
//! Each is a table aligned by `render_cells`, and the selection cursor is a column at the left edge. The services are `services`, and what is shown as a
//! single row instead (the repository, the ssh-agent, the CLI versions) is `lines`. Colour marks exceptions only: a settled state gets no colour, so a
//! row colour appears only when something is wrong. The column headings are fixed labels (the same in every language), not messages.

use super::layout::inner_width;
use super::{Canvas, Clock, WatchLayout, WatchView, since};
use crate::msg;
use crate::watch::core::quota::session_mode::quota_tone;
use crate::watch::core::target_key::TargetKey;
use crate::watch::core::term::{Cell, Paint, bar, format_uptime, render_cells};
use crate::watch::core::text_width::display_width;
use crate::watch::core::trend::quota::QuotaTrend;
use crate::watch::core::types::{
    clone::ServerState,
    event::Tone,
    panel::WatchPanel,
    quota::{QuotaCard, QuotaWindowView},
};

/// The selection cursor, placed only at the left edge of the selected row. The row itself is not recoloured: colour is reserved for trouble.
pub fn gutter(key: TargetKey, selected: Option<&str>) -> Cell {
    Cell::new(if key.is_selected(selected) { "›" } else { " " }, Some(Tone::Accent))
}

pub(super) fn heading(labels: &[&str]) -> Vec<Cell> {
    labels.iter().map(|label| Cell::dim(*label)).collect()
}

fn state_tone(state: ServerState) -> Tone {
    match state {
        ServerState::Up => Tone::Ok,
        ServerState::Down => Tone::Dim,
        ServerState::Busy => Tone::Warn,
    }
}

/// The servers. Fewer columns than a status listing: a pid and where a server came from are not what a watcher is for.
pub fn server_block(panel: &WatchPanel, paint: Paint, view: &WatchView) -> Vec<String> {
    if panel.servers.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![heading(&["", "SERVER", "STATE", "URL", "OWNER", "MODE", "UPTIME"])];
    for server in &panel.servers {
        // `up` is the ordinary state and takes no colour. `down` is dimmed, and `busy` (something else holds the port) stands out in yellow.
        let row = match server.state {
            ServerState::Up => None,
            ServerState::Down => Some(Tone::Dim),
            ServerState::Busy => Some(Tone::Warn),
        };
        let url_tone = row.unwrap_or(if server.state == ServerState::Up {
            Tone::Accent
        } else {
            Tone::Dim
        });
        rows.push(vec![
            gutter(TargetKey::Server(&server.server), view.selected.as_deref()),
            Cell::new(server.server.clone(), row),
            Cell::new(server.state.as_str(), Some(row.unwrap_or(state_tone(server.state)))),
            Cell::new(server.url.clone().unwrap_or_else(|| "-".to_string()), Some(url_tone)),
            Cell::new(
                server.owner.clone().unwrap_or_else(|| "-".to_string()),
                Some(row.unwrap_or(Tone::Dim)),
            ),
            Cell::new(
                server.mode.clone().unwrap_or_else(|| "-".to_string()),
                Some(row.unwrap_or(Tone::Dim)),
            ),
            Cell::new(format_uptime(server.uptime_seconds), row).right(),
        ]);
    }
    render_cells(&rows, paint)
}

/// One usage window as `5h  26% ██▌···  resets 21:00 (in 2h13m)`.
fn quota_window_cells(
    window: &QuotaWindowView,
    now_ms: i64,
    bar_width: usize,
    clock: Clock,
    trend: Option<&QuotaTrend>,
) -> Vec<Cell> {
    let reset = match window.resets_at_ms {
        None => String::new(),
        Some(at) => msg!(
            "watch.blocks.quota_reset",
            "{time} に戻る（あと {left}）",
            time = clock.hour_minute(at),
            left = since(at, Some(now_ms))
        ),
    };
    // Up to half used, the name and reset time stay dim: there is nothing to read. Past that, the colour moves onto the whole row.
    let tone = quota_tone(window.used_percent);
    let row = (tone != Tone::Ok).then_some(tone);
    let mut cells = vec![
        Cell::new(window.name.clone(), Some(row.unwrap_or(Tone::Dim))),
        Cell::new(format!("{}%", window.used_percent.round()), Some(tone)).right(),
        Cell::new(bar(window.used_percent, bar_width), Some(tone)),
        Cell::new(reset, Some(row.unwrap_or(Tone::Dim))),
    ];
    if let Some(trend) = trend {
        cells.push(Cell::new(
            format!("{} {}", trend.glyphs(), span_mark(trend.hours)),
            Some(tone),
        ));
    }
    cells
}

/// How long a trend shows, as the activity bar says it (`8h`): hours up to a day, whole days beyond (`5h`, `24h`, `7d`).
fn span_mark(hours: u64) -> String {
    if hours > 24 && hours.is_multiple_of(24) {
        format!("{}d", hours / 24)
    } else {
        format!("{hours}h")
    }
}

/// One backend: a heading row (`Claude  Max 5x`) and the window rows beneath it.
fn quota_rows(
    card: &QuotaCard,
    panel: &WatchPanel,
    bar_width: usize,
    clock: Clock,
    with_trend: bool,
) -> (Vec<Cell>, Vec<Vec<Cell>>) {
    let now_ms = panel.now_ms;
    let mut head = vec![
        Cell::new(card.label.clone(), Some(Tone::Bold)),
        Cell::dim(card.plan.clone().unwrap_or_default()),
    ];
    if card.error.is_some() || card.windows.is_empty() {
        head.push(Cell::dim(card.error.clone().unwrap_or_else(|| {
            msg!("watch.blocks.quota_none", "使える quota の値が無い")
        })));
        return (head, Vec::new());
    }
    let age = card.fetched_at_ms.map(|at| {
        if card.stale {
            msg!(
                "watch.blocks.quota_age_stale",
                "{ago} 前（前回の値）",
                ago = since(now_ms, Some(at))
            )
        } else {
            msg!("watch.blocks.quota_age", "{ago} 前", ago = since(now_ms, Some(at)))
        }
    });
    let last = card.windows.len() - 1;
    let windows = card
        .windows
        .iter()
        .enumerate()
        .map(|(at, window)| {
            // The leading empty cell becomes a two-column indent (`render_cells` joins with two spaces).
            let mut row = vec![Cell::plain("")];
            let trend = if with_trend {
                panel.quota_trend(card, window)
            } else {
                None
            };
            row.extend(quota_window_cells(window, now_ms, bar_width, clock, trend.as_ref()));
            if at == last
                && let Some(age) = &age
            {
                row.push(Cell::dim(age.clone()));
            }
            row
        })
        .collect();
    (head, windows)
}

/// The quotas. A backend that could not be read keeps its row; dropping it would hide that anything is wrong. The provider and plan go on the heading
/// row and the windows two columns beneath it, and the two are aligned separately: as one table the window columns would be dragged out to the width
/// of the headings.
pub fn quota_block(panel: &WatchPanel, canvas: Canvas) -> Vec<String> {
    let Canvas { paint, layout, clock } = canvas;
    // The trend is a column at the end of a window row, so it adds no row. It is drawn only when every row with it fits inside the frame: a row that would wrap is drawn without it (measured without colour, which adds no width).
    let with = quota_lines(panel, layout, clock, Paint::new(false), true);
    let fits = with.iter().all(|row| display_width(row) <= inner_width(layout));
    quota_lines(panel, layout, clock, paint, fits)
}

fn quota_lines(panel: &WatchPanel, layout: &WatchLayout, clock: Clock, paint: Paint, with_trend: bool) -> Vec<String> {
    if panel.quotas.is_empty() {
        return Vec::new();
    }
    let parts: Vec<(Vec<Cell>, Vec<Vec<Cell>>)> = panel
        .quotas
        .iter()
        .map(|card| quota_rows(card, panel, layout.bar, clock, with_trend))
        .collect();
    let heads = render_cells(&parts.iter().map(|part| part.0.clone()).collect::<Vec<_>>(), paint);
    let windows = render_cells(&parts.iter().flat_map(|part| part.1.clone()).collect::<Vec<_>>(), paint);
    let mut at = 0;
    let mut rows = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        rows.push(heads[index].clone());
        rows.extend(windows[at..at + part.1.len()].iter().cloned());
        at += part.1.len();
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_787_136_127_000;

    fn plain() -> Paint {
        Paint::new(false)
    }

    fn panel_with() -> WatchPanel {
        WatchPanel::empty(NOW, NOW - 4_320_000, None)
    }

    #[test]
    fn a_stopped_server_keeps_its_row_and_the_cursor_marks_only_the_selected_one() {
        let mut panel = panel_with();
        panel.servers = crate::test_support::typical_servers();
        let view = WatchView {
            selected: Some("server:web".to_string()),
            ..WatchView::default()
        };
        let rows = server_block(&panel, plain(), &view);
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert!(
            rows[1].starts_with('›') && rows[1].contains("web") && rows[1].contains("1h11m"),
            "{rows:?}"
        );
        assert!(rows[2].contains("admin") && rows[2].contains("down"), "{rows:?}");
        assert!(!rows[2].contains('›'));
        // Dimmed row for down; nothing for up (Failing example: the up row carries no colour code).
        let coloured = server_block(&panel, Paint::new(true), &view);
        assert!(coloured[2].contains("\x1b[2m"));
        assert!(!coloured[1].contains("\x1b[33m") && !coloured[1].contains("\x1b[31m"));
        assert!(server_block(&panel_with(), plain(), &view).is_empty());
    }

    #[test]
    fn a_quota_puts_the_plan_on_the_heading_row_and_indents_the_windows_by_two() {
        let mut panel = panel_with();
        panel.quotas = vec![crate::test_support::typical_quota(NOW)];
        let layout = super::super::layout::watch_layout(Some(120), None, None, None);
        let rows = quota_block(&panel, Canvas::new(plain(), &layout, Clock::new(9 * 60)));
        assert_eq!(rows[0], "Claude  Max 5x");
        assert!(rows[1].starts_with("  5h  ") && rows[1].contains("26%"), "{rows:?}");
        assert!(rows[1].contains("20:42"), "{rows:?}");
        // The colour spreads over the whole row only past half used: 94 % is bold red across the row, 26 % has no colour on its reset time.
        panel.quotas[0].windows[0].used_percent = 94.0;
        let hot = quota_block(&panel, Canvas::new(Paint::new(true), &layout, Clock::new(0)));
        assert!(hot[1].matches("\x1b[1;31m").count() >= 3, "{hot:?}");
        // A backend that could not be read keeps its row with the reason.
        let mut codex = crate::test_support::quota_card();
        codex.label = "Codex".to_string();
        codex.error = Some("cannot start codex".to_string());
        panel.quotas = vec![codex];
        let broken = quota_block(&panel, Canvas::new(plain(), &layout, Clock::new(0)));
        assert_eq!(broken, ["Codex    cannot start codex"]);
    }

    /// A log that covers the 7 hours before `NOW` with one writer and holds 50 % for the 5h window since 6 hours before.
    fn trend_log() -> crate::watch::core::trend::TrendSnapshot {
        use crate::watch::core::trend::{Mark, TrendSnapshot};
        let mut log = TrendSnapshot::default();
        log.lifetimes.push(crate::events::core::timeline::Lifetime {
            start_ms: NOW - 7 * 3_600_000,
            end_ms: NOW,
        });
        log.marks.insert(
            ("claude".to_string(), "5h".to_string()),
            vec![Mark {
                at_ms: NOW - 6 * 3_600_000,
                used_percent: 50.0,
                resets_at_ms: Some(NOW + 3_600_000),
            }],
        );
        log
    }

    #[test]
    fn a_quota_row_ends_with_the_trend_and_the_span_it_shows_where_the_row_fits_and_has_none_where_it_does_not() {
        let mut panel = panel_with();
        panel.quotas = vec![crate::test_support::typical_quota(NOW)];
        let wide = super::super::layout::watch_layout(Some(160), None, None, None);
        // No log read (the setting is off, or not read yet): the row is the row of a screen that has no trend.
        let without = quota_block(&panel, Canvas::new(plain(), &wide, Clock::new(9 * 60)));
        assert!(!without[1].contains('▃'), "{without:?}");
        panel.trend = Some(trend_log());
        let with = quota_block(&panel, Canvas::new(plain(), &wide, Clock::new(9 * 60)));
        // Eleven columns at 50 % (a reading that holds), and the last one is the 26 % the screen has now; then the span.
        assert!(with[1].contains("▅▅▅▅▅▅▅▅▅▅▅▃ 5h"), "{with:?}");
        // It adds no row, and only the window row changes.
        assert_eq!(with.len(), without.len());
        assert_eq!(with[0], without[0]);
        // Failing example: at 80 columns the row with it would wrap, so it is drawn without. The row is the same as with no log, and no row was added.
        let narrow = super::super::layout::watch_layout(Some(80), None, None, None);
        let fitted = quota_block(&panel, Canvas::new(plain(), &narrow, Clock::new(9 * 60)));
        panel.trend = None;
        assert_eq!(
            fitted,
            quota_block(&panel, Canvas::new(plain(), &narrow, Clock::new(9 * 60)))
        );
        assert!(fitted.iter().all(|row| display_width(row) <= inner_width(&narrow)));
        // Passing example: the same panel, with the trend on, at the width where it fits.
        panel.trend = Some(trend_log());
        assert!(with.iter().all(|row| display_width(row) <= inner_width(&wide)));
    }

    #[test]
    fn the_span_mark_says_hours_up_to_a_day_and_whole_days_beyond() {
        // (hours, mark).
        for (hours, mark) in [
            (5, "5h"),
            (24, "24h"),
            (12, "12h"),
            (168, "7d"),
            (48, "2d"),
            (30, "30h"),
        ] {
            assert_eq!(span_mark(hours), mark, "{hours}");
        }
    }
}
