//! The state machine for keypresses. Nothing here touches a terminal or the
//! disk: given a key and the current state, it returns the next state and what to do about it.
//!
//! It is pure because behaviour against a raw-mode terminal cannot be checked as a table. The key reader (`terminal`) decodes bytes into `Key`
//! (`keys`) and no more.

use std::collections::BTreeMap;

use super::keys::Key;
use super::target_key::TargetKey;
use super::targets::{TargetKind, WatchTarget, resolve_selection, step_selection, tab_targets, watch_targets};
use super::types::panel::WatchPanel;
use super::verbs::shortcut_verb;
use super::view::layout::scroll_max_of;
use super::view::panel::watch_pane_entries;
use super::view::panes::pane_entry_count;
use super::view::{Canvas, EVENT_PANE, WatchView, pane_names_of};

/// A finished action's result, kept on the bottom line for a moment. `at_ms` is when it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchFlash {
    pub text: String,
    pub ok: bool,
    pub at_ms: i64,
}

/// How long a result stays on the bottom line: long enough for whoever typed the action to look back, then the controls return. Nothing is lost when it goes,
/// because the result is also in the event log.
const FLASH_TTL_MS: i64 = 3_000;

/// The interaction state of the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchUi {
    /// The key of what is selected, or None for nothing.
    pub selected: Option<String>,
    /// The last position selected, kept so that the cursor moves to a neighbour when the selected row disappears.
    pub index: usize,
    /// How far each pane is scrolled back; zero (or no entry) is the end, the newest row.
    pub scroll: BTreeMap<String, usize>,
    /// The pane filling the frame, or None for the usual folded screen.
    pub focus: Option<String>,
    /// What has been typed so far; None means the command line is not open.
    pub input: Option<String>,
    /// The last command's result (a typo, say). The next keypress clears it, so it leaves no history.
    pub status: Option<String>,
    /// The name of the running action. One at a time: no further command is accepted while one runs.
    pub busy: Option<String>,
    /// The result of an action that just finished. A keypress does not clear it; time does (`visible_flash`).
    pub flash: Option<WatchFlash>,
}

impl WatchUi {
    pub fn new() -> WatchUi {
        WatchUi {
            selected: None,
            index: 0,
            scroll: BTreeMap::new(),
            focus: None,
            input: None,
            status: None,
            busy: None,
            flash: None,
        }
    }

    /// What the renderer needs of this state.
    pub fn view(&self) -> WatchView {
        WatchView {
            selected: self.selected.clone(),
            scroll: self.scroll.clone(),
            focus: self.focus.clone(),
        }
    }
}

impl Default for WatchUi {
    fn default() -> Self {
        WatchUi::new()
    }
}

/// The result to show right now, or None once it has aged out. It comes back without a timestamp, so the code drawing the bottom line never learns when anything
/// ended.
pub fn visible_flash(ui: &WatchUi, now_ms: i64) -> Option<(String, bool)> {
    let flash = ui.flash.as_ref()?;
    (now_ms - flash.at_ms < FLASH_TTL_MS).then(|| (flash.text.clone(), flash.ok))
}

/// What the outside should do after one key was consumed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchAction {
    None,
    /// Redraw: the selection, the scroll or the input moved.
    Redraw,
    /// Run the line that was typed.
    Submit(String),
    /// Stop watching (Ctrl-C).
    Quit,
}

/// What `apply_key` needs from outside: what can be selected, and how far each pane can still be scrolled (which follows from what was left over when it was
/// drawn).
pub struct KeyContext<'a> {
    pub targets: &'a [WatchTarget],
    pub scroll_max: &'a BTreeMap<String, usize>,
}

/// What the cursor is on, found by identity so a moving list does not lose it.
fn selected_target(ui: &WatchUi, targets: &[WatchTarget]) -> Option<WatchTarget> {
    let visible = tab_targets(targets, ui.focus.as_deref());
    let key = resolve_selection(&visible, ui.selected.as_deref(), ui.index).0?;
    visible.into_iter().find(|target| target.key == key)
}

