//! The session table in the panel body: one block per live agent session.
//!
//! The title goes whole on the first row, the metadata in the table on the second, and the activity bar on the third. The table's columns are fixed labels (the same in every language). The resource columns
//! (CPU and MEM) are drawn only while the resources are read.

use super::blocks::heading;
use super::session_note::session_restart_note;
use super::{Canvas, WatchView};
use crate::msg;
use crate::session_status::Status;
use crate::watch::core::sessions::activity::ticks::{MAX_TICKS, SessionActivity, Tick, finish_ticks};
use crate::watch::core::sessions::resources::SessionUse;
use crate::watch::core::target_key::TargetKey;
use crate::watch::core::term::{Cell, Paint, format_bytes, format_percent, format_uptime, render_cells};
use crate::watch::core::text_width::{display_width, truncate_display};
use crate::watch::core::types::{event::Tone, machine::ToolVersionRow, panel::WatchPanel, session::AgentSessionRow};

/// Token counts as `305k`. Every digit would be noise; only the magnitude gets used.
fn format_tokens(tokens: Option<u64>) -> String {
    match tokens {
        None => "-".to_string(),
        Some(n) if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1_000_000.0),
        Some(n) if n >= 1_000 => format!("{}k", (n as f64 / 1_000.0).round()),
        Some(n) => n.to_string(),
    }
}

fn session_status_tone(status: &Status) -> Option<Tone> {
    match status {
        Status::Busy => Some(Tone::Ok),
        Status::Idle => Some(Tone::Dim),
        Status::Waiting => Some(Tone::Warn),
        Status::Shell => Some(Tone::Accent),
        _ => None,
    }
}

/// What an unreadable cell says. Empty for a row built from `ps` alone: a dash (`-`) there would read as "there is none", where the truth is that the record
/// which holds it was never written.
fn blank(session: &AgentSessionRow, dash: String) -> String {
    if session.unrecorded { String::new() } else { dash }
}

/// The version a session is actually running. Differing from what is installed means the CLI was replaced after the session started, and that
/// session is still on the old code. With nothing installed to compare against, no comparison is made rather than lighting up every row.
fn session_version_cell(session: &AgentSessionRow, versions: &[ToolVersionRow], row: Option<Tone>) -> Cell {
    let installed = versions
        .iter()
        .find(|version| version.name == session.agent)
        .and_then(|version| version.version.as_deref());
    let stale = matches!((&session.version, installed), (Some(running), Some(installed)) if running != installed);
    Cell::new(
        session
            .version
            .clone()
            .unwrap_or_else(|| blank(session, "-".to_string())),
        Some(if stale { Tone::Warn } else { row.unwrap_or(Tone::Dim) }),
    )
}

/// The title row of one session. Not truncated: it wraps if it overflows. The cursor sits at the left edge, and the watcher's own session is marked `*`
/// so it is not miscounted.
fn session_name(session: &AgentSessionRow, view: &WatchView, paint: Paint, row: Option<Tone>) -> String {
    let cursor = if TargetKey::Session(session.pid).is_selected(view.selected.as_deref()) {
        paint.paint("›", Tone::Accent)
    } else {
        " ".to_string()
    };
    let star = if session.is_self { "*" } else { "" };
    format!("{cursor} {}", paint.paint_row(&format!("{star}{}", session.name), row))
}

/// The heading of the session section. Its width is also the indent the note beneath a row hangs from, so it is written once.
const SESSION_LABEL: &str = "SESSION";

/// The glyph and colour of one tick of the activity bar. They are of the family of the quota bar (`█` for filled, `·` for nothing, the same tones as the `busy` and `idle` of the STATUS column), and
/// each differs in its glyph too, so that the bar still reads on a terminal with no colour.
fn tick_cell(tick: Tick) -> (&'static str, Tone) {
    match tick {
        Tick::Busy => ("█", Tone::Ok),
        Tick::Waiting => ("▓", Tone::Warn),
        Tick::Idle => ("▁", Tone::Dim),
        Tick::NoRecord => ("·", Tone::Dim),
    }
}

