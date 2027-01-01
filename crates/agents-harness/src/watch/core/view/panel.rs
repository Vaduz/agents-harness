//! Assembles the body sections and the log panes into one screen.
//!
//! The sections themselves are `blocks`, `services` and `lines`, the panes are `panes`, and the row allocation is `layout`. What lives here
//! is the order they go in and the decision to fit them into the terminal's height. The panes are derived from the panel rather than listed: one per server,
//! plus the event log.

use super::blocks::{quota_block, server_block};
use super::cloud_block::cloud_block;
use super::layout::{inner_width, pane_budget};
use super::lines::{machine_line, repo_lines, settings_file_line, ssh_line, version_line};
use super::panes::{heading_for, pane_fit, pane_rows};
use super::services::service_block;
use super::session_block::session_block;
use super::{Canvas, PaneBudget, WatchView, pane_names_of, self_title, since};
use crate::msg;
use crate::watch::core::term::{BODY_INDENT, FramePane, Paint, frame};
use crate::watch::core::text_width::wrap_display;
use crate::watch::core::types::{event::Tone, panel::WatchPanel};

/// Joins sections with a single blank line between them; an empty section disappears.
fn join_blocks(blocks: Vec<Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for block in blocks.into_iter().filter(|block| !block.is_empty()) {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.extend(block);
    }
    out
}

/// The rows the frame costs at minimum: the blank lines above and below, and the two rules.
const FRAME_MIN_LINES: usize = 4;

/// The body inside the frame, above the log panes. Its row count decides the panes' share, which is why it is a separate function. Wrap first, then count:
/// a session title is not truncated, so one of them can become two or three rows inside the frame. Deciding the panes' share from the unwrapped count makes the
/// real screen taller than the terminal, and every redraw scrolls it by a screen, which reads as flicker. A body that will not fit is cut from the bottom,
/// since the sections are in the order worth reading.
fn panel_body(panel: &WatchPanel, canvas: Canvas, view: &WatchView) -> Vec<String> {
    let Canvas { paint, layout, .. } = canvas;
    // First, so that a short terminal does not cut it.
    let mut top = settings_file_line(panel, paint);
    top.extend(repo_lines(panel, canvas));
    top.extend(ssh_line(panel, paint, view));
    top.extend(machine_line(panel, paint));
    let blocks = vec![
        top,
        server_block(panel, paint, view),
        quota_block(panel, canvas),
        session_block(panel, canvas, view),
        // Below the sessions, so that a short terminal does not push a session out for a row of this one.
        cloud_block(panel, paint),
        service_block(panel, canvas, view),
        // On a short terminal the bottom goes first, and this is what can go.
        version_line(panel, paint, view),
    ];
    let wrapped: Vec<String> = join_blocks(blocks)
        .iter()
        .flat_map(|row| wrap_display(row, inner_width(layout), BODY_INDENT))
        .collect();
    wrapped
        .into_iter()
        .take(layout.height.saturating_sub(FRAME_MIN_LINES))
        .collect()
}

/// How many rows each pane will actually draw, so the caller knows how far the cursor can scroll. The cursor's position does not change the row count, so a
/// view with nothing selected is enough here.
fn watch_pane_budget(panel: &WatchPanel, canvas: Canvas, focus: Option<&str>) -> PaneBudget {
    pane_budget(
        canvas.layout,
        panel_body(panel, canvas, &WatchView::default()).len(),
        &pane_rows(panel, canvas),
        focus,
    )
}

/// How many entries each pane is currently showing, which is what the scroll limit needs. An entry can wrap to several rows, so using the row budget as an
/// entry count would report "nothing older to see" while older entries are still off screen.
pub fn watch_pane_entries(panel: &WatchPanel, canvas: Canvas, view: &WatchView) -> PaneBudget {
    let budget = watch_pane_budget(panel, canvas, view.focus.as_deref());
    pane_names_of(panel)
        .into_iter()
        .map(|name| {
            let rows = budget.get(&name).copied().unwrap_or(0);
            let entries = pane_fit(panel, &name, canvas, rows, view.scroll_of(&name)).entries;
            (name, entries)
        })
        .collect()
}

