//! The Issues section of the page.

use super::{Html, bar, escape, legend, table_html};
use crate::msg;
use crate::stats::core::cells::{self, stage_label};
use crate::stats::core::fmt::duration;
use crate::stats::core::report::Report;

pub(super) fn issues(report: &Report) -> String {
    let mut out = Html::default();
    out += format!("<h2>{}</h2>", escape(&msg!("stats.issues_title", "Issue ごとの所要")));
    if report.foreign.is_some() {
        out += format!("<p class=\"muted\">{}</p>", escape(cells::issues_foreign().trim()));
        return out.0;
    }
    let Some(table) = cells::issues(report) else {
        out += format!(
            "<p class=\"muted\">{}</p>",
            escape(msg!("stats.issues_none", "  この期間に担当は無い").trim())
        );
        return out.0;
    };
    let longest = report
        .issues
        .iter()
        .map(|row| row.total_ms.unwrap_or(0))
        .max()
        .unwrap_or(1)
        .max(1);
    out += legend(&[
        ("work", msg!("stats.html_work", "割り当て→報告")),
        ("review", msg!("stats.html_review", "報告→受け入れ")),
    ]);
    for row in &report.issues {
        let work = match (row.run.reported_ms, row.run.accepted_ms) {
            (Some(reported), Some(_)) => reported - row.run.assigned_ms,
            (None, Some(accepted)) => accepted - row.run.assigned_ms,
            _ => 0,
        };
        let review = row.review_ms.unwrap_or(0);
        let value = match row.total_ms {
            Some(total) => duration(total),
            None => stage_label(row.stage),
        };
        let title = format!("{} / {}", duration(work), duration(review));
        out += format!(
            "<div class=\"row\"><span class=\"name\">#{} {}</span>{}<span class=\"val\">{}</span></div>",
            escape(&row.run.issue),
            escape(&row.run.clone),
            bar(&[("work", work), ("review", review)], longest, &title),
            escape(&value)
        );
    }
    out += table_html(&table);
    out += format!(
        "<p class=\"muted\">{}</p>",
        escape(
            msg!(
                "stats.issues_note",
                "  トークンは、担当の clone のセッションが割り当てから終わり（終わっていなければ今）までに使った分。Claude の subagent を含まない。"
            )
            .trim()
        )
    );
    out.0
}
