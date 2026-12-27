//! The quota section of the page: a line chart of each window, and a table of its cycles.

use super::{Html, escape, table_html};
use crate::iso;
use crate::msg;
use crate::stats::core::cells;
use crate::stats::core::report::{QuotaSeries, Report};

const CHART_W: f64 = 720.0;
const CHART_H: f64 = 180.0;
const PAD_L: f64 = 36.0;
const PAD_B: f64 = 20.0;

fn quota_chart(report: &Report, series: &QuotaSeries) -> String {
    // The chart starts where the readings do: a span longer than the log would leave the line a speck at the right edge.
    let first = series.points.first().map_or(report.span.from_ms, |(at, _)| *at);
    let begin = report.span.from_ms.max(report.begins_ms.unwrap_or(first).min(first));
    let (from, to) = (begin as f64, report.span.to_ms as f64);
    let x = |at: i64| PAD_L + (at as f64 - from) / (to - from).max(1.0) * (CHART_W - PAD_L - 8.0);
    let y = |percent: f64| 8.0 + (1.0 - percent.clamp(0.0, 100.0) / 100.0) * (CHART_H - PAD_B - 8.0);
    let mut svg = Html::default();
    svg += format!(
        "<svg viewBox=\"0 0 {CHART_W} {CHART_H}\" role=\"img\" aria-label=\"{}\">",
        escape(&format!("{} {}", series.backend, series.window))
    );
    for percent in [0.0, 25.0, 50.0, 75.0, 100.0] {
        svg += format!(
            "<line class=\"grid\" x1=\"{PAD_L}\" x2=\"{}\" y1=\"{:.1}\" y2=\"{:.1}\"/><text x=\"2\" y=\"{:.1}\">{percent:.0}%</text>",
            CHART_W - 8.0,
            y(percent),
            y(percent),
            y(percent) + 4.0
        );
    }
    for cycle in series.cycles.iter().skip(1) {
        svg += format!(
            "<line class=\"cycle\" x1=\"{0:.1}\" x2=\"{0:.1}\" y1=\"8\" y2=\"{1}\"/>",
            x(cycle.start_ms),
            CHART_H - PAD_B
        );
    }
    // A reading is written when the value moves, so a value holds until the next reading: the line is a step, and the last one runs to the end of the span.
    let mut points: Vec<String> = Vec::new();
    for (index, (at, percent)) in series.points.iter().enumerate() {
        points.push(format!("{:.1},{:.1}", x(*at), y(*percent)));
        let next = series
            .points
            .get(index + 1)
            .map_or(report.span.to_ms, |(next, _)| *next);
        points.push(format!("{:.1},{:.1}", x(next), y(*percent)));
    }
    svg += format!("<polyline class=\"line\" points=\"{}\"/>", points.join(" "));
    svg += format!(
        "<text x=\"{PAD_L}\" y=\"{}\">{}</text><text x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text></svg>",
        CHART_H - 4.0,
        escape(&iso::local_minute(begin, report.offset_minutes)),
        CHART_W - 8.0,
        CHART_H - 4.0,
        escape(&iso::local_minute(report.span.to_ms, report.offset_minutes))
    );
    svg.0
}

pub(super) fn quota(report: &Report) -> String {
    let mut out = Html::default();
    out += format!("<h2>{}</h2>", escape(&msg!("stats.quota_title", "quota の推移")));
    if report.quota.is_empty() {
        out += format!(
            "<p class=\"muted\">{}</p>",
            escape(
                msg!(
                    "stats.quota_none",
                    "  この期間の quota の読みは無い（watch が quota を読んでいないか、記録が始まる前）"
                )
                .trim()
            )
        );
        return out.0;
    }
    for series in &report.quota {
        out += format!(
            "<h3>{} {}</h3>{}",
            escape(&series.backend),
            escape(&series.window),
            quota_chart(report, series)
        );
        out += table_html(&cells::quota(report, series));
    }
    out += format!(
        "<p class=\"muted\">{}</p>",
        escape(
            msg!(
                "stats.quota_note",
                "  トークンは、同じ backend のセッションがその読みの間に使った分。Claude の subagent を含まない。"
            )
            .trim()
        )
    );
    out.0
}
