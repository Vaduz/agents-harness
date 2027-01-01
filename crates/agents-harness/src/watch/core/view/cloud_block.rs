//! The Workers in cloud sessions: one row each, under the sessions of this machine and apart from them. A row cannot be selected, since no verb applies to it, and it has no column for what this machine cannot
//! know (busy or idle, model, context, CPU, memory, activity).

use super::blocks::heading;
use crate::tasks::core::state::Phase;
use crate::watch::core::term::{Cell, Paint, format_uptime, render_cells};
use crate::watch::core::text_width::truncate_display;
use crate::watch::core::types::cloud::{CloudTask, CloudWorkerRow, phase_seconds};
use crate::watch::core::types::{event::Tone, panel::WatchPanel};

/// The longest repository name a row shows, in columns.
const REPO_WIDTH: usize = 24;

fn task_cells(row: &CloudWorkerRow, now_ms: i64) -> [Cell; 3] {
    let dim = || Cell::new("-", Some(Tone::Dim));
    match &row.task {
        CloudTask::Unread | CloudTask::Free => [dim(), dim(), dim().right()],
        CloudTask::Held {
            issue,
            phase,
            pr,
            since_ms,
        } => [
            Cell::new(
                format!("#{issue} {}", phase.label()),
                Some(if *phase == Phase::Reported { Tone::Ok } else { Tone::Dim }),
            ),
            Cell::new(
                pr.map_or_else(|| "-".to_string(), |number| format!("#{number}")),
                Some(Tone::Dim),
            ),
            Cell::new(format_uptime(phase_seconds(*since_ms, now_ms)), Some(Tone::Dim)).right(),
        ],
    }
}

