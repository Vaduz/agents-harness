//! The report as text for the terminal. Pure.

use super::cells::{self, Table};
use super::fmt::{duration, offset};
use super::notes::day_note_lines;
use super::report::Report;
use crate::iso;
use crate::msg;
use crate::watch::core::text_width::{display_width, pad_display};

/// Which of the four totals are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sections {
    pub issues: bool,
    pub sessions: bool,
    pub waiting: bool,
    pub quota: bool,
}

impl Sections {
    pub const ALL: Sections = Sections {
        issues: true,
        sessions: true,
        waiting: true,
        quota: true,
    };
}

/// Columns, left-aligned and padded to the widest cell (by display width, so Japanese words line up), two spaces apart. The last column is not padded.
pub fn grid(rows: &[Vec<String>]) -> Vec<String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|cell| display_width(cell))
                .max()
                .unwrap_or(0)
        })
        .collect();
    rows.iter()
        .map(|row| {
            let last = row.len().saturating_sub(1);
            row.iter()
                .enumerate()
                .map(|(index, cell)| {
                    if index == last {
                        cell.clone()
                    } else {
                        pad_display(cell, widths[index])
                    }
                })
                .collect::<Vec<_>>()
                .join("  ")
        })
        .collect()
}

/// What the head of the report says about the span and the log: the span, who it is about, when the log began, and the lines that could not be read.
pub fn head(report: &Report, scope: &str) -> Vec<String> {
    let span = format!(
        "{} - {} ({})",
        iso::local_minute(report.span.from_ms, report.offset_minutes),
        iso::local_minute(report.span.to_ms, report.offset_minutes),
        offset(report.offset_minutes)
    );
    let mut lines = vec![msg!(
        "stats.head_span",
        "期間: {span}  対象: {scope}",
        span = span,
        scope = scope
    )];
    lines.push(match report.begins_ms {
        Some(begins) => msg!(
            "stats.head_begins",
            "記録の始まり: {begins}（これより前の時間は 0 ではなく「記録が無い」）",
            begins = iso::local_minute(begins, report.offset_minutes)
        ),
        None => msg!(
            "stats.head_no_log",
            "イベントの記録がまだ無い（watch が書き始めると、ここに始まりの時刻が出る）"
        ),
    });
    if let Some(sentence) = &report.foreign {
        lines.push(sentence.clone());
        lines.push(msg!(
            "stats.head_foreign",
            "セッションの表とクォータのトークンには、このリポジトリの場所の、どの記録にも名前の無い会話を数える。別のリポジトリの会話が含まれることがある。"
        ));
    }
    if report.skipped_lines > 0 {
        lines.push(msg!(
            "stats.head_skipped",
            "読めなかった行: {count}",
            count = report.skipped_lines
        ));
    }
    lines
}

/// The lines of a table: the head, then the rows, indented.
fn lines_of(table: Table, indent: &str) -> impl Iterator<Item = String> {
    let mut rows = vec![table.head];
    rows.extend(table.rows);
    grid(&rows).into_iter().map(move |line| format!("{indent}{line}"))
}

fn issues(report: &Report) -> Vec<String> {
    let mut lines = vec![msg!("stats.issues_title", "Issue ごとの所要")];
    if report.foreign.is_some() {
        lines.push(cells::issues_foreign());
        return lines;
    }
    let Some(table) = cells::issues(report) else {
        lines.push(msg!("stats.issues_none", "  この期間に担当は無い"));
        return lines;
    };
    lines.extend(lines_of(table, "  "));
    lines.push(msg!(
        "stats.issues_note",
        "  トークンは、担当の clone のセッションが割り当てから終わり（終わっていなければ今）までに使った分。Claude の subagent を含まない。"
    ));
    lines
}

fn sessions(report: &Report) -> Vec<String> {
    let mut lines = vec![msg!("stats.sessions_title", "セッションの 1 日")];
    match cells::days(report) {
        Some(table) => lines.extend(lines_of(table, "  ")),
        None => lines.push(cells::sessions_none()),
    }
    let notes: Vec<String> = day_note_lines(&report.day_notes)
        .into_iter()
        .map(|line| format!("  {line}"))
        .collect();
    if !notes.is_empty() {
        lines.push(msg!(
            "stats.sessions_note",
            "  数えていない時間（busy・waiting・idle のどれにも入れていない）:"
        ));
        lines.extend(notes);
    }
    lines
}

