//! The single outlet for everything the watcher prints.
//!
//! On a terminal the screen is **redrawn in place**. Events are not streamed a line at a time; they collect in the panel's event pane and are drawn with it,
//! because streaming them would stack rows outside the frame and push the one screen that says how things are off the top. Off a terminal (a pipe, a redirect to a
//! file) there is nothing to redraw, so events stream a line at a time, the panel is printed only when it changed (and is due), and a heartbeat row is rewritten as
//! it goes. Both paths go through here: a second writer would interleave with the redraw and put its own timestamp beside this one's.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::msg;
use crate::watch::core::cleaned;
use crate::watch::core::interaction::{WatchFlash, WatchUi, next_selection, panel_due, visible_flash};
use crate::watch::core::section::{ActionDone, Section};
use crate::watch::core::targets::WatchTarget;
use crate::watch::core::term::{Paint, event_line};
use crate::watch::core::types::{
    event::{Mark, Tone, WatchEvent},
    panel::WatchPanel,
};
use crate::watch::core::verbs::verb_hint;
use crate::watch::core::view::layout::watch_layout;
use crate::watch::core::view::outer_lines::{BottomLineView, Heartbeat, render_bottom_line, render_heartbeat};
use crate::watch::core::view::panel::{panel_key, render_watch_panel};
use crate::watch::core::view::{Canvas, Clock, WatchLayout, WatchView, since};
use crate::watch::core::watch_events::{
    DIFF_LIMIT, LocalSnapshot, PendingEvent, diff_local_snapshot, ssh_agent_events, tool_version_events,
};
use crate::watch::io::terminal;
use crate::watch::io::watch_log_file;

/// How long after the start the first panel is printed off a terminal, when something is reading. The readers answer within a moment; printing the panel the
/// instant the watch starts would show nothing but empty sections.
const FIRST_PANEL_AFTER_MS: i64 = 5_000;

/// Which sections have been read at least once. The first read of a section says nothing (see `watch_events`), and an empty list before it is not "gone".
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    tree: bool,
    tools: bool,
}

/// What the screen is made of.
pub struct ScreenSetup {
    /// True on a terminal, where the screen is redrawn; false where lines are streamed.
    pub live: bool,
    pub log_dir: PathBuf,
    pub offset_minutes: i32,
    /// Rows of the event pane (`--log`); None fits it to the height.
    pub log_lines: Option<usize>,
    /// Rows of each access pane (`--access`); None fits them to the height.
    pub access_lines: Option<usize>,
    pub started_ms: i64,
    pub self_version: Option<String>,
    /// Writes nothing anywhere (no `watch.jsonl`, no stdout): the panel still changes. For the unit tests of what the screen decides.
    pub quiet: bool,
}

/// The state the loop owns: the panel, the interaction, and what the outlet remembers between draws.
pub struct Screen {
    pub panel: WatchPanel,
    pub ui: WatchUi,
    /// What can be selected, from the panel last drawn.
    pub targets: Vec<WatchTarget>,
    /// How far each pane can still be scrolled, which caps the arrow keys.
    pub scroll_max: BTreeMap<String, usize>,
    pub live: bool,
    paint: Paint,
    clock: Clock,
    log_dir: PathBuf,
    log_lines: Option<usize>,
    access_lines: Option<usize>,
    quiet: bool,
    seen: Seen,
    last_panel_key: Option<String>,
    last_panel_at_ms: i64,
    frame: usize,
    beating: bool,
    /// How many panels have been printed off a terminal (a count the tests read).
    printed: usize,
}

impl Screen {
    pub fn new(setup: ScreenSetup) -> Screen {
        Screen {
            panel: WatchPanel::empty(setup.started_ms, setup.started_ms, setup.self_version),
            ui: WatchUi::new(),
            targets: Vec::new(),
            scroll_max: BTreeMap::new(),
            live: setup.live,
            paint: Paint::new(setup.live),
            clock: Clock::new(setup.offset_minutes),
            log_dir: setup.log_dir,
            log_lines: setup.log_lines,
            access_lines: setup.access_lines,
            quiet: setup.quiet,
            seen: Seen::default(),
            last_panel_key: None,
            last_panel_at_ms: setup.started_ms,
            frame: 0,
            beating: false,
            printed: 0,
        }
    }

    /// Replays a previous watch's events into the pane. They are not printed again: they happened last time, and are not a record of this moment.
    pub fn restore(&mut self, events: Vec<WatchEvent>) {
        for event in events {
            self.panel.push_event(event);
        }
    }

    /// Erases the heartbeat row, if one is showing.
    fn clear_beat(&mut self) {
        if self.beating {
            terminal::clear_line();
            self.beating = false;
        }
    }