/// Nothing with no cloud Worker recorded. The three columns of the task are drawn only while the tasks are read, so that `-` always means that there is none.
pub fn cloud_block(panel: &WatchPanel, paint: Paint) -> Vec<String> {
    if panel.cloud_workers.is_empty() {
        return Vec::new();
    }
    let with_tasks = panel.cloud_workers.iter().any(|row| row.task != CloudTask::Unread);
    let mut labels = vec!["CLOUD", "REPO"];
    if with_tasks {
        labels.extend(["TASK", "PR", "FOR"]);
    }
    let mut table = vec![heading(&labels)];
    for row in &panel.cloud_workers {
        let mut cells = vec![
            Cell::plain(row.name.clone()),
            Cell::new(truncate_display(&row.repo, REPO_WIDTH), Some(Tone::Dim)),
        ];
        if with_tasks {
            cells.extend(task_cells(row, panel.now_ms));
        }
        table.push(cells);
    }
    render_cells(&table, paint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::targets::watch_targets;
    use crate::watch::core::view::layout::watch_layout;
    use crate::watch::core::view::panel::{panel_key, render_watch_panel};
    use crate::watch::core::view::{Canvas, Clock, WatchView};

    const NOW: i64 = 1_800_000_000_000;

    fn held(phase: Phase, pr: Option<u64>) -> CloudTask {
        CloudTask::Held {
            issue: "220".to_string(),
            phase,
            pr,
            since_ms: Some(NOW - 12 * 60_000),
        }
    }

    fn worker(name: &str, task: CloudTask) -> CloudWorkerRow {
        CloudWorkerRow {
            name: name.to_string(),
            repo: "app".to_string(),
            task,
        }
    }

    fn panel(workers: Vec<CloudWorkerRow>) -> WatchPanel {
        let mut panel = WatchPanel::empty(NOW, NOW - 1_000, None);
        let mut session = crate::test_support::session_row();
        session.pid = 7;
        session.name = "a session".to_string();
        panel.sessions = Some(vec![session]);
        panel.cloud_workers = workers;
        panel
    }

    fn drawn(panel: &WatchPanel, columns: usize, rows: Option<usize>) -> Vec<String> {
        let layout = watch_layout(Some(columns), rows, None, None);
        let canvas = Canvas::new(Paint::new(false), &layout, Clock::new(0));
        render_watch_panel(panel, canvas, &WatchView::default())
    }

    /// The cells of the row that holds `name`, without the frame.
    fn cells(rows: &[String], name: &str) -> Vec<String> {
        rows.iter()
            .find(|row| row.contains(name))
            .unwrap_or_else(|| panic!("{name}: {rows:?}"))
            .trim_matches(['│', ' '])
            .split_whitespace()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn a_row_says_the_task_that_is_held_and_a_dash_where_there_is_none() {
        let panel = panel(vec![
            worker("cloud-1", held(Phase::Working, None)),
            worker("cloud-2", held(Phase::Reported, Some(225))),
            worker("cloud-3", CloudTask::Free),
        ]);
        let rows = drawn(&panel, 100, None);
        assert_eq!(cells(&rows, "CLOUD"), ["CLOUD", "REPO", "TASK", "PR", "FOR"]);
        let (issue, pr) = (format!("#{}", 220), format!("#{}", 225));
        let working = Phase::Working.label();
        assert_eq!(
            cells(&rows, "cloud-1"),
            ["cloud-1", "app", &issue, &working, "-", "12m"]
        );
        let reported = Phase::Reported.label();
        assert_eq!(
            cells(&rows, "cloud-2"),
            ["cloud-2", "app", &issue, &reported, &pr, "12m"]
        );
        assert_eq!(cells(&rows, "cloud-3"), ["cloud-3", "app", "-", "-", "-"]);
        // The sessions come first.
        let at = |needle: &str| rows.iter().position(|row| row.contains(needle)).unwrap();
        assert!(at("a session") < at("CLOUD"), "{rows:?}");
    }

    #[test]
    fn the_task_columns_are_there_only_while_the_tasks_are_read() {
        let rows = drawn(&panel(vec![worker("cloud-1", CloudTask::Unread)]), 100, None);
        assert_eq!(cells(&rows, "CLOUD"), ["CLOUD", "REPO"]);
        assert_eq!(cells(&rows, "cloud-1"), ["cloud-1", "app"]);
    }

    #[test]
    fn with_no_cloud_worker_the_screen_and_the_json_are_as_without_them() {
        let none = panel(Vec::new());
        let one = panel(vec![worker("cloud-1", CloudTask::Free)]);
        assert!(!drawn(&none, 100, None).iter().any(|row| row.contains("CLOUD")));
        assert!(none.to_json().get("cloudWorkers").is_none());
        // The block, its heading and the blank line before it are all that one adds.
        assert_eq!(drawn(&one, 100, None).len(), drawn(&none, 100, None).len() + 3);
        assert_eq!(one.to_json()["cloudWorkers"][0]["name"], "cloud-1");
        // It is shown whether or not the sessions are read.
        let mut unread = one.clone();
        unread.sessions = None;
        assert!(drawn(&unread, 100, None).iter().any(|row| row.contains("cloud-1")));
    }

    #[test]
    fn the_json_has_the_values_of_the_row_and_tells_none_from_not_read() {
        let json = panel(vec![
            worker("cloud-1", held(Phase::Reported, Some(225))),
            worker("cloud-2", CloudTask::Free),
            worker("cloud-3", CloudTask::Unread),
        ])
        .to_json();
        let rows = &json["cloudWorkers"];
        assert_eq!(
            rows[0]["task"],
            serde_json::json!({ "issue": "220", "phase": "reported", "pr": 225, "sinceMs": NOW - 720_000, "phaseSeconds": 720 })
        );
        assert!(rows[1]["task"].is_null() && rows[1].get("task").is_some());
        assert!(rows[2].get("task").is_none());
    }

    #[test]
    fn the_rows_stay_inside_the_frame_and_add_nothing_to_choose() {
        let mut long = worker("cloud-1", held(Phase::Reported, Some(123_456)));
        long.repo = "a-repository-with-a-very-long-directory-name".to_string();
        let with = panel(vec![long]);
        let without = panel(Vec::new());
        for (columns, rows) in [(40, Some(12)), (74, Some(8)), (80, None), (200, Some(60))] {
            let layout = watch_layout(Some(columns), rows, None, None);
            let lines = drawn(&with, columns, rows);
            assert!(
                lines
                    .iter()
                    .all(|line| crate::watch::core::text_width::display_width(line) <= layout.width),
                "{columns}x{rows:?}: {lines:?}"
            );
            assert!(lines.len() <= layout.height, "{columns}x{rows:?}: {}", lines.len());
        }
        assert_eq!(watch_targets(&with), watch_targets(&without));
    }

    #[test]
    fn a_new_panel_is_printed_for_a_change_of_the_task_and_not_for_the_time() {
        let mut panel = panel(vec![worker("cloud-1", held(Phase::Working, None))]);
        let key = panel_key(&panel);
        panel.now_ms += 3_600_000;
        assert_eq!(panel_key(&panel), key);
        panel.cloud_workers[0].task = held(Phase::Working, Some(225));
        assert_ne!(panel_key(&panel), key);
    }
}
