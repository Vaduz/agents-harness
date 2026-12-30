//! The pane-level steps under `drive`: reading the screen of a pane, typing into it, waiting for a screen, and the keys that are sent only after a read.

use std::thread::sleep;
use std::time::{Duration, Instant};

use super::screen::{ScreenState, has_switch_dialog, parse_picker, parse_slider, result_after, screen_state};
use crate::message::io::pane::tmux;
use crate::msg;
use crate::process::tmux::Unanswered;

/// What `message::io::pane::tmux` comes to: the output, None when refused or absent, Err when it did not answer.
pub(super) type Said = Result<Option<String>, Unanswered>;

/// What the steps need from outside: a question to tmux (the screen of a pane, a key sent to it; None when tmux is absent or refuses, Err when it did not answer), a wait, and the clock that the waits are measured by. The real one is `REAL`; a test replaces all
/// three, so that a change is driven against screens that were taken from the real hosts, with no tmux and no waiting (the same shape as `stop::end::Io`).
pub(super) struct Io<'a> {
    pub tmux: &'a dyn Fn(&[&str]) -> Said,
    pub sleep: &'a dyn Fn(Duration),
    pub now: &'a dyn Fn() -> Instant,
}

/// The tmux of the machine, the real sleep and the real clock.
pub(super) const REAL: Io<'static> = Io {
    tmux: &tmux,
    sleep: &sleep,
    now: &Instant::now,
};

/// How long to wait for a screen to appear after a key.
pub(super) const SCREEN_WAIT: Duration = Duration::from_secs(6);
/// The interval of reading the screen, and the pause between two keys.
pub(super) const STEP: Duration = Duration::from_millis(120);

/// The screen of the pane with the rows that tmux wrapped joined back (`-J`): a pane that holds a quarter of a window is narrow, and a result line or a model row that wrapped would otherwise be cut in two.
pub(super) fn screen(io: &Io, pane: &str) -> Option<String> {
    // Every use waits for something to appear, so a screen that was not read is one where it has not appeared yet.
    (io.tmux)(&["capture-pane", "-p", "-J", "-t", pane]).ok().flatten()
}

pub(super) fn press(io: &Io, pane: &str, key: &str) -> Result<(), String> {
    sent(io, &["send-keys", "-t", pane, key], pane, key)?;
    (io.sleep)(STEP);
    Ok(())
}

/// Hands keys to tmux. The reason when it refused them, or did not answer (and may have typed them all the same).
fn sent(io: &Io, args: &[&str], pane: &str, key: &str) -> Result<(), String> {
    match (io.tmux)(args) {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(msg!(
            "workers.set_key_failed",
            "tmux send-keys が失敗した（ペイン {pane}、キー {key}）",
            pane = pane,
            key = key
        )),
        Err(unanswered) => Err(msg!(
            "workers.set_key_unanswered",
            "{unanswered}。ペイン {pane} にキー {key} を送れたかは分からない",
            unanswered = unanswered,
            pane = pane,
            key = key
        )),
    }
}

pub(super) fn type_line(io: &Io, pane: &str, line: &str) -> Result<(), String> {
    sent(io, &["send-keys", "-t", pane, "-l", "--", line], pane, line)?;
    (io.sleep)(STEP);
    press(io, pane, "Enter")
}

/// Waits up to `limit` for the screen to satisfy `found` and returns what it found, None when it did not.
pub(super) fn wait_within<T>(io: &Io, pane: &str, limit: Duration, found: impl Fn(&str) -> Option<T>) -> Option<T> {
    let start = (io.now)();
    loop {
        if let Some(text) = screen(io, pane)
            && let Some(got) = found(&text)
        {
            return Some(got);
        }
        if (io.now)().duration_since(start) >= limit {
            return None;
        }
        (io.sleep)(STEP);
    }
}

/// `wait_within` for `SCREEN_WAIT`.
pub(super) fn wait_for<T>(io: &Io, pane: &str, found: impl Fn(&str) -> Option<T>) -> Option<T> {
    wait_within(io, pane, SCREEN_WAIT, found)
}

/// Whether the screen is read as one with none of the picker, the confirmation and the slider (`ScreenState::Closed`; a screen that cannot be told is not closed). The command that was typed is echoed into the history
/// together with its result only when the screen is closed, so the result of an earlier command of the same name (still on the screen) is never taken for this one while one of them is open.
pub(super) fn closed(text: &str) -> bool {
    screen_state(text) == ScreenState::Closed
}

/// The result line of `command` once the screen is closed.
pub(super) fn result_of(text: &str, command: &str) -> Option<String> {
    closed(text).then(|| result_after(text, command)).flatten()
}

/// The last lines of the screen that are not blank, for the report of a stop.
pub(super) fn screen_tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(14)..].join("\n")
}

/// The reason a step stops, as the error. Nothing is sent here: whatever way a step ends, `finish` reads the screen and closes it.
pub(super) fn stop<T>(reason: String) -> Result<T, String> {
    Err(reason)
}

/// Whether the picker or the scale is on the screen (the screens whose keys are arrows and `s`).
pub(super) fn picker_or_slider(text: &str) -> bool {
    !closed(text) && (parse_picker(text).is_some() || parse_slider(text).is_some())
}

/// Whether the confirmation of a model change is open (the screen whose key is `Enter`): a transcript above the input box may quote its title.
pub(super) fn switch_dialog(text: &str) -> bool {
    !closed(text) && has_switch_dialog(text)
}

/// The size of the pane as `<columns>x<rows>`, `?` when tmux does not say.
pub(super) fn size(io: &Io, pane: &str) -> String {
    (io.tmux)(&["display-message", "-p", "-t", pane, "#{pane_width}x#{pane_height}"])
        .ok()
        .flatten()
        .map_or_else(|| "?".to_string(), |out| out.trim().to_string())
}

/// Sends `key` only when the screen read just before it satisfies `wanted`; otherwise sends nothing and says that the screen is not the one that takes this key. Every arrow, `s` and the `Enter` of the confirmation go
/// through here, so no key is sent to a screen that was not read, and none after the picker went away (a key typed into the box or into a dialog would be read as a message, or choose and save a value).
pub(super) fn press_when(io: &Io, pane: &str, key: &str, wanted: impl Fn(&str) -> bool) -> Result<(), String> {
    match screen(io, pane) {
        Some(text) if wanted(&text) => press(io, pane, key),
        Some(_) => stop(msg!(
            "workers.set_screen_gone",
            "キー {key} を送る前に画面を読んだが、そのキーを受け付ける画面（モデルの選択・effort の選択・確認）が表示されていない。何も送らずに中止した",
            key = key
        )),
        None => stop(msg!(
            "workers.set_pane_unreadable",
            "キー {key} を送る前にペイン {pane} の画面を読めない。何も送らずに中止した",
            key = key,
            pane = pane
        )),
    }
}