/// The activity bar of one session and how long it shows (`8h`). The right end is now. The ticks are the record's, except that the last one is `waiting` while the row's status says so: the record
/// has no mark of waiting, so only the present can be told (`finish_ticks`). With no bar to go by (a session with no entry), every tick says there is no record.
fn activity_bar(session: &AgentSessionRow, panel: &WatchPanel, canvas: Canvas) -> String {
    let Canvas { paint, layout, .. } = canvas;
    let (tick_seconds, mut ticks) = match panel.activity_of(session) {
        Some(SessionActivity {
            tick_seconds, ticks, ..
        }) => (tick_seconds, ticks),
        None => (0, vec![Tick::NoRecord; MAX_TICKS]),
    };
    let shown = layout.bar.clamp(1, ticks.len().max(1));
    finish_ticks(&mut ticks, &session.status);
    let ticks = &ticks[ticks.len().saturating_sub(shown)..];
    let bar: String = ticks
        .iter()
        .map(|tick| {
            let (glyph, tone) = tick_cell(*tick);
            paint.paint(glyph, tone)
        })
        .collect();
    let length = if tick_seconds == 0 {
        "-".to_string()
    } else {
        format_uptime(Some(tick_seconds * ticks.len() as u64))
    };
    format!("{bar}  {}", paint.paint(&length, Tone::Dim))
}

/// A session whose processes use this much CPU (a whole core, 100%) or this much memory (2 GiB) is coloured, so the sessions that use the most stand out among the rest. Colour marks exceptions only: below these a cell takes
/// its row's tone.
const HOT_CPU_PERCENT: f64 = 100.0;
const HOT_MEMORY_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The CPU and MEM cells of one session, from the resources beside the rows. A session with no entry (the resources were read before it appeared) says `-` in both.
fn resource_cells(session: &AgentSessionRow, panel: &WatchPanel, row: Option<Tone>) -> [Cell; 2] {
    let used: Option<&SessionUse> = panel
        .resources
        .as_ref()
        .and_then(|found| found.sessions.get(&session.pid));
    let base = Some(row.unwrap_or(Tone::Dim));
    let hot = |hot: bool| if hot { Some(Tone::Warn) } else { base };
    [
        Cell::new(
            format_percent(used.and_then(|used| used.cpu_percent)),
            hot(used
                .and_then(|used| used.cpu_percent)
                .is_some_and(|cpu| cpu >= HOT_CPU_PERCENT)),
        )
        .right(),
        Cell::new(
            used.map_or_else(|| "-".to_string(), |used| format_bytes(used.rss_bytes)),
            hot(used.is_some_and(|used| used.rss_bytes >= HOT_MEMORY_BYTES)),
        )
        .right(),
    ]
}

/// The rows one session takes: its title, its metadata, the activity bar, and a note where it has one. The bar and the note go outside the table: `render_cells` pads every column to the widest
/// cell in it, so putting the note in `STATUS` would widen that column on every row, for every session, to say something about one of them. Both hang from the same indent.
///
/// The TASK cell of one session: `#<Issue> 作業中`, `#<Issue> 報告済み`, or `-` for a session with no task.
fn task_cell(session: &AgentSessionRow, panel: &WatchPanel, row: Option<Tone>) -> Cell {
    match panel.tasks.as_ref().and_then(|cells| cells.get(&session.pid)) {
        Some(task) => Cell::new(
            format!("#{} {}", task.issue, task.phase.label()),
            Some(
                row.unwrap_or(if task.phase == crate::tasks::core::state::Phase::Reported {
                    Tone::Ok
                } else {
                    Tone::Dim
                }),
            ),
        ),
        None => Cell::new("-".to_string(), Some(row.unwrap_or(Tone::Dim))),
    }
}

fn session_rows(session: &AgentSessionRow, title: String, meta: String, bar: String, paint: Paint) -> Vec<String> {
    let elapsed = session.started_seconds_ago.map(|seconds| format_uptime(Some(seconds)));
    let indent = " ".repeat(1 + 1 + display_width(SESSION_LABEL) + 2);
    let mut rows = vec![title, meta, format!("{indent}{bar}")];
    if let Some(note) = session_restart_note(session, elapsed.as_deref()) {
        rows.push(format!("{indent}{}", paint.paint(&note, Tone::Dim)));
    }
    rows
}

