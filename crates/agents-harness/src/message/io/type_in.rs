//! Typing the notice into the target's pane: the steps, in order, and the confirmation that the line was sent
//! (→ docs/decisions/message.md#通知はあて先が-idle-のときだけ決まった-1-行をペインへ打つ).
//!
//! The caller holds the target's lock. Every fact is read again here, inside the lock, because the decision to type was made before it. The steps: check the facts, type the line (`send-keys -l`), wait,
//! send Enter, and see that the session left `idle` or changed its state after the typing. Enter sent at once after the line was lost once for each CLI in the measurement, so when nothing changed
//! the screen is read, and only if the line is still in the input box is Enter sent a second time (never the line again, so it cannot be typed twice). If that does not change anything either, the
//! message goes back to pending.

use std::thread::sleep;
use std::time::Instant;

use super::pane::{facts, tmux};
use crate::message::core::notify::{Hold, judge};
use crate::message::core::target::Peer;
use crate::message::core::tune::{CONFIRM_STEP, CONFIRM_WAIT, ENTER_DELAY, RECENT_KEY_SECONDS};
use crate::msg;
use crate::process::tmux::Unanswered;
use crate::session_status::Status;

/// How a try ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Typed {
    /// The line was sent: the session left `idle` or changed its state.
    Sent,
    /// Nothing was typed.
    Held(Hold),
    /// tmux refused the line or the Enter, so it was not sent. The reason.
    Failed(String),
    /// The line and the Enter were typed but the session was not seen to take it. The reason. The line may still have been taken (a loaded machine), so a caller that has another fact to read (the conversation id after `/clear`) reads it.
    Unconfirmed(String),
    /// tmux was handed keys (or had taken them) and did not answer, so it is not known whether the line arrived. The reason. It is not typed again: a second copy would follow the first into the input box.
    Unknown(String),
}

/// Whether `screen` (the visible text of the pane) still shows `id` in its last lines, where the input box is.
pub fn id_in_input_box(screen: &str, id: &str) -> bool {
    let lines: Vec<&str> = screen.lines().filter(|line| !line.trim().is_empty()).collect();
    lines.iter().rev().take(6).any(|line| line.contains(id))
}

/// Whether the state read after the typing shows the line was sent: the session is no longer idle, or its state changed after `typed_at_ms`.
pub fn left_idle(status: &Status, status_at_ms: Option<i64>, typed_at_ms: i64) -> bool {
    !status.is_idle() || status_at_ms.is_some_and(|at| at >= typed_at_ms)
}

/// Waits up to `CONFIRM_WAIT` for the session to show it took the line. `state` reads (status, when it last changed); None means the session is gone, which counts as no.
fn confirmed(state: &mut dyn FnMut() -> Option<(Status, Option<i64>)>, typed_at_ms: i64) -> bool {
    let start = Instant::now();
    loop {
        if let Some((status, at)) = state()
            && left_idle(&status, at, typed_at_ms)
        {
            return true;
        }
        if start.elapsed() >= CONFIRM_WAIT {
            return false;
        }
        sleep(CONFIRM_STEP);
    }
}

/// tmux did not answer once keys were on their way: it may have typed them all the same.
fn unknown_keys(pane: &str, unanswered: Unanswered) -> Typed {
    Typed::Unknown(msg!(
        "message.keys_unanswered",
        "{unanswered}。宛先のペイン {pane} に入力できたかどうかは分からない。送り直さない（宛先は harness message read で読める）",
        unanswered = unanswered,
        pane = pane
    ))
}

