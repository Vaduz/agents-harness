//! The external services table, and the line under each row saying how this machine opens that CLI's five-hour quota window. Pure.
//!
//! It is apart from the other tables because it is the only one whose rows carry a second line of their own, and because that line is about this watcher's
//! configuration rather than about anything a status page said.

use super::blocks::gutter;
use super::{Canvas, WatchView};
use crate::watch::core::quota::session_mode::quota_session_line;
use crate::watch::core::target_key::TargetKey;
use crate::watch::core::term::{Cell, render_cells};
use crate::watch::core::text_width::{display_width, truncate_display};
use crate::watch::core::types::{
    event::Tone,
    machine::{ServiceCard, ServiceIndicator},
    panel::WatchPanel,
    quota::QuotaSessionModeRow,
};

fn service_tone(indicator: ServiceIndicator) -> Tone {
    match indicator {
        ServiceIndicator::None => Tone::Ok,
        ServiceIndicator::Minor | ServiceIndicator::Maintenance => Tone::Warn,
        ServiceIndicator::Major | ServiceIndicator::Critical => Tone::Bad,
        ServiceIndicator::Unknown => Tone::Dim,
    }
}

fn service_glyph(indicator: ServiceIndicator) -> &'static str {
    match indicator {
        ServiceIndicator::None => "●",
        ServiceIndicator::Minor | ServiceIndicator::Major => "▲",
        ServiceIndicator::Critical => "✕",
        ServiceIndicator::Maintenance => "■",
        ServiceIndicator::Unknown => "?",
    }
}

/// The heading of the service section. Its width is also the indent the line beneath a service row hangs from, so it is written once.
const SERVICE_LABEL: &str = "SERVICE";

/// The session row belonging to a service row. A person looks at the Claude row for Claude and the OpenAI row for Codex; a service without a CLI behind it
/// gets no line.
pub fn quota_session_under<'a>(service: &str, rows: &'a [QuotaSessionModeRow]) -> Option<&'a QuotaSessionModeRow> {
    let cli = match service {
        "Claude" => "claude",
        "OpenAI" => "codex",
        _ => return None,
    };
    rows.iter().find(|row| row.cli == cli)
}