    /// Adds an event to the panel, records it, and (off a terminal) prints it as a row. Every event has this shape; on a terminal it only collects, and appears in
    /// the event pane at the next redraw.
    pub fn emit(&mut self, mut event: WatchEvent) {
        // Cleaned before the line is printed or written, not only when it enters the panel.
        cleaned::event(&mut event);
        if !self.quiet {
            self.clear_beat();
            watch_log_file::append(&self.log_dir, &event);
            if !self.live {
                terminal::stream_lines(&[event_line(
                    &self.clock.time(event.at_ms),
                    event.mark,
                    &event.text,
                    self.paint,
                    event.tone,
                )]);
            }
        }
        self.panel.push_event(event);
    }

    pub fn say(&mut self, mark: Mark, text: String, tone: Option<Tone>, now_ms: i64) {
        self.emit(WatchEvent {
            at_ms: now_ms,
            mark,
            text,
            tone,
        });
    }

    fn emit_pending(&mut self, events: Vec<PendingEvent>, now_ms: i64) {
        for event in events {
            self.emit(event.stamp(now_ms));
        }
    }

    /// Applies one section's snapshot: the difference from the previous snapshot of that section becomes events (a section read for the first time says nothing),
    /// and then the snapshot replaces its part of the panel.
    pub fn apply_section(&mut self, mut section: Section, now_ms: i64) {
        // Cleaned before the difference is taken, so that the rows kept in the panel and the rows just read compare equal.
        cleaned::section(&mut section);
        let events = match &section {
            Section::Sessions(rows) => diff_local_snapshot(
                self.panel.sessions.as_deref().map(|sessions| LocalSnapshot {
                    servers: &self.panel.servers,
                    sessions,
                }),
                LocalSnapshot {
                    servers: &self.panel.servers,
                    sessions: rows,
                },
                DIFF_LIMIT,
            ),
            Section::Tree(tree) => diff_local_snapshot(
                self.seen.tree.then(|| LocalSnapshot {
                    servers: &self.panel.servers,
                    sessions: self.panel.sessions.as_deref().unwrap_or(&[]),
                }),
                LocalSnapshot {
                    servers: &tree.servers,
                    sessions: self.panel.sessions.as_deref().unwrap_or(&[]),
                },
                DIFF_LIMIT,
            ),
            Section::Tools(rows) => {
                tool_version_events(self.seen.tools.then_some(self.panel.versions.as_slice()), rows)
            }
            Section::Ssh(Some(card)) => ssh_agent_events(self.panel.ssh.as_ref(), card),
            Section::Ssh(None)
            | Section::Quota { .. }
            | Section::Services(_)
            | Section::SessionActivity(_)
            | Section::Resources(_)
            | Section::Trend(_)
            | Section::Tasks(_)
            | Section::CloudWorkers(_)
            | Section::SettingsFile(_) => Vec::new(),
        };
        match &section {
            Section::Tree(_) => self.seen.tree = true,
            Section::Tools(_) => self.seen.tools = true,
            _ => {}
        }
        self.emit_pending(events, now_ms);
        self.panel.apply(section);
    }

    /// Closes a verb: clears `busy`, writes the closing row (`<verb> <key> done|failed X.Xs`), and keeps the result on the bottom line for a few seconds. The
    /// same text is in both places, so one result is never worded two ways.
    pub fn finish_action(&mut self, done: &ActionDone, now_ms: i64) {
        let ActionDone {
            target,
            verb,
            ok,
            elapsed_ms,
        } = done;
        let ok = *ok;
        let took = format!("{:.1}s", *elapsed_ms as f64 / 1_000.0);
        let text = if ok {
            msg!(
                "watch.action.done",
                "{verb} {key} 完了 {took}",
                verb = verb,
                key = target,
                took = took
            )
        } else {
            msg!(
                "watch.action.failed",
                "{verb} {key} 失敗 {took}",
                verb = verb,
                key = target,
                took = took
            )
        };
        self.ui.busy = None;
        self.ui.flash = Some(WatchFlash {
            text: text.clone(),
            ok,
            at_ms: now_ms,
        });
        self.say(if ok { Mark::Cmd } else { Mark::Error }, text, None, now_ms);
    }

    fn bottom_view(&mut self, now_ms: i64) -> BottomLineView {
        let target = self
            .targets
            .iter()
            .find(|target| Some(target.key.as_str()) == self.ui.selected.as_deref());
        let hint = verb_hint(target);
        self.frame += 1;
        BottomLineView {
            input: self.ui.input.clone(),
            status: self.ui.status.clone(),
            busy: self.ui.busy.clone(),
            flash: visible_flash(&self.ui, now_ms),
            hint,
            frame: self.frame,
        }
    }