/// Types `line` into the pane of `peer`, if the facts allow it, and sees that it was sent. `state` reads the session's state (status, time of its last change), and `id` is the id inside `line`.
pub fn type_notice(
    peer: &Peer,
    line: &str,
    id: &str,
    state: &mut dyn FnMut() -> Option<(Status, Option<i64>)>,
) -> Typed {
    let Some(pane) = peer.pane.as_deref() else {
        return Typed::Held(Hold::Dead);
    };
    let Some((status, _)) = state() else {
        return Typed::Held(Hold::AgentGone);
    };
    let now = match facts(pane, peer.pid, &status) {
        Ok(Some(now)) => now,
        Ok(None) => return Typed::Held(Hold::Dead),
        Err(unanswered) => return Typed::Held(Hold::Unanswered(unanswered.to_string())),
    };
    if let Err(hold) = judge(&now, RECENT_KEY_SECONDS) {
        return Typed::Held(hold);
    }
    let typed_at_ms = crate::clock::now_ms();
    match tmux(&["send-keys", "-t", pane, "-l", "--", line]) {
        Ok(Some(_)) => {}
        Ok(None) => {
            return Typed::Failed(msg!(
                "message.type_failed",
                "tmux send-keys が断られた（宛先のペイン {pane}）",
                pane = pane
            ));
        }
        Err(unanswered) => return unknown_keys(pane, unanswered),
    }
    sleep(ENTER_DELAY);
    match tmux(&["send-keys", "-t", pane, "Enter"]) {
        Ok(Some(_)) => {}
        Ok(None) => {
            return Typed::Failed(msg!(
                "message.enter_failed",
                "tmux send-keys Enter が断られた（宛先のペイン {pane}）",
                pane = pane
            ));
        }
        Err(unanswered) => return unknown_keys(pane, unanswered),
    }
    if confirmed(state, typed_at_ms) {
        return Typed::Sent;
    }
    let screen = match tmux(&["capture-pane", "-p", "-t", pane]) {
        Ok(screen) => screen.unwrap_or_default(),
        Err(unanswered) => return unknown_keys(pane, unanswered),
    };
    if id_in_input_box(&screen, id) {
        match tmux(&["send-keys", "-t", pane, "Enter"]) {
            Ok(Some(_)) if confirmed(state, typed_at_ms) => return Typed::Sent,
            Ok(_) => {}
            Err(unanswered) => return unknown_keys(pane, unanswered),
        }
    }
    Typed::Unconfirmed(msg!(
        "message.not_sent",
        "通知の行を入力したが、宛先が受け取ったことを確認できなかった（宛先のペイン {pane}）。メッセージは保留のまま残るので、送り直さない",
        pane = pane
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host_screens::screen;

    #[test]
    fn the_line_counts_as_sent_when_the_session_left_idle_or_changed_after_the_typing() {
        // (status, last change, typed at, sent) — passing: busy; idle but changed since; failing: idle and unchanged, no change time at all.
        let rows = [
            ("busy", Some(10), 100, true),
            ("waiting", None, 100, true),
            ("idle", Some(100), 100, true),
            ("idle", Some(150), 100, true),
            ("idle", Some(99), 100, false),
            ("idle", None, 100, false),
            // A word the harness does not know is not idle: it counts as having left idle.
            ("thinking", None, 100, true),
        ];
        for (status, at, typed, sent) in rows {
            let status = Status::from_host(Some(status));
            assert_eq!(left_idle(&status, at, typed), sent, "{status} {at:?} {typed}");
        }
    }

    #[test]
    fn the_line_is_in_the_input_box_only_when_it_is_in_the_last_lines_of_the_screen() {
        let id = "m-1-12345678";
        let history = format!(
            "> [harness message] {id} が x から届いた\n● 読む\n\n\n{}",
            "…\n".repeat(8)
        );
        let box_ = format!(
            "lots of output\n{}\n> [harness message] {id} が x から届いた。\n\n",
            "x\n".repeat(3)
        );
        // Passing: the id is in the last lines. Failing: it only appears far up in the history, or not at all.
        assert!(id_in_input_box(&box_, id));
        assert!(!id_in_input_box(&history, id));
        assert!(!id_in_input_box("nothing here", id));
        assert!(!id_in_input_box("", id));
    }

    #[test]
    fn the_typed_line_is_found_in_the_input_box_of_a_real_screen_and_not_in_one_where_it_was_not_typed() {
        // The screens as the hosts drew them in isolated panes of 100 columns (Claude Code 2.1.332 and codex-cli 0.171.0, 2026-11-27, `capture-pane -p`), after the line was typed with `send-keys -l` and before Enter. Passing: the
        // notice line in the box of each host (it wraps over two lines; the id is on the first), and `/clear` in the box of Claude (the command menu is drawn above the box, with `/clear` in it too). Failing: the same hosts
        // before anything was typed, and a screen of the other typed line. `/clear` has no sample for Codex: Codex is restarted instead (restart/other/clear.rs), and the wait for the new conversation id
        // reads the record of the session, not a screen, so it has no screen to sample.
        let id = "m-1a2b3c4d5e6-12345678";
        let claude_notice = screen("claude", "2.1.332", "typed-notice");
        let codex_notice = screen("codex", "0.171.0", "typed-notice");
        let claude_clear = screen("claude", "2.1.332", "typed-clear");
        assert!(id_in_input_box(&claude_notice, id));
        assert!(id_in_input_box(&codex_notice, id));
        assert!(id_in_input_box(&claude_clear, "/clear"));
        assert!(!id_in_input_box(&screen("claude", "2.1.332", "banner-empty"), id));
        assert!(!id_in_input_box(&screen("codex", "0.171.0", "banner-empty"), id));
        assert!(!id_in_input_box(&screen("claude", "2.1.332", "banner-empty"), "/clear"));
        assert!(!id_in_input_box(&claude_clear, id));
        assert!(!id_in_input_box(&claude_notice, "/clear"));
    }
}