/// Which pane the arrow keys scroll: the focused one, or the selected one, and otherwise the event pane (what someone scrolls back to read is usually the
/// events).
fn scroll_pane(ui: &WatchUi, targets: &[WatchTarget]) -> String {
    if let Some(focus) = &ui.focus {
        return focus.clone();
    }
    match selected_target(ui, targets) {
        Some(target) if target.kind == TargetKind::Pane => target.id,
        _ => EVENT_PANE.to_string(),
    }
}

/// How far PageUp and PageDown move.
const PAGE: i64 = 10;

fn scrolled(ui: &WatchUi, pane: &str, by: i64, max: usize) -> WatchUi {
    let at = ui.scroll.get(pane).copied().unwrap_or(0);
    let next = (at as i64 + by).clamp(0, max as i64) as usize;
    let mut out = ui.clone();
    out.status = None;
    if next != at {
        out.scroll.insert(pane.to_string(), next);
    }
    out
}

/// Esc closes whatever is open, outermost first: the command line, then the focus, then the selection. It also clears the result, which is the way to get the
/// controls back at once; no other keypress clears it, since staying for a few seconds is the whole point. The first Esc, the one that only closes the command
/// line, leaves it alone: while typing, the typed line wins because the result was never on screen.
fn escaped(ui: &WatchUi) -> WatchUi {
    let mut out = ui.clone();
    out.status = None;
    if out.input.is_some() {
        out.input = None;
    } else if out.focus.is_some() {
        out.focus = None;
        out.flash = None;
    } else {
        out.selected = None;
        out.flash = None;
    }
    out
}

/// Toggles a pane filling the frame, leaving the cursor on that pane so going back continues from where the reader was.
pub fn toggle_focus(ui: &WatchUi, pane: &str) -> WatchUi {
    let mut out = ui.clone();
    out.focus = if ui.focus.as_deref() == Some(pane) {
        None
    } else {
        Some(pane.to_string())
    };
    out.selected = Some(TargetKey::Pane(pane).to_key());
    out.status = None;
    out
}

/// Moves the cursor one step. The position is counted against what the cursor can currently reach, which is only the panes while one is focused; mixing in the
/// full list would send Tab somewhere else on the way back.
fn moved(ui: &WatchUi, targets: &[WatchTarget], step: i32) -> WatchUi {
    let (key, index) = step_selection(
        &tab_targets(targets, ui.focus.as_deref()),
        ui.selected.as_deref(),
        ui.index,
        step,
    );
    let mut out = ui.clone();
    out.selected = key;
    out.index = index;
    out.status = None;
    out
}

/// The character that opens the command line, for typing a verb out in full when its initial would otherwise run it immediately.
const COMMAND_PREFIX: char = ':';