/// Does not draw an empty frame when the focused pane holds nothing (a log with nothing in it yet). The body is hidden, so otherwise the screen would offer no
/// clue at all.
fn fill_focused(mut panes: Vec<FramePane>, names: &[String], focus: Option<&str>, paint: Paint) -> Vec<FramePane> {
    let Some(focus) = focus else {
        return panes;
    };
    if let Some(at) = names.iter().position(|name| name == focus)
        && panes[at].lines.is_empty()
    {
        panes[at].lines = vec![paint.paint(&msg!("watch.panel.nothing_yet", "（まだ何も無い）"), Tone::Dim)];
    }
    panes
}

/// One panel. Deciding not to print the same thing again belongs to the caller.
pub fn render_watch_panel(panel: &WatchPanel, canvas: Canvas, view: &WatchView) -> Vec<String> {
    let Canvas { paint, layout, clock } = canvas;
    let title = msg!(
        "watch.panel.title",
        "{name}  {time}  稼働 {uptime}",
        name = self_title(panel.self_version.as_deref()),
        time = clock.time(panel.now_ms),
        uptime = since(panel.now_ms, Some(panel.started_at_ms))
    );
    let focus = view.focus.as_deref();
    // A focused pane hides the body, so that pane gets the whole frame.
    let body = if focus.is_none() {
        panel_body(panel, canvas, view)
    } else {
        Vec::new()
    };
    let budget = pane_budget(layout, body.len(), &pane_rows(panel, canvas), focus);
    let names = pane_names_of(panel);
    let panes: Vec<FramePane> = names
        .iter()
        .map(|name| {
            let rows = budget.get(name).copied().unwrap_or(0);
            FramePane {
                title: heading_for(name, panel.access.get(name), view, layout.width),
                lines: pane_fit(panel, name, canvas, rows, view.scroll_of(name)).lines,
            }
        })
        .collect();
    frame(
        &title,
        &body,
        &fill_focused(panes, &names, focus, paint),
        paint,
        layout.width,
    )
}

