//! The columns and cells of the tables of a report, defined once for the terminal and the page. Pure.
//!
//! A table that would have no row is None, so neither output draws a head with nothing under it.

use super::fmt::{duration, usage_columns};
use super::report::{QuotaSeries, Report, Stage};
use crate::events::core::record::State;
use crate::iso;
use crate::msg;

/// The head of a table and its rows, each with one cell for each column.
pub struct Table {
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    fn unless_empty(head: Vec<String>, rows: Vec<Vec<String>>) -> Option<Table> {
        (!rows.is_empty()).then_some(Table { head, rows })
    }
}

/// The word for a stage.
pub fn stage_label(stage: Stage) -> String {
    match stage {
        Stage::Accepted => msg!("stats.stage_accepted", "受け入れ済み"),
        Stage::Withdrawn => msg!("stats.stage_withdrawn", "取り下げ"),
        Stage::Reported => msg!("stats.stage_reported", "報告済み"),
        Stage::Working => msg!("stats.stage_working", "作業中"),
    }
}

/// What is said in place of the table of the Issues when the records of the repository are another's (the head says whose).
pub fn issues_foreign() -> String {
    msg!("stats.issues_foreign", "  記録の持ち主が別なので、Issue は出さない")
}

/// What is said in place of the table of the session days when no session was observed.
pub fn sessions_none() -> String {
    msg!("stats.sessions_none", "  この期間に観測したセッションは無い")
}

fn token_head() -> [String; 4] {
    [
        msg!("stats.col_in", "入力"),
        msg!("stats.col_out", "出力"),
        msg!("stats.col_cache_read", "キャッシュ読"),
        msg!("stats.col_cache_write", "キャッシュ書"),
    ]
}

/// The time each Issue took.
pub fn issues(report: &Report) -> Option<Table> {
    let mut head = vec![
        msg!("stats.col_issue", "Issue"),
        msg!("stats.col_clone", "clone"),
        msg!("stats.col_stage", "段階"),
        msg!("stats.col_total", "割り当て→受け入れ"),
        msg!("stats.col_review", "報告→受け入れ"),
        msg!("stats.col_rejections", "差し戻し"),
    ];
    head.extend(token_head());
    let rows = report
        .issues
        .iter()
        .map(|row| {
            let mut cells = vec![
                format!("#{}", row.run.issue),
                row.run.clone.clone(),
                stage_label(row.stage),
                row.total_ms.map_or("-".into(), duration),
                row.review_ms.map_or("-".into(), duration),
                row.run.rejections.to_string(),
            ];
            cells.extend(usage_columns(&row.tokens));
            cells
        })
        .collect();
    Table::unless_empty(head, rows)
}

/// Each session's day.
pub fn days(report: &Report) -> Option<Table> {
    let mut head = vec![
        msg!("stats.col_day", "日"),
        msg!("stats.col_session", "セッション"),
        msg!("stats.col_clone", "clone"),
    ];
    head.extend(State::ALL.iter().map(|state| state.as_str().to_string()));
    let rows = report
        .days
        .iter()
        .map(|row| {
            let mut cells = vec![
                row.day.clone(),
                row.session.clone(),
                row.clone.clone().unwrap_or_else(|| "-".into()),
            ];
            cells.extend(
                row.ms
                    .iter()
                    .map(|ms| if *ms == 0 { "-".to_string() } else { duration(*ms) }),
            );
            cells
        })
        .collect();
    Table::unless_empty(head, rows)
}

/// The longest waits.
pub fn waits(report: &Report) -> Option<Table> {
    let head = vec![
        msg!("stats.col_session", "セッション"),
        msg!("stats.col_clone", "clone"),
        msg!("stats.col_started", "始まった時刻"),
        msg!("stats.col_length", "長さ"),
    ];
    let rows = report
        .waits
        .iter()
        .map(|wait| {
            vec![
                wait.session.clone(),
                wait.clone.clone().unwrap_or_else(|| "-".into()),
                iso::local_minute(wait.start_ms, report.offset_minutes),
                duration(wait.ms),
            ]
        })
        .collect();
    Table::unless_empty(head, rows)
}

/// The cycles of one quota window.
pub fn quota(report: &Report, series: &QuotaSeries) -> Table {
    let mut head = vec![
        msg!("stats.col_from", "最初の読み"),
        msg!("stats.col_to", "最後の読み"),
        msg!("stats.col_percent", "% (最初→最後・最大)"),
        msg!("stats.col_resets", "戻る時刻"),
    ];
    head.extend(token_head());
    let local = |ms: i64| iso::local_minute(ms, report.offset_minutes);
    let rows = series
        .cycles
        .iter()
        .map(|cycle| {
            let mut cells = vec![
                local(cycle.start_ms),
                local(cycle.end_ms),
                msg!(
                    "stats.percent_cell",
                    "{first} → {last}（{max}）",
                    first = format!("{:.0}", cycle.first_percent),
                    last = format!("{:.0}", cycle.last_percent),
                    max = format!("{:.0}", cycle.max_percent)
                ),
                cycle.resets_ms.map_or("-".into(), local),
            ];
            cells.extend(usage_columns(&cycle.tokens));
            cells
        })
        .collect();
    Table { head, rows }
}