/// The external services, listing only the components that are not operational. Under each row that stands for a CLI goes one more line: how this machine
/// opens that CLI's five-hour window. It is not a row of the table: as a cell it would widen the name column to its own length and push every other column right.
pub fn service_block(panel: &WatchPanel, canvas: Canvas, view: &WatchView) -> Vec<String> {
    let Canvas { paint, layout, clock } = canvas;
    if panel.services.is_empty() {
        return Vec::new();
    }
    let indent = " ".repeat(1 + 2 + display_width(SERVICE_LABEL) + 2);
    let rows: Vec<Vec<Cell>> = panel
        .services
        .iter()
        .enumerate()
        .map(|(at, service): (usize, &ServiceCard)| {
            // All operational takes no colour; only the degraded rows stand out.
            let row = (service.indicator != ServiceIndicator::None).then(|| service_tone(service.indicator));
            vec![
                gutter(TargetKey::Service(&service.name), view.selected.as_deref()),
                Cell::dim(if at == 0 { SERVICE_LABEL } else { "" }),
                Cell::new(service.name.clone(), Some(row.unwrap_or(Tone::Bold))),
                Cell::new(service_glyph(service.indicator), Some(service_tone(service.indicator))),
                Cell::new(
                    service.error.clone().unwrap_or_else(|| service.description.clone()),
                    Some(if service.error.is_none() {
                        row.unwrap_or(Tone::Ok)
                    } else {
                        Tone::Dim
                    }),
                ),
                Cell::new(
                    truncate_display(&service.degraded.join(" / "), layout.service),
                    Some(row.unwrap_or(Tone::Dim)),
                ),
            ]
        })
        .collect();
    render_cells(&rows, paint)
        .into_iter()
        .enumerate()
        .flat_map(
            |(at, line)| match quota_session_under(&panel.services[at].name, &panel.quota_sessions) {
                None => vec![line],
                Some(session) => {
                    let text = quota_session_line(session, panel.now_ms, clock.offset_minutes);
                    vec![line, format!("{indent}{}", paint.paint(&text, Tone::Dim))]
                }
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::term::Paint;
    use crate::watch::core::types::quota::QuotaSessionMode;
    use crate::watch::core::view::Clock;

    fn service(name: &str, indicator: ServiceIndicator) -> ServiceCard {
        ServiceCard {
            name: name.to_string(),
            page_url: format!("https://status.{name}.example"),
            indicator,
            description: if indicator == ServiceIndicator::None {
                "All Systems Operational".to_string()
            } else {
                "Partially Degraded Service".to_string()
            },
            degraded: if indicator == ServiceIndicator::None {
                Vec::new()
            } else {
                vec!["claude.ai (degraded_performance)".to_string()]
            },
            error: None,
        }
    }

    fn session_row(cli: &str) -> QuotaSessionModeRow {
        crate::test_support::session_mode_row(cli, QuotaSessionMode::Auto)
    }

    #[test]
    fn a_degraded_service_stands_out_and_an_operational_one_takes_no_colour() {
        let mut panel = WatchPanel::empty(0, 0, None);
        panel.services = vec![
            service("Claude", ServiceIndicator::Minor),
            service("OpenAI", ServiceIndicator::None),
        ];
        let layout = super::super::layout::watch_layout(Some(120), None, None, None);
        let view = WatchView {
            selected: Some("service:Claude".to_string()),
            ..WatchView::default()
        };
        let plain = service_block(&panel, Canvas::new(Paint::new(false), &layout, Clock::new(0)), &view);
        assert_eq!(plain.len(), 2, "no CLI rows, no second lines: {plain:?}");
        assert!(
            plain[0].contains("›") && plain[0].contains("SERVICE") && plain[0].contains("▲"),
            "{plain:?}"
        );
        assert!(
            plain[0].contains("Partially Degraded Service") && plain[0].contains("claude.ai (degraded_performance)")
        );
        assert!(
            plain[1].contains("OpenAI") && plain[1].contains('●') && !plain[1].contains("SERVICE"),
            "{plain:?}"
        );
        let coloured = service_block(
            &panel,
            Canvas::new(Paint::new(true), &layout, Clock::new(0)),
            &WatchView::default(),
        );
        assert!(
            coloured[0].contains("\x1b[33mPartially Degraded Service"),
            "{coloured:?}"
        );
        // The operational row's description is green only as a state mark; its name is bold, never yellow or red.
        assert!(
            !coloured[1].contains("\x1b[33m") && !coloured[1].contains("\x1b[31m"),
            "{coloured:?}"
        );
        assert!(
            service_block(
                &WatchPanel::empty(0, 0, None),
                Canvas::new(Paint::new(false), &layout, Clock::new(0)),
                &view
            )
            .is_empty()
        );
    }

    #[test]
    fn the_session_line_hangs_under_the_service_row_of_its_cli_only() {
        let mut panel = WatchPanel::empty(0, 0, None);
        panel.services = vec![
            service("Claude", ServiceIndicator::None),
            service("OpenAI", ServiceIndicator::None),
            service("GitHub", ServiceIndicator::None),
        ];
        panel.quota_sessions = vec![session_row("claude")];
        let layout = super::super::layout::watch_layout(Some(120), None, None, None);
        let rows = service_block(
            &panel,
            Canvas::new(Paint::new(false), &layout, Clock::new(0)),
            &WatchView::default(),
        );
        // Claude has its line; OpenAI has no row for codex; GitHub has no CLI.
        assert_eq!(rows.len(), 4, "{rows:?}");
        assert!(
            rows[0].contains("Claude") && rows[1].trim_start().starts_with("session:"),
            "{rows:?}"
        );
        assert!(
            rows[1].starts_with(&" ".repeat(1 + 2 + SERVICE_LABEL.len() + 2)),
            "{rows:?}"
        );
        assert_eq!(quota_session_under("OpenAI", &panel.quota_sessions), None);
        assert_eq!(quota_session_under("GitHub", &panel.quota_sessions), None);
        panel.quota_sessions = vec![session_row("codex")];
        assert!(quota_session_under("OpenAI", &panel.quota_sessions).is_some());
    }
}