fn waiting(report: &Report) -> Vec<String> {
    let mut lines = vec![msg!("stats.waiting_title", "ユーザ待ち")];
    lines.push(msg!(
        "stats.waiting_total",
        "  waiting にいた時間の合計: {length}（{count} 回）",
        length = duration(report.wait_total_ms),
        count = report.wait_count
    ));
    if report.codex_present {
        lines.push(msg!(
            "stats.waiting_codex",
            "  Codex の待ちは観測できない（watch が読む Codex のセッションに waiting の状態が無い）。上の合計と一覧は Claude だけ。"
        ));
    }
    if let Some(table) = cells::waits(report) {
        lines.push(msg!("stats.waiting_list", "  長かった順:"));
        lines.extend(lines_of(table, "    "));
    }
    lines
}

fn quota(report: &Report) -> Vec<String> {
    let mut lines = vec![msg!("stats.quota_title", "クォータの推移")];
    if report.quota.is_empty() {
        lines.push(msg!(
            "stats.quota_none",
            "  この期間のクォータの読みは無い（watch がクォータを読んでいないか、記録が始まる前）"
        ));
        return lines;
    }
    for series in &report.quota {
        lines.push(format!("  {} {}", series.backend, series.window));
        lines.extend(lines_of(cells::quota(report, series), "    "));
    }
    lines.push(msg!(
        "stats.quota_note",
        "  トークンは、同じ backend のセッションがその読みの間に使った分。Claude の subagent を含まない。"
    ));
    lines
}

/// The whole text.
pub fn render(report: &Report, scope: &str, sections: Sections) -> String {
    let mut blocks = vec![head(report, scope)];
    if sections.issues {
        blocks.push(issues(report));
    }
    if sections.sessions {
        blocks.push(sessions(report));
    }
    if sections.waiting {
        blocks.push(waiting(report));
    }
    if sections.quota {
        blocks.push(quota(report));
    }
    blocks
        .iter()
        .map(|block| block.join("\n"))
        .collect::<Vec<_>>()
        .join("\n\n")
        + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::core::report::sample;

    #[test]
    fn a_grid_lines_up_cells_of_double_width_characters_by_their_display_width() {
        let lines = grid(&[
            vec!["作業中".to_string(), "x".to_string()],
            vec!["ab".to_string(), "y".to_string()],
        ]);
        assert_eq!(lines, ["作業中  x", "ab      y"]);
    }

    #[test]
    fn the_head_says_when_the_log_began_and_that_before_it_there_is_no_record_and_counts_unread_lines() {
        let text = head(&sample(), "マシン全体").join("\n");
        assert!(text.contains("記録の始まり: 2026-11-10 06:00"), "{text}");
        assert!(text.contains("「記録が無い」"), "{text}");
        assert!(text.contains("読めなかった行: 2"), "{text}");
        assert!(text.contains("UTC+00:00") && text.contains("マシン全体"), "{text}");
    }

    #[test]
    fn a_log_that_has_not_begun_says_so_instead_of_showing_a_time() {
        let mut report = sample();
        report.begins_ms = None;
        report.skipped_lines = 0;
        assert!(head(&report, "x").join("\n").contains("まだ無い"));
    }

    #[test]
    fn the_four_totals_are_all_in_the_text_with_what_is_not_known_said_and_not_zero() {
        let text = render(&sample(), "マシン全体", Sections::ALL);
        for title in ["Issue ごとの所要", "セッションの 1 日", "ユーザ待ち", "クォータの推移"] {
            assert!(text.contains(title), "{title}\n{text}");
        }
        // The Issue with a reading shows its figures; the one whose transcript cannot be read says so.
        assert!(text.contains("1.2k") && text.contains("3.4k"), "{text}");
        assert!(text.contains("読めない"), "{text}");
        // The first six hours of the day are before the log.
        assert!(
            text.contains("記録が無い 6h00m") || text.contains("記録が無い 6h"),
            "{text}"
        );
        assert!(text.contains("合計: 10m（1 回）"), "{text}");
        assert!(text.contains("Codex の待ちは観測できない"), "{text}");
        assert!(text.contains("subagent を含まない"), "{text}");
    }

    #[test]
    fn only_the_sections_asked_for_are_shown() {
        let only_wait = Sections {
            issues: false,
            sessions: false,
            waiting: true,
            quota: false,
        };
        let text = render(&sample(), "x", only_wait);
        assert!(text.contains("ユーザ待ち"));
        assert!(!text.contains("Issue ごとの所要") && !text.contains("クォータの推移"));
    }
}
