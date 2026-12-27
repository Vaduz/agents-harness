//! Rows that go outside the frame: the startup banner, the bottom line, the heartbeat.
//!
//! The panel folds into a frame; these have none and use the same indent as an event row. Each is one shot and holds no state: even the spinner's frame number
//! is counted by the caller.

use super::{Clock, since};
use crate::msg;
use crate::watch::core::term::{Paint, mark_glyph};
use crate::watch::core::text_width::{truncate_display, wrap_display};
use crate::watch::core::types::event::{Mark, Tone};

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// What the bottom line shows. One thing at a time, by priority.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BottomLineView {
    /// What has been typed so far, or None when the command line is not open.
    pub input: Option<String>,
    /// The result of the last command (a typo, say). The next keypress clears it.
    pub status: Option<String>,
    /// The name of the action currently running; no further command is accepted meanwhile.
    pub busy: Option<String>,
    /// The result of an action that just finished, shown for a few seconds.
    pub flash: Option<(String, bool)>,
    /// What can be typed at whatever the cursor is on.
    pub hint: String,
    /// The spinner's frame, counted the same way as in `render_heartbeat`.
    pub frame: usize,
}

/// The bottom line. One thing at a time, by priority: a running action, then what is being typed, then the last result, then a finished action's result, then
/// what can be typed. A running action wins because an install or a build takes tens of seconds, and with only the spinner moving it looks like the keypress did
/// nothing. A typo outranks a finished action's result because it comes from the current keypress. It wraps rather than truncating, so a long hint does not lose
/// its tail; the number of rows returned is also its share of the terminal's height.
pub fn render_bottom_line(view: &BottomLineView, paint: Paint, width: usize) -> Vec<String> {
    let spin = SPINNER[view.frame % SPINNER.len()];
    let line = if let Some(busy) = &view.busy {
        format!(
            "  {} {} {}",
            paint.paint(spin, Tone::Warn),
            paint.paint(&msg!("watch.outer.busy", "実行中: {label}", label = busy), Tone::Warn),
            paint.paint(&msg!("watch.outer.keeps_updating", "· 画面は更新され続ける"), Tone::Dim)
        )
    } else if let Some(input) = &view.input {
        format!(
            "  {} {input}{}  {}",
            paint.paint(">", Tone::Accent),
            paint.paint("▏", Tone::Accent),
            paint.paint(&view.hint, Tone::Dim)
        )
    } else if let Some(status) = &view.status {
        format!("  {} {}", paint.paint("▲", Tone::Warn), paint.paint(status, Tone::Warn))
    } else if let Some((text, ok)) = &view.flash {
        flash_line(text, *ok, paint, width)
    } else {
        format!(
            "  {} {}",
            paint.paint(spin, Tone::Accent),
            paint.paint(&view.hint, Tone::Dim)
        )
    };
    wrap_display(&line, width, "    ")
}

/// A finished action's result, always on exactly one row (truncated if need be). Wrapping would grow the bottom line's share for a few seconds, shrinking and
/// then restoring the panel, and the screen would jump at every action. The glyph is the one the event log uses, because the same event appears in both places.
fn flash_line(text: &str, ok: bool, paint: Paint, width: usize) -> String {
    let glyph = mark_glyph(if ok { Mark::Cmd } else { Mark::Error }).0;
    let tone = if ok { Tone::Ok } else { Tone::Bad };
    // The glyph and the spaces around it (`  ` + glyph + ` `) cost four cells.
    let text = truncate_display(text, width.saturating_sub(4));
    format!("  {} {}", paint.paint(glyph, tone), paint.paint(&text, tone))
}

/// The row shown while waiting, rewritten in place. It leaves no history.
pub struct Heartbeat<'a> {
    pub now_ms: i64,
    pub started_at_ms: i64,
    /// The repository's head, or None while the clone group is off.
    pub head: Option<&'a str>,
    /// Seconds until the next check, or None when there is none.
    pub next_check_seconds: Option<u64>,
    pub frame: usize,
    pub note: Option<&'a str>,
}