/// Consumes one key. The cursor, scroll and editing keys come first; a printable character is either an initial that runs its verb at once or goes into the
/// command line (while the command line is open, initials are ignored so nothing starts mid-word). Left and Right are not used and do nothing.
pub fn apply_key(ui: &WatchUi, key: Key, ctx: &KeyContext) -> (WatchUi, WatchAction) {
    let pane = scroll_pane(ui, ctx.targets);
    let max = ctx.scroll_max.get(&pane).copied().unwrap_or(0);
    let redraw = |next: WatchUi| (next, WatchAction::Redraw);
    match key {
        // Ctrl-C does not raise SIGINT in raw mode, so stopping happens here.
        Key::CtrlC => (ui.clone(), WatchAction::Quit),
        Key::Enter => match &ui.input {
            None => (ui.clone(), WatchAction::None),
            Some(line) => {
                let mut next = ui.clone();
                next.input = None;
                next.status = None;
                (next, WatchAction::Submit(line.clone()))
            }
        },
        Key::Tab => redraw(moved(ui, ctx.targets, 1)),
        Key::ShiftTab => redraw(moved(ui, ctx.targets, -1)),
        Key::Up => redraw(scrolled(ui, &pane, 1, max)),
        Key::Down => redraw(scrolled(ui, &pane, -1, max)),
        Key::PageUp => redraw(scrolled(ui, &pane, PAGE, max)),
        Key::PageDown => redraw(scrolled(ui, &pane, -PAGE, max)),
        Key::Esc => redraw(escaped(ui)),
        Key::Backspace => match &ui.input {
            None => (ui.clone(), WatchAction::Redraw),
            Some(input) => {
                let mut next = ui.clone();
                next.status = None;
                let mut chars = input.chars();
                chars.next_back();
                next.input = Some(chars.as_str().to_string());
                redraw(next)
            }
        },
        Key::Left | Key::Right => (ui.clone(), WatchAction::None),
        Key::Char(ch) => {
            let mut next = ui.clone();
            next.status = None;
            if let Some(input) = &ui.input {
                next.input = Some(format!("{input}{ch}"));
                return redraw(next);
            }
            if ch == COMMAND_PREFIX {
                next.input = Some(String::new());
                return redraw(next);
            }
            if let Some(verb) = shortcut_verb(selected_target(ui, ctx.targets).as_ref(), ch) {
                (next, WatchAction::Submit(verb.to_string()))
            } else {
                next.input = Some(ch.to_string());
                redraw(next)
            }
        }
    }
}

/// What can be selected and how far each pane scrolls, computed against the panel about to be drawn. Writing it back is the caller's job.
pub struct Selection {
    pub targets: Vec<WatchTarget>,
    pub selected: Option<String>,
    pub index: usize,
    pub scroll_max: BTreeMap<String, usize>,
}

/// Computes the selection for the panel about to be drawn. While a pane fills the frame, only the panes are reachable, so nothing off screen can be acted on, and
/// the position is counted against that same list. The scroll limit follows from how many entries are on screen, not how many rows: the budget is in rows, and an
/// entry that wraps to several of them would otherwise put the older entries out of reach.
pub fn next_selection(panel: &WatchPanel, canvas: Canvas, ui: &WatchUi) -> Selection {
    let targets = tab_targets(&watch_targets(panel), ui.focus.as_deref());
    let (selected, index) = resolve_selection(&targets, ui.selected.as_deref(), ui.index);
    let shown = watch_pane_entries(panel, canvas, &ui.view());
    let mut scroll_max = BTreeMap::new();
    for name in pane_names_of(panel) {
        let have = pane_entry_count(panel, &name, canvas);
        scroll_max.insert(
            name.clone(),
            scroll_max_of(have, shown.get(&name).copied().unwrap_or(0)),
        );
    }
    Selection {
        targets,
        selected,
        index,
        scroll_max,
    }
}