/// The key for not printing an unchanged panel again. The clock, the uptime and the countdown are left out: including them would make every second a different
/// key, and off a terminal the same panel would be appended once a second. The events need only a count (each row has already reached the terminal once), and an
/// access pane can change without its count changing, so its last row is part of the key.
pub fn panel_key(panel: &WatchPanel) -> String {
    format!(
        "{:?}",
        (
            &panel.repo,
            panel.last_pull.map(|pull| pull.at_ms),
            panel
                .servers
                .iter()
                .map(|s| (&s.server, s.state, &s.url, &s.mode, &s.owner))
                .collect::<Vec<_>>(),
            panel.events.len(),
            panel
                .access
                .iter()
                .map(|(name, pane)| (name, &pane.file, pane.rows.len(), pane.rows.last()))
                .collect::<Vec<_>>(),
            panel
                .quotas
                .iter()
                .map(|q| (
                    &q.label,
                    &q.plan,
                    &q.error,
                    q.stale,
                    q.windows
                        .iter()
                        .map(|w| (
                            &w.name,
                            w.used_percent.round() as i64,
                            panel.quota_trend(q, w).map(|trend| trend.glyphs())
                        ))
                        .collect::<Vec<_>>()
                ))
                .collect::<Vec<_>>(),
            panel.sessions.as_ref().map(|rows| rows
                .iter()
                .map(|s| (&s.name, &s.tree, &s.status, &s.model, s.context_tokens))
                .collect::<Vec<_>>()),
            // The activity bars change only when a tick turns over or the session's work crosses into another one, which is worth a new panel off a terminal.
            panel.sessions.as_ref().map(|rows| rows
                .iter()
                .map(|row| (row.pid, panel.activity_of(row).map(|bar| bar.ticks)))
                .collect::<Vec<_>>()),
            panel
                .services
                .iter()
                .map(|s| (&s.name, s.indicator, &s.description, &s.degraded, &s.error))
                .collect::<Vec<_>>(),
            // The line under a service row changes without the service row changing, so its mode and the time it waits for are part of the key.
            panel
                .quota_sessions
                .iter()
                .map(|q| (&q.cli, q.mode, q.next_at_minutes, q.send.window.map(|w| w.open)))
                .collect::<Vec<_>>(),
            panel
                .versions
                .iter()
                .map(|v| (&v.name, &v.version, &v.error))
                .collect::<Vec<_>>(),
            (
                panel.ssh.as_ref().map(|s| (s.state, s.keys, &s.error)),
                &panel.settings_file,
                // How long a task has been in its phase moves with the clock, so it is not part of the key.
                panel
                    .cloud_workers
                    .iter()
                    .map(|row| (&row.name, &row.repo, row.task.timeless()))
                    .collect::<Vec<_>>(),
            ),
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::text_width::display_width;
    use crate::watch::core::types::clone::{AccessPane, LastPull, RepoView, ServerState};
    use crate::watch::core::types::event::{Mark, WatchEvent};
    use crate::watch::core::types::machine::{ServiceIndicator, SshAgentCard, SshState, ToolVersionRow};
    use crate::watch::core::view::layout::{scroll_max_of, watch_layout};
    use crate::watch::core::view::{Clock, WatchLayout};
    use std::collections::BTreeMap;

    const NOW: i64 = 1_787_136_127_000;

    fn clock() -> Clock {
        Clock::new(9 * 60)
    }

    fn plain() -> Paint {
        Paint::new(false)
    }

    fn event(at_ms: i64, mark: Mark, text: &str) -> WatchEvent {
        WatchEvent {
            at_ms,
            mark,
            text: text.to_string(),
            tone: None,
        }
    }

    fn fixture() -> WatchPanel {
        let mut panel = WatchPanel::empty(NOW, NOW - 4_320_000, Some("2.0.1".to_string()));
        panel.repo = Some(RepoView {
            root: "/home/user/site".to_string(),
            branch: "main".to_string(),
            head: "a1b2c3d4eeee".to_string(),
            remote: "origin/main".to_string(),
            behind: 0,
        });
        panel.last_pull = Some(LastPull {
            at_ms: NOW - 660_000,
            commits: 4,
        });
        panel.next_check_seconds = Some(42);
        panel.servers = crate::test_support::typical_servers();
        panel.servers[0].log_files = vec!["/tmp/watch-tasks/dev-web/log.txt".to_string()];
        panel.servers[1].url = Some(":4321".to_string());
        panel.access = BTreeMap::from([
            (
                "admin".to_string(),
                AccessPane {
                    file: Some("/tmp/watch-tasks/dev-admin/log.txt".to_string()),
                    rows: vec![crate::test_support::access_raw("Ready in 75ms")],
                },
            ),
            (
                "web".to_string(),
                AccessPane {
                    file: Some("/tmp/watch-tasks/dev-web/log.txt".to_string()),
                    rows: vec![
                        crate::test_support::access_request(NOW - 60_000, "/easy/", 200, 741),
                        crate::test_support::access_request(NOW - 30_000, "/missing/", 404, 12),
                    ],
                },
            ),
        ]);
        panel.events = vec![
            event(NOW - 900_000, Mark::Change, "pulled 4 commits"),
            event(NOW - 880_000, Mark::Step, "admin build ok 22.4s"),
            event(NOW - 300_000, Mark::Warn, "git fetch failed, still watching"),
        ];
        panel.quotas = vec![crate::test_support::typical_quota(NOW)];
        let mut own = crate::test_support::session_row();
        own.pid = 3_658_196;
        own.name = "fix the panel layout".to_string();
        own.tree = "site-2".to_string();
        own.cwd = "/w/site-2".to_string();
        own.session_id = Some("id".to_string());
        own.status = crate::session_status::Status::Busy;
        own.model = Some("opus-5".to_string());
        own.context_tokens = Some(305_000);
        own.idle_seconds = Some(3);
        own.status_at_ms = Some(NOW - 3_000);
        own.version = Some("2.1.235".to_string());
        own.is_self = true;
        own.pane = Some("%3".to_string());
        own.restartable = true;
        panel.sessions = Some(vec![own]);
        let mut claude_status = crate::test_support::service_card();
        claude_status.indicator = ServiceIndicator::Minor;
        claude_status.description = "Partially Degraded Service".to_string();
        claude_status.degraded = vec!["claude.ai (degraded_performance)".to_string()];
        panel.services = vec![claude_status];
        panel.versions = vec![
            ToolVersionRow {
                name: "claude".to_string(),
                version: Some("2.1.236".to_string()),
                error: None,
                latest: Some("2.1.236".to_string()),
                latest_error: None,
            },
            ToolVersionRow {
                name: "codex".to_string(),
                version: Some("0.147.0".to_string()),
                error: None,
                latest: Some("0.148.0".to_string()),
                latest_error: None,
            },
        ];
        panel
    }

    fn render(panel: &WatchPanel, layout: &WatchLayout, view: &WatchView) -> Vec<String> {
        render_watch_panel(panel, Canvas::new(plain(), layout, clock()), view)
    }

    fn layout(columns: usize, rows: Option<usize>) -> WatchLayout {
        watch_layout(Some(columns), rows, None, None)
    }

    fn text(panel: &WatchPanel, layout: &WatchLayout) -> String {
        render(panel, layout, &WatchView::default()).join("\n")
    }

    fn view_with(selected: Option<&str>, scroll: &[(&str, usize)], focus: Option<&str>) -> WatchView {
        WatchView {
            selected: selected.map(str::to_string),
            scroll: scroll.iter().map(|(name, rows)| (name.to_string(), *rows)).collect(),
            focus: focus.map(str::to_string),
        }
    }

    #[test]
    fn the_row_of_an_unreadable_settings_file_comes_first_and_is_drawn_only_while_it_is_set() {
        let mut panel = fixture();
        // Passing example: a file that was read has no row.
        assert!(!text(&panel, &layout(120, None)).contains("cannot be read"));
        // Failing example: the file cannot be read. The row is above the repository, so a short terminal does not cut it.
        panel.settings_file = Some("cannot be read".to_string());
        let drawn = text(&panel, &layout(120, Some(12)));
        let row = drawn.find("cannot be read").expect("the row");
        assert!(row < drawn.find("REPO").expect("the repository row"), "{drawn}");
    }

    #[test]
    fn the_frame_spans_the_terminal_and_closes_all_four_sides_even_when_narrow() {
        for columns in [74, 80, 120, 160] {
            let layout = layout(columns, None);
            let rows = render(&fixture(), &layout, &WatchView::default());
            let drawn: Vec<&String> = rows.iter().filter(|row| !row.is_empty()).collect();
            assert!(
                drawn.iter().all(|row| display_width(row) == layout.width),
                "{columns}: {drawn:?}"
            );
            assert!(drawn[0].ends_with('╮') && drawn.last().unwrap().ends_with('╯'));
            assert!(
                drawn
                    .iter()
                    .filter(|row| row.starts_with('│'))
                    .all(|row| row.ends_with('│'))
            );
            assert_eq!(
                drawn
                    .iter()
                    .filter(|row| row.starts_with('╭') || row.starts_with('╰'))
                    .count(),
                2
            );
        }
    }

    #[test]
    fn a_long_remote_name_wraps_inside_the_frame_and_is_not_cut() {
        let mut panel = fixture();
        let remote = format!("upstream/{}", "release-".repeat(20));
        panel.repo.as_mut().unwrap().remote = remote.clone();
        for behind in [0, 3] {
            panel.repo.as_mut().unwrap().behind = behind;
            for columns in [74, 80, 120] {
                let layout = layout(columns, None);
                let rows = render(&panel, &layout, &WatchView::default());
                assert!(
                    rows.iter()
                        .filter(|row| !row.is_empty())
                        .all(|row| display_width(row) == layout.width),
                    "{columns}: {rows:?}"
                );
                // The pieces of the wrapped name are still all there.
                let joined: String = rows
                    .iter()
                    .filter_map(|row| row.strip_prefix('│').and_then(|row| row.strip_suffix('│')))
                    .map(str::trim)
                    .collect();
                assert!(joined.contains(&remote), "{columns}: {rows:?}");
            }
        }
    }

    #[test]
    fn it_folds_the_sections_into_one_screen_with_the_title_in_the_agreed_order() {
        let all = text(&fixture(), &layout(120, None));
        for needle in [
            "harness watch 2.0.1  19:42:07  稼働 1h12m",
            "最後の pull 19:31:07",
            "http://localhost:3000",
            "Max 5x",
            "site-2",
            "305k",
            "Partially Degraded Service",
            "claude 2.1.236 · codex 0.147.0",
            "次の git 確認まで 42s",
        ] {
            assert!(all.contains(needle), "{needle}\n{all}");
        }
        // Without a version the title is the bare name.
        let mut bare = fixture();
        bare.self_version = None;
        assert!(text(&bare, &layout(120, None)).contains("harness watch  19:42:07"));
        // The sections come in the order REPO, SSH, SERVER, quota, SESSION, SERVICE, TOOL.
        let mut with_ssh = fixture();
        with_ssh.ssh = Some(SshAgentCard {
            state: SshState::Empty,
            keys: 0,
            error: None,
        });
        let all = text(&with_ssh, &layout(120, None));
        let at = |needle: &str| all.find(needle).unwrap_or_else(|| panic!("{needle}"));
        let order = [
            at("REPO"),
            at("SSH"),
            at("SERVER"),
            at("Claude  Max 5x"),
            at("SESSION"),
            at("SERVICE"),
            at("TOOL"),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
    }

    #[test]
    fn a_stopped_server_keeps_its_row_and_an_unread_section_leaves_no_trace() {
        let all = text(&fixture(), &layout(120, None));
        assert!(all.lines().any(|row| row.contains("admin") && row.contains("down")));
        // Sections nobody reads draw nothing: not a heading with nothing under it, nor a row saying there is none.
        let mut off = fixture();
        off.quotas.clear();
        off.sessions = None;
        off.services.clear();
        off.versions.clear();
        off.ssh = None;
        let all = text(&off, &layout(120, None));
        for heading in ["SESSION", "SERVICE", "TOOL", "SSH", "Claude", "Codex"] {
            assert!(!all.contains(heading), "{heading}\n{all}");
        }
        assert!(all.contains("SERVER"));
        // Read, and none found: a row saying so.
        let mut none = fixture();
        none.sessions = Some(Vec::new());
        assert!(text(&none, &layout(120, None)).contains("動いている AI セッションは無い"));
        // The clone group off: no repository rows at all.
        let mut no_tree = fixture();
        no_tree.repo = None;
        assert!(!text(&no_tree, &layout(120, None)).contains("REPO"));
    }

    #[test]
    fn a_session_title_is_never_truncated() {
        let long = "add a --watch option to dev:start, then start the watcher once the server is up";
        let mut panel = fixture();
        panel.sessions.as_mut().unwrap()[0].name = long.to_string();
        let rows = render(&panel, &layout(120, None), &WatchView::default());
        let at = rows
            .iter()
            .position(|row| row.contains("add a --watch option"))
            .unwrap();
        let joined: String = rows[at..at + 2].join("").replace(['│', ' '], "");
        assert!(joined.contains(&long.replace(' ', "")), "{joined}");
        // No metadata on the title row; it goes on the next.
        assert!(!rows[at].contains("claude"));
        assert!(rows[at..at + 3].join("\n").contains("site-2"));
    }

    #[test]
    fn with_colour_off_no_control_character_is_left_and_colour_marks_exceptions_only() {
        for row in render(&fixture(), &layout(120, None), &WatchView::default()) {
            assert!(!row.contains('\x1b'), "{row:?}");
        }
        let coloured = |panel: &WatchPanel, needle: &str| {
            render_watch_panel(
                panel,
                Canvas::new(Paint::new(true), &layout(120, None), clock()),
                &WatchView::default(),
            )
            .into_iter()
            .find(|row| row.contains(needle))
            .unwrap_or_default()
        };
        assert!(coloured(&fixture(), "down").contains("\x1b[2m"));
        assert!(coloured(&fixture(), "Partially Degraded Service").contains("\x1b[33m"));
        let row = coloured(&fixture(), "26%");
        assert!(!row.contains("\x1b[31m") && !row.contains("\x1b[33m"), "{row:?}");
        let mut hot = fixture();
        hot.quotas[0].windows[0].used_percent = 94.0;
        assert!(coloured(&hot, "94%").contains("\x1b[1;31m"));
    }

    #[test]
    fn the_cursor_is_only_at_the_left_edge_of_the_selected_row() {
        let line_with = |selected: Option<&str>, needle: &str| {
            render(
                &fixture(),
                &layout(120, None),
                &view_with(selected, &[("event", 0)], None),
            )
            .into_iter()
            .find(|row| row.contains(needle))
            .unwrap_or_default()
        };
        assert!(!text(&fixture(), &layout(120, None)).contains('›'));
        assert!(line_with(Some("server:web"), "localhost:3000").contains('›'));
        assert!(!line_with(Some("server:web"), ":4321").contains('›'));
        assert!(line_with(Some("session:3658196"), "fix the panel layout").contains('›'));
        assert!(line_with(Some("service:Claude"), "Partially Degraded").contains('›'));
        assert!(line_with(Some("tool:codex"), "TOOL").contains("›codex"));
        // A pane cursor shows in its heading.
        let lines = render(
            &fixture(),
            &layout(120, Some(40)),
            &view_with(Some("pane:event"), &[], None),
        );
        assert!(lines.iter().any(|row| row.contains("› イベントログ")));
    }

    #[test]
    fn the_panel_fits_the_terminal_height_even_when_titles_and_events_wrap() {
        let mut crowded = fixture();
        crowded.sessions.as_mut().unwrap()[0].name =
            "fix the screen flickering when the panel does not fit the terminal height".to_string();
        crowded.events = (0..30)
            .map(|at| {
                event(
                    NOW - at * 1_000,
                    Mark::Step,
                    &format!("{at}: {}", "an event body just long enough ".repeat(3)),
                )
            })
            .collect();
        // Not fitting means every redraw scrolls by a screen, which reads as flicker.
        for (columns, rows) in [(74, 24), (80, 24), (100, 30), (120, 40), (200, 60)] {
            let layout = layout(columns, Some(rows - 1));
            let drawn = render(&crowded, &layout, &WatchView::default());
            assert!(drawn.len() <= layout.height, "{columns}x{rows}: {}", drawn.len());
            assert!(drawn.iter().all(|row| display_width(row) <= layout.width));
        }
        // Spare height goes to the events instead of staying blank.
        let tall = layout(120, Some(39));
        crowded.access.clear();
        let drawn = render(&crowded, &tall, &WatchView::default());
        assert!(
            drawn.len() >= tall.height - 1,
            "{} of {}\n{}",
            drawn.len(),
            tall.height,
            drawn.join("\n")
        );
        for rows in [12, 18, 24, 30] {
            assert!(
                render(&fixture(), &layout(120, Some(rows)), &WatchView::default()).len() <= rows,
                "{rows}"
            );
        }
        let long = "x".repeat(300);
        let mut wrapped = fixture();
        wrapped.events = (0..6)
            .map(|at| event(NOW - at * 1_000, Mark::Warn, &format!("git fetch failed: {long}")))
            .collect();
        for rows in [12, 18, 24, 30, 40] {
            assert!(
                render(&wrapped, &layout(120, Some(rows)), &WatchView::default()).len() <= rows,
                "{rows}"
            );
        }
    }

    #[test]
    fn the_panes_flow_with_the_newest_at_the_bottom_and_each_server_has_its_access_section() {
        let few = watch_layout(Some(120), Some(40), Some(2), Some(0));
        let rows = render(&fixture(), &few, &WatchView::default());
        let at = rows.iter().position(|row| row.contains("イベントログ")).unwrap();
        let log = &rows[at + 1..rows.len() - 2];
        assert_eq!(log.len(), 2, "{rows:?}");
        assert!(log[0].contains("admin build ok") && log[1].contains("git fetch failed"));
        let all = text(&fixture(), &layout(160, Some(40)));
        assert!(
            all.contains("admin の access  /tmp/watch-tasks/dev-admin/log.txt"),
            "{all}"
        );
        assert!(all.contains("web の access  /tmp/watch-tasks/dev-web/log.txt"));
        assert!(all.contains("GET  200  741ms  /easy/") && all.contains("404"));
        // The row seen at a time leads with it; a row that was already in the file has none.
        let seen = all.lines().find(|row| row.contains("/easy/")).unwrap();
        assert!(seen.contains("19:41:07"));
        let raw = all.lines().find(|row| row.contains("Ready in 75ms")).unwrap();
        assert!(!raw.contains("19:") && !raw.contains("10:"));
        // A pane that holds nothing has no divider.
        let mut empty = fixture();
        empty.events.clear();
        empty.access = BTreeMap::from([
            (
                "admin".to_string(),
                AccessPane {
                    file: None,
                    rows: Vec::new(),
                },
            ),
            (
                "web".to_string(),
                AccessPane {
                    file: None,
                    rows: Vec::new(),
                },
            ),
        ]);
        assert!(
            !render(&empty, &layout(120, Some(40)), &WatchView::default())
                .iter()
                .any(|row| row.starts_with('├'))
        );
    }

    #[test]
    fn a_long_event_wraps_instead_of_losing_its_tail_and_older_wrapped_events_stay_reachable() {
        let mut panel = fixture();
        panel.events = vec![event(
            NOW,
            Mark::Warn,
            &format!("git fetch failed: {} END", "x".repeat(300)),
        )];
        let all = render(&panel, &layout(120, Some(40)), &WatchView::default());
        let log = &all[all.iter().position(|row| row.contains("イベントログ")).unwrap() + 1..];
        assert!(log.join("").replace(['│', ' '], "").contains("xEND"));
        assert!(!log.join("\n").contains('…'));
        let mut many = fixture();
        many.events = (0..6)
            .rev()
            .map(|at| event(NOW - at * 1_000, Mark::Warn, &format!("n{at} {}", "x".repeat(240))))
            .collect();
        let layout = layout(120, Some(40));
        let shown = watch_pane_entries(&many, Canvas::new(plain(), &layout, clock()), &WatchView::default());
        assert!(shown["event"] > 0 && shown["event"] < many.events.len());
        // A scroll limit of zero would put the off-screen events out of reach.
        assert!(scroll_max_of(many.events.len(), shown["event"]) > 0);
        let back = render(
            &many,
            &layout,
            &view_with(None, &[("event", many.events.len() - 1)], None),
        )
        .join("\n");
        assert!(back.contains("n5"), "{back}");
    }

    #[test]
    fn scrolling_back_shows_older_rows_and_says_so_in_the_heading() {
        let mut panel = fixture();
        panel.events = (0..60)
            .map(|at| event(NOW - (60 - at) * 1_000, Mark::Info, &format!("line {at}")))
            .collect();
        let layout = watch_layout(Some(120), Some(40), Some(5), Some(0));
        let top = render(&panel, &layout, &WatchView::default()).join("\n");
        let back = render(&panel, &layout, &view_with(None, &[("event", 10)], None)).join("\n");
        assert!(top.contains("line 59") && !top.contains('↑'));
        assert!(!back.contains("line 59") && back.contains("line 49") && back.contains("↑10"));
    }

    #[test]
    fn a_focused_pane_hides_the_body_and_takes_the_whole_frame() {
        let mut panel = fixture();
        panel.events = (0..60)
            .map(|at| event(NOW - (60 - at) * 1_000, Mark::Info, &format!("line {at}")))
            .collect();
        let layout = layout(120, Some(40));
        let focus = view_with(Some("pane:event"), &[], Some("event"));
        let focused = render(&panel, &layout, &focus);
        let joined = focused.join("\n");
        for hidden in ["SERVER", "SESSION", "web の access"] {
            assert!(!joined.contains(hidden), "{hidden}");
        }
        assert!(joined.contains("イベントログ") && joined.contains("Esc"));
        let count = |rows: &[String]| rows.iter().filter(|row| row.contains("line ")).count();
        assert!(count(&focused) > count(&render(&panel, &layout, &WatchView::default())));
        // Empty focused pane: a clue instead of an empty frame; the four sides stay aligned on a narrow terminal.
        let mut empty = fixture();
        empty.access = BTreeMap::from([(
            "web".to_string(),
            AccessPane {
                file: None,
                rows: Vec::new(),
            },
        )]);
        let hint = render(&empty, &layout, &view_with(Some("pane:web"), &[], Some("web"))).join("\n");
        assert!(hint.contains("まだ何も無い"));
        let narrow = watch_layout(Some(80), Some(30), None, None);
        let rows = render(&panel, &narrow, &focus);
        assert!(
            rows.iter()
                .filter(|row| !row.is_empty())
                .all(|row| display_width(row) == narrow.width)
        );
    }

    #[test]
    fn the_panel_key_ignores_the_clock_and_follows_what_the_panel_says() {
        let mut panel = fixture();
        let key = panel_key(&panel);
        // The clock, the uptime and the countdown do not change it.
        panel.now_ms += 5_000;
        panel.next_check_seconds = Some(1);
        assert_eq!(panel_key(&panel), key);
        // A server changing state, an event arriving, and a new last access row do.
        let mut changed = fixture();
        changed.servers[0].state = ServerState::Down;
        assert_ne!(panel_key(&changed), key);
        let mut event_added = fixture();
        event_added.events.push(event(NOW, Mark::Info, "x"));
        assert_ne!(panel_key(&event_added), key);
        let mut row_changed = fixture();
        row_changed.access.get_mut("web").unwrap().rows[1].status = Some(500);
        assert_ne!(panel_key(&row_changed), key);
        let mut unread = fixture();
        unread.sessions = None;
        assert_ne!(panel_key(&unread), key);
    }

    #[test]
    fn the_pane_budget_never_exceeds_what_a_pane_holds() {
        let panel = fixture();
        let budget = watch_pane_budget(&panel, Canvas::new(plain(), &layout(120, Some(40)), clock()), None);
        assert!(budget["event"] <= panel.events.len());
        assert!(budget["admin"] <= panel.access["admin"].rows.len());
    }
}
