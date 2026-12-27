//! The session days and the waits of the page.

use super::{Html, bar, escape, legend, table_html};
use crate::events::core::record::State;
use crate::iso;
use crate::msg;
use crate::stats::core::cells;
use crate::stats::core::fmt::duration;
use crate::stats::core::notes::day_note_lines;
use crate::stats::core::report::Report;

pub(super) fn sessions(report: &Report) -> String {
    let mut out = Html::default();
    out += format!(
        "<h2>{}</h2>",
        escape(&msg!("stats.sessions_title", "セッションの 1 日"))
    );
    let table = cells::days(report);
    if table.is_some() {
        out += legend(
            &State::ALL
                .iter()
                .map(|state| (state.as_str(), state.as_str().to_string()))
                .collect::<Vec<_>>(),
        );
    } else {
        out += format!("<p class=\"muted\">{}</p>", escape(cells::sessions_none().trim()));
    }
    let notes = day_note_lines(&report.day_notes);
    if !notes.is_empty() {
        out += format!(
            "<p class=\"muted\">{}</p><ul>",
            escape(
                msg!(
                    "stats.sessions_note",
                    "  数えていない時間（busy・waiting・idle のどれにも入れていない）:"
                )
                .trim()
            )
        );
        for line in &notes {
            out += format!("<li class=\"muted\">{}</li>", escape(line));
        }
        out += "</ul>";
    }
    let mut days: Vec<&String> = report.days.iter().map(|row| &row.day).collect();
    days.sort();
    days.dedup();
    for day in days {
        out += format!("<h3>{}</h3>", escape(day));
        for row in report.days.iter().filter(|row| &row.day == day) {
            let parts: Vec<(&str, i64)> = State::ALL
                .iter()
                .zip(row.ms)
                .map(|(state, ms)| (state.as_str(), ms))
                .collect();
            let title = parts
                .iter()
                .filter(|(_, ms)| *ms > 0)
                .map(|(name, ms)| format!("{name} {}", duration(*ms)))
                .collect::<Vec<_>>()
                .join(", ");
            out += format!(
                "<div class=\"row\"><span class=\"name\" title=\"{}\">{}</span>{}<span class=\"val\">{}</span></div>",
                escape(&row.session),
                escape(&row.session),
                bar(&parts, iso::DAY_MS, &title),
                escape(&title)
            );
        }
    }
    if let Some(table) = table {
        out += table_html(&table);
    }
    out.0
}

pub(super) fn waiting(report: &Report) -> String {
    let mut out = Html::default();
    out += format!("<h2>{}</h2>", escape(&msg!("stats.waiting_title", "ユーザ待ち")));
    out += format!(
        "<p>{}</p>",
        escape(
            msg!(
                "stats.waiting_total",
                "  waiting にいた時間の合計: {length}（{count} 回）",
                length = duration(report.wait_total_ms),
                count = report.wait_count
            )
            .trim()
        )
    );
    if report.codex_present {
        out += format!(
            "<p class=\"muted\">{}</p>",
            escape(
                msg!(
                    "stats.waiting_codex",
                    "  Codex の待ちは観測できない（watch が読む Codex のセッションに waiting の状態が無い）。上の合計と一覧は Claude だけ。"
                )
                .trim()
            )
        );
    }
    let longest = report.waits.first().map_or(1, |wait| wait.ms).max(1);
    for wait in &report.waits {
        out += format!(
            "<div class=\"row\"><span class=\"name\">{}</span>{}<span class=\"val\">{}</span></div>",
            escape(&wait.session),
            bar(&[("waiting", wait.ms)], longest, &duration(wait.ms)),
            escape(&duration(wait.ms))
        );
    }
    if let Some(table) = cells::waits(report) {
        out += table_html(&table);
    }
    out.0
}