/// Whether it is time to redraw the panel. A period of zero means never.
pub fn panel_due(panel_seconds: u64, last_panel_at_ms: i64, now_ms: i64) -> bool {
    panel_seconds > 0 && now_ms - last_panel_at_ms >= panel_seconds as i64 * 1_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::term::Paint;
    use crate::watch::core::view::Clock;

    fn target(key: &str, kind: TargetKind, verbs: &[&'static str]) -> WatchTarget {
        WatchTarget {
            key: key.to_string(),
            kind,
            id: crate::watch::core::target_key::id_of_key(key).to_string(),
            verbs: verbs.to_vec(),
            note: None,
            pid: None,
            url: None,
            pane: None,
            resume: None,
        }
    }

    fn targets() -> Vec<WatchTarget> {
        vec![
            target("server:web", TargetKind::Server, &["restart", "stop"]),
            target("server:admin", TargetKind::Server, &["start"]),
            target("pane:event", TargetKind::Pane, &["focus"]),
            target("pane:admin", TargetKind::Pane, &["focus"]),
            target("pane:web", TargetKind::Pane, &["focus"]),
        ]
    }

    fn limits() -> BTreeMap<String, usize> {
        BTreeMap::from([
            ("event".to_string(), 30),
            ("admin".to_string(), 5),
            ("web".to_string(), 0),
        ])
    }

    fn press(start: &WatchUi, keys: &[Key]) -> WatchUi {
        let (targets, limits) = (targets(), limits());
        let ctx = KeyContext {
            targets: &targets,
            scroll_max: &limits,
        };
        keys.iter().fold(start.clone(), |ui, key| apply_key(&ui, *key, &ctx).0)
    }

    fn one(ui: &WatchUi, key: Key) -> (WatchUi, WatchAction) {
        let (targets, limits) = (targets(), limits());
        apply_key(
            ui,
            key,
            &KeyContext {
                targets: &targets,
                scroll_max: &limits,
            },
        )
    }

    fn chars(text: &str) -> Vec<Key> {
        text.chars().map(Key::Char).collect()
    }

    #[test]
    fn tab_moves_forward_and_shift_tab_back_and_esc_closes_outermost_first() {
        let (selected, action) = one(&WatchUi::new(), Key::Tab);
        assert_eq!(
            (selected.selected.as_deref(), action),
            (Some("server:web"), WatchAction::Redraw)
        );
        assert_eq!(one(&selected, Key::Tab).0.selected.as_deref(), Some("server:admin"));
        assert_eq!(one(&selected, Key::ShiftTab).0.selected.as_deref(), Some("pane:web"));
        let typing = press(&WatchUi::new(), &[Key::Tab, Key::Char('x')]);
        assert_eq!(typing.input.as_deref(), Some("x"));
        let closed = one(&typing, Key::Esc).0;
        assert_eq!(
            (closed.input.clone(), closed.selected.as_deref()),
            (None, Some("server:web"))
        );
        assert_eq!(one(&closed, Key::Esc).0.selected, None);
    }

    #[test]
    fn arrows_scroll_the_event_pane_or_the_selected_pane_and_stop_at_the_limits() {
        let up = one(&WatchUi::new(), Key::Up).0;
        assert_eq!(up.scroll["event"], 1);
        assert_eq!(one(&up, Key::Down).0.scroll["event"], 0);
        let on_admin = press(&WatchUi::new(), &[Key::Tab, Key::Tab, Key::Tab, Key::Tab]);
        assert_eq!(scroll_pane(&on_admin, &targets()), "admin");
        let scrolled = one(&on_admin, Key::Up).0;
        assert_eq!(scrolled.scroll.get("admin"), Some(&1));
        assert_eq!(scrolled.scroll.get("event"), None);
        let far = press(&WatchUi::new(), &[Key::PageUp; 50]);
        assert_eq!(far.scroll["event"], 30);
        assert_eq!(press(&far, &[Key::PageDown; 50]).scroll["event"], 0);
        // Failing example: a pane whose rows all fit does not move, and its scroll map gets no entry.
        let on_web = WatchUi {
            selected: Some("pane:web".to_string()),
            ..WatchUi::new()
        };
        assert_eq!(one(&on_web, Key::Up).0.scroll, on_web.scroll);
        // Left and Right are not used.
        assert_eq!(one(&WatchUi::new(), Key::Left), (WatchUi::new(), WatchAction::None));
    }

    #[test]
    fn an_initial_runs_its_verb_at_once_and_anything_else_opens_the_command_line() {
        let on_web = press(&WatchUi::new(), &[Key::Tab]);
        let (ran, action) = one(&on_web, Key::Char('r'));
        assert_eq!((action, ran.input), (WatchAction::Submit("restart".to_string()), None));
        // An initial the target lacks goes to the command line rather than running something else.
        let on_admin = press(&WatchUi::new(), &[Key::Tab, Key::Tab]);
        let (typed, action) = one(&on_admin, Key::Char('r'));
        assert_eq!((action, typed.input.as_deref()), (WatchAction::Redraw, Some("r")));
        assert_eq!(
            one(&WatchUi::new(), Key::Char('q')).1,
            WatchAction::Submit("quit".to_string())
        );
        assert_eq!(
            one(&WatchUi::new(), Key::Char('h')).1,
            WatchAction::Submit("help".to_string())
        );
        // While the command line is open initials are ignored, and ":" opens it without typing itself.
        let typing = press(&on_web, &chars(":"));
        assert_eq!(typing.input.as_deref(), Some(""));
        let (typed, action) = one(&typing, Key::Char('r'));
        assert_eq!((action, typed.input.as_deref()), (WatchAction::Redraw, Some("r")));
    }

    #[test]
    fn the_command_line_edits_submits_and_does_nothing_when_closed() {
        assert_eq!(press(&WatchUi::new(), &chars("xy")).input.as_deref(), Some("xy"));
        let erased = press(&WatchUi::new(), &[Key::Char('x'), Key::Backspace, Key::Backspace]);
        assert_eq!(erased.input.as_deref(), Some(""));
        let typing = press(&WatchUi::new(), &chars(":stop"));
        let (done, action) = one(&typing, Key::Enter);
        assert_eq!((action, done.input), (WatchAction::Submit("stop".to_string()), None));
        assert_eq!(one(&WatchUi::new(), Key::Enter).1, WatchAction::None);
        // Multi-byte characters are erased whole.
        assert_eq!(
            press(&WatchUi::new(), &[Key::Char('あ'), Key::Char('い'), Key::Backspace])
                .input
                .as_deref(),
            Some("あ")
        );
        // The last result is cleared by the next key.
        let with_status = WatchUi {
            status: Some("nothing selected".to_string()),
            ..WatchUi::new()
        };
        assert_eq!(one(&with_status, Key::Tab).0.status, None);
        assert_eq!(one(&WatchUi::new(), Key::CtrlC).1, WatchAction::Quit);
    }

    #[test]
    fn focus_toggles_cycles_through_the_panes_alone_and_closes_in_order() {
        let on = toggle_focus(&WatchUi::new(), "web");
        assert_eq!(on.focus.as_deref(), Some("web"));
        assert_eq!(toggle_focus(&on, "web").focus, None);
        assert_eq!(toggle_focus(&on, "event").focus.as_deref(), Some("event"));
        assert_eq!(
            toggle_focus(&WatchUi::new(), "admin").selected.as_deref(),
            Some("pane:admin")
        );
        let focused = toggle_focus(&WatchUi::new(), "event");
        let next = one(&focused, Key::Tab).0;
        assert_eq!(next.selected.as_deref(), Some("pane:admin"));
        assert_eq!(one(&next, Key::Tab).0.selected.as_deref(), Some("pane:web"));
        // The ends wrap and never reach the servers.
        let last = WatchUi {
            selected: Some("pane:web".to_string()),
            index: 2,
            ..next.clone()
        };
        assert_eq!(one(&last, Key::Tab).0.selected.as_deref(), Some("pane:event"));
        // Esc: the command line first, then the focus, then the selection.
        let typing = WatchUi {
            input: Some("x".to_string()),
            ..toggle_focus(&WatchUi::new(), "web")
        };
        let closed = one(&typing, Key::Esc).0;
        assert_eq!((closed.input.clone(), closed.focus.as_deref()), (None, Some("web")));
        let unfocused = one(&closed, Key::Esc).0;
        assert_eq!(
            (unfocused.focus.clone(), unfocused.selected.as_deref()),
            (None, Some("pane:web"))
        );
        assert_eq!(one(&unfocused, Key::Esc).0.selected, None);
        // `f` goes through as a command, focusing being a verb like any other.
        let on_pane = WatchUi {
            selected: Some("pane:event".to_string()),
            index: 2,
            ..WatchUi::new()
        };
        assert_eq!(
            one(&on_pane, Key::Char('f')).1,
            WatchAction::Submit("focus".to_string())
        );
    }

    #[test]
    fn a_finished_result_shows_for_a_while_survives_keys_and_clears_on_esc() {
        let now = 1_700_000_000_000;
        let done = |at_ms: i64| WatchUi {
            flash: Some(WatchFlash {
                text: "update codex done 3.1s".to_string(),
                ok: true,
                at_ms,
            }),
            ..WatchUi::new()
        };
        assert_eq!(
            visible_flash(&done(now), now),
            Some(("update codex done 3.1s".to_string(), true))
        );
        assert!(visible_flash(&done(now), now + FLASH_TTL_MS - 1).is_some());
        // Failing examples: once its time is up, and when nothing has finished, there is nothing to show.
        assert_eq!(visible_flash(&done(now), now + FLASH_TTL_MS), None);
        assert_eq!(visible_flash(&WatchUi::new(), now), None);
        let after = press(&done(now), &[Key::Tab, Key::Char('x'), Key::Down]);
        assert!(visible_flash(&after, now).is_some(), "a keypress must not clear it");
        assert_eq!(one(&done(now), Key::Esc).0.flash, None);
        // The Esc that only closes the command line leaves the result alone.
        let typing = WatchUi {
            input: Some("rest".to_string()),
            ..done(now)
        };
        let closed = one(&typing, Key::Esc).0;
        assert!(closed.input.is_none() && visible_flash(&closed, now).is_some());
    }

    fn panel_of(events: usize, web_rows: usize) -> WatchPanel {
        use crate::watch::core::types::{
            clone::AccessPane,
            event::{Mark, WatchEvent},
        };
        let mut panel = WatchPanel::empty(1_000_000, 0, None);
        panel.servers = crate::test_support::typical_servers();
        panel.events = (0..events)
            .map(|n| WatchEvent {
                at_ms: n as i64 * 1_000,
                mark: Mark::Info,
                text: format!("event {n}"),
                tone: None,
            })
            .collect();
        panel.access = BTreeMap::from([
            (
                "web".to_string(),
                AccessPane {
                    file: None,
                    rows: (0..web_rows)
                        .map(|n| crate::test_support::access_raw(&format!("line {n}")))
                        .collect(),
                },
            ),
            (
                "admin".to_string(),
                AccessPane {
                    file: None,
                    rows: Vec::new(),
                },
            ),
        ]);
        panel
    }

    fn selection_of(panel: &WatchPanel, ui: &WatchUi) -> Selection {
        let layout = crate::watch::core::view::layout::watch_layout(Some(100), Some(24), None, None);
        next_selection(panel, Canvas::new(Paint::new(false), &layout, Clock::new(0)), ui)
    }

    fn keys_of(selection: &Selection) -> Vec<&str> {
        selection.targets.iter().map(|target| target.key.as_str()).collect()
    }

    #[test]
    fn what_can_be_selected_follows_the_panel_and_only_the_panes_while_one_fills_the_frame() {
        let panel = panel_of(3, 2);
        // Passing example: the servers come first and then the panes, in the order they are drawn.
        let all = selection_of(&panel, &WatchUi::new());
        assert_eq!(
            keys_of(&all),
            ["server:web", "server:admin", "pane:event", "pane:web", "pane:admin"]
        );
        // Failing example: with a pane filling the frame the servers are not on screen, so `stop` must not be typeable at them.
        let focused = selection_of(
            &panel,
            &WatchUi {
                focus: Some("web".to_string()),
                ..WatchUi::new()
            },
        );
        assert_eq!(keys_of(&focused), ["pane:event", "pane:web", "pane:admin"]);
    }

    #[test]
    fn a_selection_whose_row_disappeared_moves_to_the_neighbour_and_nothing_selected_stays_so() {
        let panel = panel_of(0, 0);
        // The selected key is still there: it wins over the remembered position.
        let kept = selection_of(
            &panel,
            &WatchUi {
                selected: Some("pane:event".to_string()),
                index: 0,
                ..WatchUi::new()
            },
        );
        assert_eq!((kept.selected.as_deref(), kept.index), (Some("pane:event"), 2));
        // The row is gone (a session ended): the cursor moves to the one at the same position rather than back to the top.
        let gone = selection_of(
            &panel,
            &WatchUi {
                selected: Some("session:111".to_string()),
                index: 1,
                ..WatchUi::new()
            },
        );
        assert_eq!((gone.selected.as_deref(), gone.index), (Some("server:admin"), 1));
        // A position past the end is clamped to the last row.
        let past = selection_of(
            &panel,
            &WatchUi {
                selected: Some("session:111".to_string()),
                index: 99,
                ..WatchUi::new()
            },
        );
        assert_eq!((past.selected.as_deref(), past.index), (Some("pane:admin"), 4));
        // Failing example: nothing selected selects nothing, whatever the remembered position is.
        let none = selection_of(
            &panel,
            &WatchUi {
                index: 3,
                ..WatchUi::new()
            },
        );
        assert_eq!((none.selected, none.index), (None, 3));
    }

    #[test]
    fn a_pane_can_be_scrolled_back_only_as_far_as_it_holds_more_than_it_shows() {
        let layout = crate::watch::core::view::layout::watch_layout(Some(100), Some(24), None, None);
        // A pane that holds many more entries than fit: it can be scrolled back, but not past its oldest entry.
        let long = selection_of(&panel_of(200, 1), &WatchUi::new());
        let event = long.scroll_max["event"];
        assert!(event > 0 && event < 200, "{event}");
        let shown = watch_pane_entries(
            &panel_of(200, 1),
            Canvas::new(Paint::new(false), &layout, Clock::new(0)),
            &WatchUi::new().view(),
        );
        assert_eq!(event, 200 - shown["event"]);
        // Failing examples: a pane whose entries all fit (one row, or none) cannot be scrolled, and every pane has an entry in the table.
        assert_eq!((long.scroll_max["web"], long.scroll_max["admin"]), (0, 0));
        assert_eq!(
            long.scroll_max.keys().map(String::as_str).collect::<Vec<_>>(),
            ["admin", "event", "web"]
        );
        let short = selection_of(&panel_of(1, 1), &WatchUi::new());
        assert!(short.scroll_max.values().all(|max| *max == 0), "{:?}", short.scroll_max);
    }

    #[test]
    fn the_view_carries_only_what_the_renderer_needs_and_backspace_with_nothing_typed_types_nothing() {
        let ui = WatchUi {
            selected: Some("server:web".to_string()),
            scroll: BTreeMap::from([("event".to_string(), 4)]),
            focus: Some("event".to_string()),
            input: Some("typed".to_string()),
            status: Some("a result".to_string()),
            ..WatchUi::new()
        };
        let view = ui.view();
        assert_eq!(view.selected.as_deref(), Some("server:web"));
        assert_eq!(view.scroll["event"], 4);
        assert_eq!(view.focus.as_deref(), Some("event"));
        assert_eq!(WatchUi::default(), WatchUi::new());
        // Backspace with the command line closed asks for a redraw and opens nothing.
        let (next, action) = one(&WatchUi::new(), Key::Backspace);
        assert_eq!((next.input, action), (None, WatchAction::Redraw));
    }

    #[test]
    fn the_panel_is_due_by_its_period_and_never_with_zero() {
        assert!(panel_due(600, 0, 600_000));
        assert!(!panel_due(600, 0, 599_999));
        assert!(!panel_due(0, 0, i64::MAX / 2));
    }
}