/// The agent sessions. The title goes whole on the first row, the metadata on the second and the activity bar on the third, because a title has no bounded length and as a column one
/// long name would push every other column right. Nobody reading them gives no section at all; read and empty gets a row saying so, since otherwise
/// there is no way to tell the reader apart from an idle machine.
pub fn session_block(panel: &WatchPanel, canvas: Canvas, view: &WatchView) -> Vec<String> {
    let paint = canvas.paint;
    let Some(sessions) = &panel.sessions else {
        return Vec::new();
    };
    if sessions.is_empty() {
        return vec![format!(
            "{}  {}",
            paint.paint(SESSION_LABEL, Tone::Dim),
            paint.paint(
                &msg!("watch.blocks.no_sessions", "動いている AI セッションは無い"),
                Tone::Dim
            )
        )];
    }
    let tones: Vec<Option<Tone>> = sessions
        .iter()
        .map(|session| match session.status {
            Status::Idle | Status::Unreadable => Some(Tone::Dim),
            Status::Waiting => Some(Tone::Warn),
            _ => None,
        })
        .collect();
    // The two columns of the resources are drawn only while the resources are read.
    let with_resources = panel.resources.is_some();
    let mut labels = vec![SESSION_LABEL, "CLONE", "AGENT", "STATUS", "MODEL", "CONTEXT", "IDLE"];
    if with_resources {
        labels.extend(["CPU", "MEM"]);
    }
    // The TASK column is drawn only where some session has a task (`harness tasks`), so a repository that does not use them sees no new column.
    let with_tasks = panel.tasks.as_ref().is_some_and(|cells| !cells.is_empty());
    if with_tasks {
        labels.push("TASK");
    }
    labels.push("VER");
    let mut table = vec![heading(&labels)];
    for (session, row) in sessions.iter().zip(&tones) {
        let mut cells = vec![
            // Leave the width of the heading empty so the metadata lines up beneath it.
            Cell::plain(""),
            Cell::new(truncate_display(&session.tree, 16), Some(row.unwrap_or(Tone::Dim))),
            Cell::new(session.agent.clone(), Some(row.unwrap_or(Tone::Dim))),
            Cell::new(
                session.status.to_string(),
                Some(row.unwrap_or(session_status_tone(&session.status).unwrap_or(Tone::Dim))),
            ),
            Cell::new(
                session.model.clone().unwrap_or_else(|| blank(session, "-".to_string())),
                Some(row.unwrap_or(Tone::Dim)),
            ),
            Cell::new(blank(session, format_tokens(session.context_tokens)), *row).right(),
            Cell::new(
                blank(session, format_uptime(session.idle_seconds)),
                Some(row.unwrap_or(Tone::Dim)),
            )
            .right(),
        ];
        if with_resources {
            cells.extend(resource_cells(session, panel, *row));
        }
        if with_tasks {
            cells.push(task_cell(session, panel, *row));
        }
        cells.push(session_version_cell(session, &panel.versions, *row));
        table.push(cells);
    }
    let rendered = render_cells(&table, paint);
    let mut rows = vec![rendered[0].clone()];
    for (index, session) in sessions.iter().enumerate() {
        rows.extend(session_rows(
            session,
            session_name(session, view, paint, tones[index]),
            rendered[index + 1].clone(),
            activity_bar(session, panel, canvas),
            paint,
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::view::{Clock, WatchLayout};

    const NOW: i64 = 1_787_136_127_000;

    fn plain() -> Paint {
        Paint::new(false)
    }

    fn session(pid: u32, name: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.pid = pid;
        row.name = name.to_string();
        row.tree = "site-2".to_string();
        row.cwd = "/w/site-2".to_string();
        row.session_id = Some("id".to_string());
        row.status = crate::session_status::Status::Busy;
        row.model = Some("opus-5".to_string());
        row.context_tokens = Some(305_000);
        row.idle_seconds = Some(3);
        row.status_at_ms = Some(NOW - 3_000);
        row.version = Some("2.1.235".to_string());
        row.pane = Some("%3".to_string());
        row.restartable = true;
        row.started_seconds_ago = Some(3_600);
        row.resume = Some("claude --resume id".to_string());
        row
    }

    fn layout() -> WatchLayout {
        super::super::layout::watch_layout(Some(100), None, None, None)
    }

    fn panel_with(sessions: Option<Vec<AgentSessionRow>>) -> WatchPanel {
        let mut panel = WatchPanel::empty(NOW, NOW - 4_320_000, None);
        panel.sessions = sessions;
        panel
    }

    #[test]
    fn tokens_are_folded_to_their_magnitude() {
        for (tokens, text) in [
            (None, "-"),
            (Some(999), "999"),
            (Some(1_000), "1k"),
            (Some(305_000), "305k"),
            (Some(1_500_000), "1.5M"),
        ] {
            assert_eq!(format_tokens(tokens), text);
        }
    }

    #[test]
    fn sessions_nobody_reads_draw_nothing_and_read_but_empty_says_so() {
        let view = WatchView::default();
        assert!(session_block(&panel_with(None), Canvas::new(plain(), &layout(), Clock::new(0)), &view).is_empty());
        let rows = session_block(
            &panel_with(Some(Vec::new())),
            Canvas::new(plain(), &layout(), Clock::new(0)),
            &view,
        );
        assert_eq!(rows.len(), 1);
        assert!(rows[0].starts_with("SESSION"), "{rows:?}");
    }

    #[test]
    fn a_session_title_goes_whole_on_its_own_row_and_the_metadata_beneath() {
        let long = "add a --watch option to dev:start, then start the watcher once the server is up";
        let rows = session_block(
            &panel_with(Some(vec![session(7, long)])),
            Canvas::new(plain(), &layout(), Clock::new(0)),
            &WatchView {
                selected: Some("session:7".to_string()),
                ..WatchView::default()
            },
        );
        // Heading, title, metadata, bar. In tmux with a resume line: no note.
        assert_eq!(rows.len(), 4, "{rows:?}");
        assert_eq!(rows[1], format!("› {long}"));
        assert!(!rows[1].contains("claude"));
        assert!(
            rows[2].contains("site-2") && rows[2].contains("305k") && rows[2].contains("3s"),
            "{rows:?}"
        );
        // The title is marked `*` for the watcher's own session.
        let mut own = session(8, "me");
        own.is_self = true;
        let own_rows = session_block(
            &panel_with(Some(vec![own])),
            Canvas::new(plain(), &layout(), Clock::new(0)),
            &WatchView::default(),
        );
        assert_eq!(own_rows[1], "  *me");
    }

    #[test]
    fn a_session_outside_tmux_or_without_a_record_gets_a_note_outside_the_table() {
        let mut out = session(9, "plain shell");
        out.pane = None;
        let mut bare = session(10, "ps only");
        bare.unrecorded = true;
        bare.model = None;
        bare.context_tokens = None;
        bare.idle_seconds = None;
        bare.version = None;
        let rows = session_block(
            &panel_with(Some(vec![out, bare])),
            Canvas::new(plain(), &layout(), Clock::new(0)),
            &WatchView::default(),
        );
        // heading, (title, meta, bar, note) x 2.
        assert_eq!(rows.len(), 9, "{rows:?}");
        let indent = 1 + 1 + SESSION_LABEL.len() + 2;
        assert!(
            rows[4].starts_with(&" ".repeat(indent)) && !rows[4].trim().is_empty(),
            "{rows:?}"
        );
        // The ps-only row shows blanks, not dashes, for what was never recorded.
        assert!(!rows[6].contains(" - "), "{rows:?}");
    }

    #[test]
    fn a_session_running_an_older_version_than_installed_is_marked_in_yellow() {
        let mut panel = panel_with(Some(vec![session(1, "a")]));
        panel.versions = vec![ToolVersionRow {
            name: "claude".to_string(),
            version: Some("2.1.236".to_string()),
            error: None,
            latest: None,
            latest_error: None,
        }];
        let rows = session_block(
            &panel,
            Canvas::new(Paint::new(true), &layout(), Clock::new(0)),
            &WatchView::default(),
        );
        assert!(rows[2].contains("\x1b[33m2.1.235"), "{rows:?}");
        // Failing example: nothing installed to compare against marks nothing.
        panel.versions.clear();
        let rows = session_block(
            &panel,
            Canvas::new(Paint::new(true), &layout(), Clock::new(0)),
            &WatchView::default(),
        );
        assert!(!rows[2].contains("\x1b[33m"), "{rows:?}");
    }

    fn bar_panel(status: &str, ticks: Vec<Tick>, tick_seconds: u64) -> WatchPanel {
        let mut row = session(7, "a");
        row.status = Status::from_host(Some(status));
        let mut panel = panel_with(Some(vec![row]));
        panel.session_activity.insert(
            7,
            SessionActivity {
                tick_seconds,
                ticks,
                cut_ms: None,
            },
        );
        panel
    }

    /// The bar row of the one session: the third row after the heading and the metadata.
    fn bar_row(panel: &WatchPanel, layout: &WatchLayout) -> String {
        session_block(
            panel,
            Canvas::new(plain(), layout, Clock::new(0)),
            &WatchView::default(),
        )[3]
        .trim()
        .to_string()
    }

    #[test]
    fn the_bar_is_the_last_ticks_that_fit_with_the_length_they_show_beside_it() {
        // 100 columns give a bar of 20 (`layout.bar`, as the quota bar); of 24 ticks of 20 minutes the last 20 are drawn, which is 6h40m.
        let mut ticks = vec![Tick::NoRecord; 4];
        ticks.extend([Tick::Idle; 18]);
        ticks.extend([Tick::Busy, Tick::Idle]);
        let panel = bar_panel("idle", ticks, 1200);
        assert_eq!(layout().bar, 20);
        assert_eq!(bar_row(&panel, &layout()), "▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁█▁  6h40m");
        // Failing example: the narrowest frame (72 columns) draws 14 ticks and says a shorter length.
        let narrow = super::super::layout::watch_layout(Some(40), None, None, None);
        assert_eq!(narrow.bar, 14);
        assert_eq!(bar_row(&panel, &narrow), "▁▁▁▁▁▁▁▁▁▁▁▁█▁  4h40m");
    }

    #[test]
    fn the_last_tick_is_waiting_only_when_the_status_says_so_and_the_record_is_not_overruled_otherwise() {
        // Passing example: a waiting session ends its bar with `▓` whatever the record shows. Failing examples: `busy` over a record that shows idle stays idle, and `idle` over a record that
        // shows busy stays busy: only waiting is the status's to say.
        let idle_end = vec![Tick::Busy; 23].into_iter().chain([Tick::Idle]).collect::<Vec<_>>();
        let busy_end = vec![Tick::Idle; 23].into_iter().chain([Tick::Busy]).collect::<Vec<_>>();
        assert!(bar_row(&bar_panel("waiting", idle_end.clone(), 1200), &layout()).starts_with("███████████████████▓"));
        assert!(bar_row(&bar_panel("waiting", busy_end.clone(), 1200), &layout()).contains("▁▓"));
        assert!(bar_row(&bar_panel("busy", idle_end, 1200), &layout()).starts_with("███████████████████▁"));
        assert!(bar_row(&bar_panel("idle", busy_end, 1200), &layout()).contains("▁█"));
    }

    #[test]
    fn a_past_tick_the_events_log_saw_waiting_in_is_drawn_waiting_and_the_other_sessions_bars_are_not_touched() {
        use crate::watch::core::trend::{TrendSnapshot, Wait};
        const TICK_MS: i64 = 1_200_000;
        const CUT: i64 = 100 * TICK_MS + 300_000;
        let mut row = session(7, "a");
        row.status = crate::session_status::Status::Idle;
        let mut other = session(8, "b");
        other.status = crate::session_status::Status::Idle;
        let mut panel = panel_with(Some(vec![row, other]));
        for pid in [7, 8] {
            panel.session_activity.insert(
                pid,
                SessionActivity {
                    tick_seconds: 1200,
                    ticks: vec![Tick::Idle; 24],
                    cut_ms: Some(CUT),
                },
            );
        }
        // Waiting in tick 98 (the 22nd of 24, so the 20th of the 20 drawn is tick 100, and tick 98 is the 18th), by the session with pid 7 under the same agent.
        let wait = |pid: u32, agent: &str| Wait {
            pid,
            agent: agent.to_string(),
            start_ms: 98 * TICK_MS + 1_000,
            end_ms: 98 * TICK_MS + 2_000,
        };
        panel.trend = Some(TrendSnapshot {
            waits: vec![wait(7, "claude"), wait(8, "codex")],
            ..TrendSnapshot::default()
        });
        let rows = session_block(
            &panel,
            Canvas::new(plain(), &layout(), Clock::new(0)),
            &WatchView::default(),
        );
        let bars: Vec<&str> = rows
            .iter()
            .map(|row| row.trim())
            .filter(|row| row.contains("6h40m"))
            .collect();
        // Pid 8's stretch is Codex's, and its row is a Claude session: no mark.
        assert_eq!(bars, ["▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▓▁▁  6h40m", "▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁  6h40m"]);
        // Passing example: with the setting off (no snapshot) the same bars have no mark.
        panel.trend = None;
        let plain_rows = session_block(
            &panel,
            Canvas::new(plain(), &layout(), Clock::new(0)),
            &WatchView::default(),
        );
        assert!(plain_rows.iter().all(|row| !row.contains('▓')));
    }

    #[test]
    fn a_session_with_no_bar_draws_ticks_that_say_there_is_no_record_and_no_length() {
        let panel = panel_with(Some(vec![session(7, "a")]));
        assert_eq!(bar_row(&panel, &layout()), "····················  -");
    }

    #[test]
    fn the_bar_takes_the_colours_of_the_status_column() {
        // `busy` is green and `idle` is dim, as in the STATUS column.
        let panel = bar_panel("idle", [Tick::Busy, Tick::Idle].repeat(12), 1200);
        let rows = session_block(
            &panel,
            Canvas::new(Paint::new(true), &layout(), Clock::new(0)),
            &WatchView::default(),
        );
        assert!(
            rows[3].contains("\x1b[32m█") && rows[3].contains("\x1b[2m▁"),
            "{:?}",
            rows[3]
        );
    }
    fn use_of(cpu: Option<f64>, rss_bytes: u64) -> SessionUse {
        SessionUse {
            cpu_percent: cpu,
            rss_bytes,
            processes: 3,
        }
    }

    #[test]
    fn the_cpu_and_mem_columns_follow_the_resources_and_the_heavy_session_is_the_one_in_colour() {
        use crate::watch::core::sessions::resources::ResourceSnapshot;
        let view = WatchView::default();
        let layout = layout();
        let canvas = |paint| Canvas::new(paint, &layout, Clock::new(0));
        let mut panel = panel_with(Some(vec![session(7, "heavy"), session(8, "quiet"), session(9, "new")]));
        // Not read: the columns are not drawn at all.
        let off = session_block(&panel, canvas(plain()), &view);
        assert!(!off[0].contains("CPU") && !off[0].contains("MEM"), "{off:?}");
        panel.resources = Some(ResourceSnapshot {
            machine: None,
            sessions: std::collections::BTreeMap::from([
                (7, use_of(Some(250.0), 3 * 1024 * 1024 * 1024)),
                (8, use_of(Some(1.2), 300 * 1024 * 1024)),
            ]),
        });
        let rows = session_block(&panel, canvas(plain()), &view);
        // The heading carries both columns before VER; the rows are in the order of the sessions, each with a title, the metadata, and a bar.
        assert!(
            rows[0].contains("IDLE")
                && rows[0].contains("CPU")
                && rows[0].contains("MEM")
                && rows[0].trim_end().ends_with("VER"),
            "{rows:?}"
        );
        let (heavy, quiet, fresh) = (&rows[2], &rows[5], &rows[8]);
        assert!(heavy.contains("250%") && heavy.contains("3.0G"), "{heavy}");
        assert!(quiet.contains("1%") && quiet.contains("300M"), "{quiet}");
        // A session the resources do not know yet says `-` twice.
        assert!(fresh.contains(" -  ") || fresh.contains(" - "), "{fresh}");
        assert!(!fresh.contains('%') && !fresh.contains('M'), "{fresh}");
        // Only the heavy one is coloured on those two cells (a session that is busy takes no colour of its own).
        let coloured = session_block(&panel, canvas(Paint::new(true)), &view);
        let warn = Paint::new(true).paint("250%", Tone::Warn);
        assert!(coloured[2].contains(&warn), "{}", coloured[2]);
        let quiet_warn = Paint::new(true).paint("1%", Tone::Warn);
        assert!(!coloured[5].contains(&quiet_warn), "{}", coloured[5]);
        // A first look has no CPU yet: `-` for it, and the memory is there. The memory alone can make a session heavy.
        panel.resources = Some(ResourceSnapshot {
            machine: None,
            sessions: std::collections::BTreeMap::from([(7, use_of(None, 2 * 1024 * 1024 * 1024))]),
        });
        let first = session_block(&panel, canvas(Paint::new(true)), &view);
        assert!(
            first[2].contains(&Paint::new(true).paint("2.0G", Tone::Warn)),
            "{}",
            first[2]
        );
        assert!(first[2].contains('-'), "{}", first[2]);
    }
}