    /// The layout for the terminal's current size, read on every call because a terminal can be resized while the watcher runs. On a terminal the bottom line sits
    /// outside the panel, so the height loses those rows; without that the screen overflows, scrolls on every redraw, and the top runs away.
    fn layout(&self, bottom_rows: usize) -> WatchLayout {
        let size = terminal::size();
        let rows = size.map(|(_, rows)| {
            if self.live {
                rows.saturating_sub(bottom_rows.max(1))
            } else {
                rows
            }
        });
        watch_layout(
            size.map(|(columns, _)| columns),
            rows,
            self.log_lines,
            self.access_lines,
        )
    }

    /// Redraws the screen on a terminal. The bottom line is built before the panel's height is decided, since it can wrap to more than one row, and the selection is
    /// brought into line with the panel about to be drawn.
    pub fn redraw(&mut self, now_ms: i64) {
        if !self.live || self.quiet {
            return;
        }
        self.panel.now_ms = now_ms;
        let first = self.layout(1);
        let view = self.bottom_view(now_ms);
        let bottom = render_bottom_line(&view, self.paint, first.width);
        let layout = self.layout(bottom.len());
        let selection = next_selection(&self.panel, Canvas::new(self.paint, &layout, self.clock), &self.ui);
        self.targets = selection.targets;
        self.ui.selected = selection.selected;
        self.ui.index = selection.index;
        self.scroll_max = selection.scroll_max;
        let mut rows = render_watch_panel(
            &self.panel,
            Canvas::new(self.paint, &layout, self.clock),
            &self.ui.view(),
        );
        rows.extend(bottom);
        terminal::draw(&rows);
    }

    /// Prints the panel once, as lines (off a terminal). Nothing is printed when the content is unchanged, unless `force`.
    fn print_panel(&mut self, now_ms: i64, force: bool) {
        self.panel.now_ms = now_ms;
        let key = panel_key(&self.panel);
        self.last_panel_at_ms = now_ms;
        if !force && self.last_panel_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.last_panel_key = Some(key);
        self.printed += 1;
        if self.quiet {
            return;
        }
        let layout = self.layout(0);
        let rows = render_watch_panel(
            &self.panel,
            Canvas::new(self.paint, &layout, self.clock),
            &WatchView::default(),
        );
        self.clear_beat();
        terminal::stream_lines(&rows);
    }

    /// What happens each time round the loop off a terminal: print the panel when it is due (the first one a moment after the start when something is reading, then
    /// every `--panel` seconds, and at once after a pull), and rewrite the heartbeat row in between. A period of zero prints no panel at all, except after a pull.
    pub fn off_terminal_tick(&mut self, now_ms: i64, panel_seconds: u64, started_ms: i64, readers: bool) {
        self.panel.now_ms = now_ms;
        let pulled = self
            .panel
            .last_pull
            .is_some_and(|pull| pull.at_ms > self.last_panel_at_ms);
        let first_due = readers
            && panel_seconds > 0
            && self.last_panel_key.is_none()
            && now_ms - started_ms >= FIRST_PANEL_AFTER_MS;
        if first_due {
            self.print_panel(now_ms, true);
        } else if pulled || panel_due(panel_seconds, self.last_panel_at_ms, now_ms) {
            self.print_panel(now_ms, false);
        }
        self.beat(now_ms);
    }

    /// The row shown while waiting. Not used on a terminal, where the redrawn screen does the same job.
    fn beat(&mut self, now_ms: i64) {
        if self.live || self.quiet {
            return;
        }
        self.frame += 1;
        let row = render_heartbeat(
            &Heartbeat {
                now_ms,
                started_at_ms: self.panel.started_at_ms,
                head: self.panel.repo.as_ref().map(|repo| repo.head.as_str()),
                next_check_seconds: self.panel.next_check_seconds,
                frame: self.frame,
                note: None,
            },
            self.paint,
            self.clock,
        );
        terminal::rewrite_line(&row);
        self.beating = true;
    }

    /// Leaves the heartbeat row clean before the process ends.
    pub fn finish(&mut self) {
        self.clear_beat();
    }