pub fn render_heartbeat(beat: &Heartbeat, paint: Paint, clock: Clock) -> String {
    let spin = paint.paint(SPINNER[beat.frame % SPINNER.len()], Tone::Accent);
    let mut parts = vec![paint.paint(&clock.time(beat.now_ms), Tone::Dim)];
    if let Some(note) = beat.note {
        parts.push(note.to_string());
    } else if let Some(head) = beat.head {
        parts.push(paint.paint(
            &msg!(
                "watch.outer.in_sync",
                "{head} と同じ",
                head = head.chars().take(7).collect::<String>()
            ),
            Tone::Dim,
        ));
    }
    parts.push(paint.paint(
        &msg!(
            "watch.outer.up",
            "稼働 {uptime}",
            uptime = since(beat.now_ms, Some(beat.started_at_ms))
        ),
        Tone::Dim,
    ));
    if let Some(seconds) = beat.next_check_seconds {
        parts.push(paint.paint(
            &msg!(
                "watch.outer.next_check",
                "次の git 確認まで {seconds}s",
                seconds = seconds
            ),
            Tone::Dim,
        ));
    }
    format!("  {spin} {}", parts.join(&paint.paint(" · ", Tone::Dim)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::text_width::display_width;

    fn plain() -> Paint {
        Paint::new(false)
    }

    fn base() -> BottomLineView {
        BottomLineView {
            hint: "Tab select".to_string(),
            ..BottomLineView::default()
        }
    }

    #[test]
    fn the_bottom_line_shows_one_thing_by_priority() {
        // Passing examples: only the controls while idle; the command line while typing; a running action beats typing; a typo beats a finished result.
        assert_eq!(render_bottom_line(&base(), plain(), 80), ["  ⠋ Tab select"]);
        let typing = BottomLineView {
            input: Some("rest".to_string()),
            hint: "server:web  restart | stop".to_string(),
            ..base()
        };
        let text = render_bottom_line(&typing, plain(), 80).join("\n");
        assert!(text.contains("> rest") && text.contains("restart | stop"));
        let busy = BottomLineView {
            input: Some("x".to_string()),
            busy: Some("restart admin".to_string()),
            ..base()
        };
        let text = render_bottom_line(&busy, plain(), 80).join("\n");
        assert!(text.contains("restart admin") && !text.contains("> x"));
        let both = BottomLineView {
            status: Some("nothing selected".to_string()),
            flash: Some(("restart admin done 8.1s".to_string(), true)),
            ..base()
        };
        let text = render_bottom_line(&both, plain(), 80).join("\n");
        assert!(text.contains("nothing selected") && !text.contains("restart admin done"));
    }

    #[test]
    fn a_long_hint_wraps_without_losing_its_tail_and_a_result_is_cut_to_one_row() {
        let long = BottomLineView {
            hint: "x".repeat(200),
            ..base()
        };
        let rows = render_bottom_line(&long, plain(), 40);
        assert!(rows.iter().all(|row| display_width(row) <= 40));
        assert!(rows.join("").replace(' ', "").contains(&"x".repeat(200)));
        let ok = BottomLineView {
            flash: Some(("update tool:codex done 12.4s".to_string(), true)),
            ..base()
        };
        assert_eq!(
            render_bottom_line(&ok, plain(), 80),
            ["  » update tool:codex done 12.4s"]
        );
        let failed = BottomLineView {
            flash: Some(("update tool:codex failed 1.2s".to_string(), false)),
            ..base()
        };
        assert_eq!(
            render_bottom_line(&failed, plain(), 80),
            ["  ✕ update tool:codex failed 1.2s"]
        );
        let wide = BottomLineView {
            flash: Some((format!("update {}", "x".repeat(200)), false)),
            ..base()
        };
        let rows = render_bottom_line(&wide, plain(), 40);
        assert_eq!(rows.len(), 1);
        assert!(display_width(&rows[0]) <= 40);
    }

    #[test]
    fn the_heartbeat_leaves_out_what_it_does_not_have() {
        let clock = Clock::new(0);
        let full = render_heartbeat(
            &Heartbeat {
                now_ms: 3_661_000,
                started_at_ms: 0,
                head: Some("abcdef1234"),
                next_check_seconds: Some(5),
                frame: 3,
                note: None,
            },
            plain(),
            clock,
        );
        assert!(
            full.starts_with("  ⠸ 01:01:01 · abcdef1 と同じ · 稼働 1h1m · 次の git 確認まで 5s"),
            "{full}"
        );
        // The clone group off: no head and no next check.
        let bare = render_heartbeat(
            &Heartbeat {
                now_ms: 61_000,
                started_at_ms: 0,
                head: None,
                next_check_seconds: None,
                frame: 0,
                note: None,
            },
            plain(),
            clock,
        );
        assert_eq!(bare, "  ⠋ 00:01:01 · 稼働 1m");
    }
}