    /// The time the watch has been running, for the stop event.
    pub fn watched(&self, now_ms: i64) -> String {
        since(now_ms, Some(self.panel.started_at_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::types::{machine::ToolVersionRow, session::AgentSessionRow};

    fn screen() -> Screen {
        Screen::new(crate::test_support::screen_setup())
    }

    fn session(pid: u32, name: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.pid = pid;
        row.name = name.to_string();
        row
    }

    /// The events the screen recorded in the panel (a quiet screen touches neither the disk nor stdout).
    fn texts(screen: &Screen) -> Vec<String> {
        screen.panel.events.iter().map(|event| event.text.clone()).collect()
    }

    #[test]
    fn the_first_read_of_a_section_says_nothing_and_a_later_one_says_what_changed() {
        let mut screen = screen();
        screen.apply_section(Section::Sessions(vec![session(1, "alpha")]), 10);
        assert!(
            texts(&screen).is_empty(),
            "the first read must say nothing: {:?}",
            texts(&screen)
        );
        assert_eq!(screen.panel.sessions.as_ref().map(Vec::len), Some(1));
        screen.apply_section(Section::Sessions(vec![session(1, "alpha"), session(2, "beta")]), 20);
        let said = texts(&screen);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("beta"));
        assert_eq!(screen.panel.events[0].at_ms, 20);
        // Failing example: a session that is gone is told as ended, but only because the section was read before.
        screen.apply_section(Section::Sessions(Vec::new()), 30);
        assert_eq!(texts(&screen).len(), 3);
    }

    #[test]
    fn off_a_terminal_the_panel_is_printed_after_a_moment_then_only_when_due_changed_or_pulled() {
        use crate::watch::core::types::clone::LastPull;
        let tick = |screen: &mut Screen, now: i64, panel_seconds: u64, readers: bool| {
            screen.off_terminal_tick(now, panel_seconds, 0, readers);
            screen.printed
        };
        // No reader, nothing to show: the first moment passes without one, and the panel comes only when it is due (once, then not while unchanged).
        let mut idle = screen();
        assert_eq!(tick(&mut idle, FIRST_PANEL_AFTER_MS, 600, false), 0);
        assert_eq!(tick(&mut idle, 600_000, 600, false), 1);
        assert_eq!(tick(&mut idle, 1_200_000, 600, false), 1);
        // With a reader: nothing in the first moments, then one panel.
        let mut watching = screen();
        assert_eq!(tick(&mut watching, FIRST_PANEL_AFTER_MS - 1, 600, true), 0);
        assert_eq!(tick(&mut watching, FIRST_PANEL_AFTER_MS, 600, true), 1);
        // The same panel is not printed again when it comes due, and a changed one is.
        assert_eq!(tick(&mut watching, 600_000 + FIRST_PANEL_AFTER_MS, 600, true), 1);
        watching.emit(WatchEvent {
            at_ms: 1,
            mark: Mark::Info,
            text: "something happened".to_string(),
            tone: None,
        });
        assert_eq!(tick(&mut watching, 1_200_000 + FIRST_PANEL_AFTER_MS, 600, true), 2);
        // A pull brings a panel at once, even when the period is zero.
        let mut zero = screen();
        assert_eq!(tick(&mut zero, 100_000, 0, true), 0);
        zero.panel.last_pull = Some(LastPull {
            at_ms: 100_000,
            commits: 2,
        });
        assert_eq!(tick(&mut zero, 100_001, 0, true), 1);
        // Failing example: the same pull does not print again.
        assert_eq!(tick(&mut zero, 100_002, 0, true), 1);
    }

    #[test]
    fn tool_versions_are_compared_only_after_they_were_read_once() {
        let mut screen = screen();
        let tool = |version: &str| ToolVersionRow {
            name: "claude".to_string(),
            version: Some(version.to_string()),
            error: None,
            latest: None,
            latest_error: None,
        };
        screen.apply_section(Section::Tools(vec![tool("2.1.235")]), 1);
        assert!(texts(&screen).is_empty());
        screen.apply_section(Section::Tools(vec![tool("2.1.236")]), 2);
        assert_eq!(texts(&screen), ["claude 2.1.235 -> 2.1.236"]);
    }

    #[test]
    fn finishing_an_action_clears_busy_writes_the_closing_row_and_keeps_the_result() {
        let mut screen = screen();
        screen.ui.busy = Some("update claude".to_string());
        screen.finish_action(
            &ActionDone {
                target: "tool:claude".to_string(),
                verb: "update".to_string(),
                ok: true,
                elapsed_ms: 12_400,
            },
            100,
        );
        assert_eq!(screen.ui.busy, None);
        let flash = screen.ui.flash.clone().unwrap();
        assert!(
            flash.ok && flash.text.contains("update tool:claude") && flash.text.contains("12.4s"),
            "{flash:?}"
        );
        assert_eq!(
            screen.panel.events.last().map(|event| (event.mark, event.text.clone())),
            Some((Mark::Cmd, flash.text.clone()))
        );
        screen.finish_action(
            &ActionDone {
                target: "tool:claude".to_string(),
                verb: "update".to_string(),
                ok: false,
                elapsed_ms: 1_200,
            },
            200,
        );
        assert_eq!(screen.panel.events.last().map(|event| event.mark), Some(Mark::Error));
        assert!(!screen.ui.flash.unwrap().ok);
    }
}
