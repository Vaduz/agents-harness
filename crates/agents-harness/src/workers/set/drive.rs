//! Driving the `/model` picker and the `/effort` slider of the Worker's pane with keys, so that the choice is used for this session only (the screens are read by `super::screen`).
//! Every step reads the screen again before the next key, and on any surprise stops; a screen that is read as open is then closed with `Escape` (which cancels the picker without choosing anything), and no key is sent to one that is not.

use std::cell::RefCell;
use std::time::Duration;

use super::pane::{
    Io, REAL, SCREEN_WAIT, closed, picker_or_slider, press, press_when, result_of, screen, screen_tail, size, stop,
    switch_dialog, type_line, wait_for, wait_within,
};
use super::screen::{
    Picker, ScreenState, cursor_on, cursor_steps, effort_steps, keys, line_names, parse_picker, parse_slider,
    screen_state,
};
use crate::msg;

/// What was done.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The session already ran with the wanted values; nothing was chosen.
    Already,
    /// The choice was taken for this session only; the line the screen said.
    Set(String),
}

/// Why a change stopped.
#[derive(Debug, PartialEq, Eq)]
pub struct Stop {
    pub reason: String,
    /// The screen is open, or it cannot be confirmed that it is closed: whatever is typed into the pane now may be read as keys.
    pub unclosed: bool,
}

/// The screen is open and cannot be read in this pane.
fn cut_off(io: &Io, pane: &str) -> String {
    msg!(
        "workers.set_screen_cut_off",
        "画面は開いたが、読めない（ペイン {pane} は {size}）。何も選ばずに中止した。小さいペインでは画面が切れるので、Organizer は `tmux resize-pane -Z -t {pane}` でペインを広げ、`harness workers set --worker <番号>` を実行し、同じ resize のコマンドで戻す",
        pane = pane,
        size = size(io, pane)
    )
}

/// Whether the screen of the pane is read as open.
fn is_open(io: &Io, pane: &str) -> bool {
    screen(io, pane).is_some_and(|text| screen_state(&text) == ScreenState::Open)
}

/// Sends the arrow keys one by one, reading the screen before each (the picker or the scale must still be on it).
fn send_all(io: &Io, pane: &str, list: &[String]) -> Result<(), String> {
    for key in list {
        press_when(io, pane, key, picker_or_slider)?;
    }
    Ok(())
}

/// Waits for a picker that `wanted` accepts and that is drawn to its last line, so that neither a row nor the effort line is still to come. When that line does not appear within the limit (a host that words it
/// differently), the last such picker with its effort line is taken; one without an effort line is not, because the effort would then be left as it is without a word.
fn wait_for_picker(io: &Io, pane: &str, wanted: impl Fn(&Picker) -> bool) -> Option<Picker> {
    let last = RefCell::new(None);
    let complete = wait_for(io, pane, |text| {
        let picker = parse_picker(text).filter(|picker| !closed(text) && wanted(picker))?;
        if picker.complete {
            return Some(picker);
        }
        if picker.effort.is_some() {
            *last.borrow_mut() = Some(picker);
        }
        None
    });
    complete.or_else(|| last.into_inner())
}

/// Brings the picker to the row `model` (when given) and the effort `want_effort` (the effort the picker showed first when none is given, because a picker that moves to another model shows that model's own default effort),
/// and returns the picker as it is then, or the reason it could not.
fn steer_picker(io: &Io, pane: &str, first: &Picker, model: &str, effort: Option<&str>) -> Result<Picker, String> {
    let Some(steps) = cursor_steps(first, model) else {
        if first.scrolled {
            return stop(cut_off(io, pane));
        }
        let names: Vec<&str> = first.rows.iter().map(|row| row.name.as_str()).collect();
        return stop(msg!(
            "workers.set_no_model_row",
            "選択画面にモデル {model} が無い（画面のモデル: {names}）。何も選ばずに中止した。画面にあるモデルの名前を --model に指定する",
            model = model,
            names = names.join(" / ")
        ));
    };
    send_all(io, pane, &keys(steps, "Down", "Up"))?;
    let moved = wait_for_picker(io, pane, |picker| cursor_on(picker, model));
    let Some(moved) = moved else {
        return stop(msg!(
            "workers.set_cursor_lost",
            "カーソルをモデル {model} の行に移動できなかった。何も選ばずに中止した",
            model = model
        ));
    };
    let target = effort.map(str::to_string).or_else(|| first.effort.clone());
    let (Some(target), Some(shown)) = (target, moved.effort.clone()) else {
        return Ok(moved);
    };
    let Some(steps) = effort_steps(&shown, &target) else {
        return stop(unreadable_effort(&shown, &target));
    };
    send_all(io, pane, &keys(steps, "Right", "Left"))?;
    let settled = wait_for(io, pane, |text| {
        parse_picker(text).filter(|picker| picker.effort.as_deref() == Some(target.as_str()))
    });
    settled.map_or_else(
        || {
            stop(msg!(
                    "workers.set_effort_unreachable",
                    "effort を {effort} にできなかった（このモデルの選択肢に無いか、画面が変わらなかった）。何も選ばずに中止した",
                    effort = target
                ),
            )
        },
        Ok,
    )
}

fn unreadable_effort(shown: &str, target: &str) -> String {
    msg!(
        "workers.set_effort_unknown",
        "effort の段階を読めない（画面 {shown}・指定した値 {target}）。何も選ばずに中止した",
        shown = shown,
        target = target
    )
}

/// Chooses the model and the effort in the picker for this session only (`s`), and answers the confirmation that a change of the model re-reads the history (the caller has judged that this is the time to change it).
fn through_picker(io: &Io, pane: &str, model: &str, effort: Option<&str>) -> Result<Outcome, String> {
    type_line(io, pane, "/model")?;
    let Some(first) = wait_for_picker(io, pane, |_| true) else {
        if is_open(io, pane) {
            return stop(cut_off(io, pane));
        }
        return stop(msg!(
            "workers.set_no_picker",
            "/model を入力したが、選択画面が表示されなかった（{seconds} 秒）。何も選ばずに中止した",
            seconds = SCREEN_WAIT.as_secs()
        ));
    };
    let current = first.rows.iter().find(|row| row.cursor).is_some_and(|row| row.current);
    let wanted_here = cursor_on(&first, model);
    let picker = steer_picker(io, pane, &first, model, effort)?;
    let name = picker
        .rows
        .iter()
        .find(|row| row.cursor)
        .map_or(model.to_string(), |row| row.name.clone());
    let already = current && wanted_here && picker.effort == first.effort;
    if already {
        return Ok(Outcome::Already);
    }
    press_when(io, pane, "s", picker_or_slider)?;
    let seen = wait_for(io, pane, |text| {
        if switch_dialog(text) {
            Some(None)
        } else {
            result_of(text, "/model").map(Some)
        }
    });
    let line = match seen {
        Some(Some(line)) => line,
        Some(None) => {
            press_when(io, pane, "Enter", switch_dialog)?;
            wait_for(io, pane, |text| result_of(text, "/model")).ok_or_else(|| unconfirmed(pane))?
        }
        None => return Err(unconfirmed(pane)),
    };
    verify(&line, Some(&name), picker.effort.as_deref().or(effort))
}

/// Chooses the effort on the slider for this session only (`s`).
fn through_slider(io: &Io, pane: &str, effort: &str) -> Result<Outcome, String> {
    type_line(io, pane, "/effort")?;
    let Some(shown) = wait_for(io, pane, |text| parse_slider(text).filter(|_| !closed(text))) else {
        if is_open(io, pane) {
            return stop(cut_off(io, pane));
        }
        return stop(msg!(
            "workers.set_no_slider",
            "/effort を入力したが、選択画面が表示されなかった（{seconds} 秒）。何も選ばずに中止した",
            seconds = SCREEN_WAIT.as_secs()
        ));
    };
    let Some(steps) = effort_steps(&shown, effort) else {
        return stop(unreadable_effort(&shown, effort));
    };
    if steps == 0 {
        return Ok(Outcome::Already);
    }
    send_all(io, pane, &keys(steps, "Right", "Left"))?;
    if wait_for(io, pane, |text| parse_slider(text).filter(|level| level == effort)).is_none() {
        return stop(msg!(
            "workers.set_effort_unreachable",
            "effort を {effort} にできなかった（このモデルの選択肢に無いか、画面が変わらなかった）。何も選ばずに中止した",
            effort = effort
        ));
    }
    press_when(io, pane, "s", picker_or_slider)?;
    let line = wait_for(io, pane, |text| result_of(text, "/effort")).ok_or_else(|| unconfirmed(pane))?;
    verify(&line, None, Some(effort))
}

fn unconfirmed(pane: &str) -> String {
    msg!(
        "workers.set_unconfirmed",
        "s キーを送ったが、このセッションだけに適用したという行が画面に表示されなかった（ペイン {pane}）。画面を確認する",
        pane = pane
    )
}

fn verify(line: &str, model: Option<&str>, effort: Option<&str>) -> Result<Outcome, String> {
    if line_names(line, model, effort) {
        Ok(Outcome::Set(line.to_string()))
    } else {
        Err(msg!(
            "workers.set_mismatch",
            "画面の表示が、指定した値と一致しない: {line}",
            line = line
        ))
    }
}

/// How long to wait for the screen to close after `Escape`.
const CLOSE_WAIT: Duration = Duration::from_secs(2);

/// How many times `Escape` is sent to close the screen: the confirmation goes back to the picker with the first, and the picker closes with the next.
const ESCAPES: usize = 3;

/// What every way out of a change does, whatever the step ended with: read the screen, and while the picker, the scale or the confirmation is read as open, close it with `Escape` (which chooses and saves nothing: measured with
/// Claude Code 2.1.325), because once the lock of the target is released a notice typed into an open picker is read as keys, and a digit key would choose and save into the user's settings. `Escape` is sent only to a screen
/// that was just read as open (into a session that works on something it interrupts). A screen that cannot be read, that does not close, or that is not told to be open or closed is said so, with the last lines of the
/// screen, and the result is an error with `unclosed`. A stop is reported with the screen as it was when the step ended.
fn finish(io: &Io, pane: &str, result: Result<Outcome, String>) -> Result<Outcome, Stop> {
    let unclosed = |reason: String| Stop { reason, unclosed: true };
    let Some(first) = screen(io, pane) else {
        return Err(unclosed(join_lines(
            result.err(),
            msg!(
                "workers.set_pane_unreadable_end",
                "操作の後にペイン {pane} の画面を読めない。選択画面が開いたままかを確認できない",
                pane = pane
            ),
            None,
        )));
    };
    let mut now = Some(first.clone());
    let mut sent = 0;
    while now
        .as_deref()
        .is_some_and(|text| screen_state(text) == ScreenState::Open)
        && sent < ESCAPES
    {
        let _ = press(io, pane, "Escape");
        sent += 1;
        now = wait_within(io, pane, CLOSE_WAIT, |text| closed(text).then(|| text.to_string()))
            .or_else(|| screen(io, pane));
    }
    // A screen that cannot be read after the keys is not a closed screen: it is said that it cannot be confirmed (and the exit code is 1).
    let Some(now) = now else {
        return Err(unclosed(join_lines(
            result.err(),
            msg!(
                "workers.set_pane_unreadable_after",
                "Escape の後にペイン {pane} の画面を読めない。画面が閉じたかを確認できない（開いたままの可能性がある）",
                pane = pane
            ),
            Some(screen_tail(&first)),
        )));
    };
    let sentence = match screen_state(&now) {
        ScreenState::Closed => {
            return result.map_err(|reason| Stop {
                reason: join_lines(
                    Some(reason),
                    msg!("workers.set_screen_was", "中止したときの画面:"),
                    Some(screen_tail(&first)),
                ),
                unclosed: false,
            });
        }
        ScreenState::Open => msg!(
            "workers.set_not_closed",
            "Escape を送ったが、画面が開いたまま（ペイン {pane}）。このペインの画面を見て、閉じる",
            pane = pane
        ),
        ScreenState::Unknown => msg!(
            "workers.set_close_unknown",
            "ペイン {pane}（{size}）の画面が閉じたと確認できない（入力欄も、開いた画面も読めない）。このペインにはこれ以上キーを送らない。画面を見て、開いていれば閉じる",
            pane = pane,
            size = size(io, pane)
        ),
    };
    Err(unclosed(join_lines(result.err(), sentence, Some(screen_tail(&now)))))
}

/// The lines of a stop joined: the reason (when there is one), the sentence, and the screen.
fn join_lines(reason: Option<String>, sentence: String, screen: Option<String>) -> String {
    [reason, Some(sentence), screen]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

/// Changes the model and the effort of the session in `pane` for this session only: the picker when a model is given, the slider when only an effort is. The caller holds the lock of the pane and has judged the facts.
/// The screen is closed, or the failure says that it is open, whatever way this ends (`finish`).
pub fn change(pane: &str, model: Option<&str>, effort: Option<&str>) -> Result<Outcome, Stop> {
    change_with(&REAL, pane, model, effort)
}

/// `change` with what it needs from outside given (`Io`): the same steps, so that a test can drive them against recorded screens.
pub(super) fn change_with(io: &Io, pane: &str, model: Option<&str>, effort: Option<&str>) -> Result<Outcome, Stop> {
    let result = match (model, effort) {
        (Some(model), effort) => through_picker(io, pane, model, effort),
        (None, Some(effort)) => through_slider(io, pane, effort),
        (None, None) => Err(msg!("workers.set_nothing", "モデルも effort も指定が無い")),
    };
    finish(io, pane, result)
}

#[cfg(test)]
mod tests {
    //! `change` driven against the screens that Claude Code 2.1.332 drew in an isolated pane (2026-11-27, 100 columns, files under `tests/host_screens/claude/2.1.332/`), with no tmux and no waiting: a scripted pane answers
    //! `capture-pane` with the screen it is at and moves to the next screen when a key comes. The keys that were sent are asserted in order, because the order is what a host update can break (the picker may take another key, or
    //! draw another screen after it).
    use std::cell::Cell;
    use std::time::Instant;

    use super::super::pane::SCREEN_WAIT;
    use super::*;
    use crate::host_screens::screen as sample;

    /// A pane that is a list of screens and the moves between them: a key sent while the pane is at screen `from` moves it to screen `to` (a key with no move is taken and changes nothing). `sent` is the keys in order
    /// (a line typed with `-l` is written `-l <line>`); the waits pass on a clock of its own, so a wait that ends only by its limit costs nothing.
    struct Script {
        screens: Vec<String>,
        moves: Vec<(usize, &'static str, usize)>,
        at: Cell<usize>,
        sent: RefCell<Vec<String>>,
        spent: Cell<Duration>,
        /// `(screen, then)`: the screen is read once and is then drawn further.
        drawing: Vec<(usize, usize)>,
    }

    impl Script {
        fn new(screens: Vec<String>, moves: &[(usize, &'static str, usize)]) -> Script {
            Script {
                screens,
                moves: moves.to_vec(),
                at: Cell::new(0),
                sent: RefCell::new(Vec::new()),
                spent: Cell::new(Duration::ZERO),
                drawing: Vec::new(),
            }
        }

        fn drawing(mut self, further: &[(usize, usize)]) -> Script {
            self.drawing = further.to_vec();
            self
        }

        fn change(&self, model: Option<&str>, effort: Option<&str>) -> Result<Outcome, Stop> {
            let base = Instant::now();
            let tmux = |args: &[&str]| -> Result<Option<String>, crate::process::tmux::Unanswered> {
                Ok(match args {
                    ["capture-pane", "-p", "-J", "-t", "%7"] => {
                        let at = self.at.get();
                        if let Some((_, then)) = self.drawing.iter().find(|(from, _)| *from == at) {
                            self.at.set(*then);
                        }
                        Some(self.screens[at].clone())
                    }
                    ["display-message", "-p", "-t", "%7", "#{pane_width}x#{pane_height}"] => {
                        Some("31x19\n".to_string())
                    }
                    ["send-keys", "-t", "%7", "-l", "--", line] => Some(self.key(&format!("-l {line}"))),
                    ["send-keys", "-t", "%7", key] => Some(self.key(key)),
                    other => panic!("an unexpected tmux call: {other:?}"),
                })
            };
            let sleep = |wait: Duration| self.spent.set(self.spent.get() + wait);
            let now = || base + self.spent.get();
            change_with(
                &Io {
                    tmux: &tmux,
                    sleep: &sleep,
                    now: &now,
                },
                "%7",
                model,
                effort,
            )
        }

        fn key(&self, key: &str) -> String {
            self.sent.borrow_mut().push(key.to_string());
            if let Some((_, _, to)) = self
                .moves
                .iter()
                .find(|(from, each, _)| *from == self.at.get() && *each == key)
            {
                self.at.set(*to);
            }
            String::new()
        }

        fn sent(&self) -> Vec<String> {
            self.sent.borrow().clone()
        }
    }

    fn keys_of(list: &[&str]) -> Vec<String> {
        list.iter().map(|key| (*key).to_string()).collect()
    }

    fn closed_screen() -> String {
        sample("claude", "2.1.332", "banner-empty")
    }

    /// The picker with the cursor on Opus and the effort still medium: the screen after `Up` alone. It was not captured: it is the captured picker after `Up` and `Right` with the effort line of the first picker.
    fn opus_with_medium() -> String {
        sample("claude", "2.1.332", "model-picker-opus-high").replace("● High effort", "◐ Medium effort (default)")
    }

    /// The moves of a change of the model to Opus with the effort high, from Haiku with medium: the picker, `Up`, `Right`, `s`, the confirmation, `Enter`, the result.
    fn to_opus() -> Script {
        Script::new(
            vec![
                closed_screen(),
                sample("claude", "2.1.332", "model-picker"),
                opus_with_medium(),
                sample("claude", "2.1.332", "model-picker-opus-high"),
                sample("claude", "2.1.332", "model-switch-dialog"),
                sample("claude", "2.1.332", "model-result"),
            ],
            &[
                (0, "Enter", 1),
                (1, "Up", 2),
                (2, "Right", 3),
                (3, "s", 4),
                (4, "Enter", 5),
            ],
        )
    }

    #[test]
    fn a_change_of_the_model_sends_the_slash_command_then_up_right_s_and_enter_in_this_order_and_sends_no_escape() {
        let pane = to_opus();
        let outcome = pane.change(Some("Opus"), Some("high"));
        assert_eq!(
            outcome,
            Ok(Outcome::Set(
                "Set model to Opus 5.5 for this session only with high effort".to_string()
            ))
        );
        // The slash command is typed as text and sent with `Enter`; the picker takes one `Up` (Haiku to Opus) and one `Right` (medium to high); `s` chooses for this session only; the confirmation is answered with
        // `Enter`. The screen is closed at the end, so nothing closes it.
        assert_eq!(
            pane.sent(),
            keys_of(&["-l /model", "Enter", "Up", "Right", "s", "Enter"])
        );
    }

    /// The first `lines` lines of `screen`: what a read sees while the picker is being drawn.
    fn drawn_to(screen: &str, lines: usize) -> String {
        screen.lines().take(lines).collect::<Vec<_>>().join("\n")
    }

    /// `to_opus` with a picker that is half drawn when it is first read, and again when it is read after the cursor moved: the rows up to `cut` of them only, and no effort line.
    #[test]
    fn a_picker_is_read_only_when_it_is_drawn_to_its_last_line() {
        let title_at = |screen: &str| {
            screen
                .lines()
                .position(|line| line.trim() == "Select model")
                .expect("the title")
        };
        let whole = sample("claude", "2.1.332", "model-picker");
        let rows_at = title_at(&whole) + 3;
        // One row (not the wanted one), and every row without the effort line.
        for cut in [1, 5] {
            let half = drawn_to(&whole, rows_at + cut);
            let moved = opus_with_medium();
            let half_moved = drawn_to(&moved, rows_at + 5);
            let pane = Script::new(
                vec![
                    closed_screen(),
                    half,
                    whole.clone(),
                    half_moved,
                    moved,
                    sample("claude", "2.1.332", "model-picker-opus-high"),
                    sample("claude", "2.1.332", "model-switch-dialog"),
                    sample("claude", "2.1.332", "model-result"),
                ],
                &[
                    (0, "Enter", 1),
                    (2, "Up", 3),
                    (4, "Right", 5),
                    (5, "s", 6),
                    (6, "Enter", 7),
                ],
            )
            .drawing(&[(1, 2), (3, 4)]);
            let outcome = pane.change(Some("Opus"), Some("high"));
            assert_eq!(
                outcome,
                Ok(Outcome::Set(
                    "Set model to Opus 5.5 for this session only with high effort".to_string()
                )),
                "cut at {cut} rows"
            );
            assert_eq!(
                pane.sent(),
                keys_of(&["-l /model", "Enter", "Up", "Right", "s", "Enter"]),
                "cut at {cut} rows"
            );
        }
    }

    /// A picker whose last line is worded differently is taken after the limit; one that shows neither that line nor the effort is not.
    #[test]
    fn a_picker_without_the_line_of_the_keys_is_taken_after_the_limit_only_with_its_effort_line() {
        let reworded = |screen: String| screen.replace("this session only ·", "this time ·");
        let pane = Script::new(
            vec![
                closed_screen(),
                reworded(sample("claude", "2.1.332", "model-picker")),
                closed_screen(),
            ],
            &[(0, "Enter", 1), (1, "Escape", 2)],
        );
        assert_eq!(pane.change(Some("Haiku"), None), Ok(Outcome::Already));
        assert!(pane.spent.get() >= SCREEN_WAIT, "{:?}", pane.spent.get());

        let whole = sample("claude", "2.1.332", "model-picker");
        let title_at = whole
            .lines()
            .position(|line| line.trim() == "Select model")
            .expect("the title");
        let pane = Script::new(
            vec![closed_screen(), drawn_to(&whole, title_at + 8), closed_screen()],
            &[(0, "Enter", 1), (1, "Escape", 2)],
        );
        let stopped = pane
            .change(Some("Haiku"), Some("high"))
            .expect_err("half a picker was taken");
        assert!(
            stopped.reason.contains("画面は開いたが、読めない") && !stopped.unclosed,
            "{stopped:?}"
        );
        assert_eq!(pane.sent(), keys_of(&["-l /model", "Enter", "Escape"]));
    }

    #[test]
    fn a_change_of_the_effort_alone_sends_the_slash_command_then_left_and_s() {
        let pane = Script::new(
            vec![
                closed_screen(),
                sample("claude", "2.1.332", "effort-slider"),
                sample("claude", "2.1.332", "effort-slider-medium"),
                sample("claude", "2.1.332", "effort-result"),
            ],
            &[(0, "Enter", 1), (1, "Left", 2), (2, "s", 3)],
        );
        let outcome = pane.change(None, Some("medium"));
        assert!(
            matches!(&outcome, Ok(Outcome::Set(line)) if line.starts_with("Set effort level to medium (this session only)")),
            "{outcome:?}"
        );
        assert_eq!(pane.sent(), keys_of(&["-l /effort", "Enter", "Left", "s"]));
        // Failing: the effort the slider already shows is not chosen again; the slider is only closed, with `Escape`, which chooses and saves nothing.
        let same = Script::new(
            vec![closed_screen(), sample("claude", "2.1.332", "effort-slider")],
            &[(0, "Enter", 1), (1, "Escape", 0)],
        );
        assert_eq!(same.change(None, Some("high")), Ok(Outcome::Already));
        assert_eq!(same.sent(), keys_of(&["-l /effort", "Enter", "Escape"]));
    }

    #[test]
    fn a_picker_whose_title_changed_is_not_driven_and_no_key_goes_to_it() {
        // Failing: the screen after `/model` is the real picker with its title reworded, as a host update could do. The reading finds no picker, so no arrow and no `s` is sent. The line of the keys still says that the screen is open,
        // so `Escape` closes it.
        let renamed = sample("claude", "2.1.332", "model-picker").replace("Select model", "Choose a model");
        let pane = Script::new(vec![closed_screen(), renamed], &[(0, "Enter", 1), (1, "Escape", 0)]);
        let outcome = pane.change(Some("Opus"), Some("high"));
        assert!(outcome.is_err_and(|stop| !stop.unclosed));
        assert_eq!(pane.sent(), keys_of(&["-l /model", "Enter", "Escape"]));
        // The wait for the picker ended by its limit, on the clock of the script.
        assert!(pane.spent.get() >= SCREEN_WAIT);
    }

    #[test]
    fn a_picker_that_goes_away_after_a_key_gets_no_further_key_and_an_open_picker_at_the_end_is_closed_with_escape() {
        // Failing, 1: `Up` closes the picker (the screen is the closed one after it). Nothing more is sent to it: the next key would be typed into the input box.
        let gone = Script::new(
            vec![
                closed_screen(),
                sample("claude", "2.1.332", "model-picker"),
                closed_screen(),
            ],
            &[(0, "Enter", 1), (1, "Up", 2)],
        );
        assert!(gone.change(Some("Opus"), Some("high")).is_err());
        assert_eq!(gone.sent(), keys_of(&["-l /model", "Enter", "Up"]));
        // Failing, 2: `s` is taken but neither the confirmation nor the result comes, and the picker stays open. Whatever way the change ends, `Escape` closes it (it chooses and saves nothing).
        let stuck = Script::new(
            vec![
                closed_screen(),
                sample("claude", "2.1.332", "model-picker-opus-high"),
                closed_screen(),
            ],
            &[(0, "Enter", 1), (1, "Escape", 2)],
        );
        // The cursor and the effort already are the wanted ones: the picker of the first screen is the one with Opus and high.
        assert!(stuck.change(Some("Opus"), Some("high")).is_err());
        assert_eq!(stuck.sent(), keys_of(&["-l /model", "Enter", "s", "Escape"]));
    }

    #[test]
    fn a_key_that_got_no_answer_stops_the_change_without_saying_it_was_refused() {
        let unanswered = crate::process::tmux::Unanswered::Late { seconds: 10 };
        for (answer, expected) in [
            (Err(unanswered.clone()), unanswered.to_string()),
            (Ok(None), "send-keys".to_string()),
        ] {
            let tmux = |_: &[&str]| answer.clone();
            let io = Io {
                tmux: &tmux,
                sleep: &|_| {},
                now: &Instant::now,
            };
            let said = press(&io, "%7", "Enter").unwrap_err();
            assert!(said.contains(&expected), "{said}");
            assert_eq!(said.contains(&unanswered.to_string()), answer.is_err(), "{said}");
        }
    }

    // A pane of 31x19 (Claude Code 2.1.358): the picker that cannot be read is closed with `Escape` and the failure names the pane; a screen that stays open, or that is not told to be open or closed, is a failure with `unclosed`.
    #[test]
    fn a_screen_of_a_small_pane_is_closed_or_the_failure_says_that_it_is_not() {
        let before = || sample("claude", "2.1.358", "model-closed-31x19");
        // The title scrolled out (no picker is read), and the list scrolled with the wanted model not among the rows: both say the size, and `Escape` closes the screen.
        for picker in [
            sample("claude", "2.1.358", "model-picker-31x19-title-out"),
            sample("claude", "2.1.358", "model-picker-31x19"),
        ] {
            let pane = Script::new(vec![before(), picker, before()], &[(0, "Enter", 1), (1, "Escape", 2)]);
            let stopped = pane
                .change(Some("Haiku"), None)
                .expect_err("a picker that cannot be read");
            assert!(
                stopped.reason.contains("31x19") && stopped.reason.contains("resize-pane") && !stopped.unclosed,
                "{stopped:?}"
            );
            assert_eq!(pane.sent(), keys_of(&["-l /model", "Enter", "Escape"]));
        }
        // The narrow slider.
        let pane = Script::new(
            vec![before(), sample("claude", "2.1.358", "effort-slider-31x19"), before()],
            &[(0, "Enter", 1), (1, "Escape", 2)],
        );
        let stopped = pane
            .change(None, Some("high"))
            .expect_err("a slider that cannot be read");
        assert!(stopped.reason.contains("31x19") && !stopped.unclosed, "{stopped:?}");
        assert_eq!(pane.sent(), keys_of(&["-l /effort", "Enter", "Escape"]));
        // The screen does not close: the failure says that it is open.
        let pane = Script::new(
            vec![before(), sample("claude", "2.1.358", "model-picker-31x19-title-out")],
            &[(0, "Enter", 1)],
        );
        let stopped = pane.change(Some("Haiku"), None).expect_err("an open screen");
        assert!(
            stopped.unclosed && stopped.reason.contains("画面が開いたまま"),
            "{stopped:?}"
        );
        assert_eq!(
            pane.sent(),
            keys_of(&["-l /model", "Enter", "Escape", "Escape", "Escape"])
        );
        // A screen with neither an input box nor a part of the picker: no `Escape` is sent to it, and it is not counted as closed.
        let pane = Script::new(vec![before(), "● working on it\n".to_string()], &[(0, "Enter", 1)]);
        let stopped = pane.change(Some("Haiku"), None).expect_err("an unknown screen");
        assert!(
            stopped.unclosed && stopped.reason.contains("閉じたと確認できない"),
            "{stopped:?}"
        );
        assert_eq!(pane.sent(), keys_of(&["-l /model", "Enter"]));
    }

    // The confirmation does not always come after `s`, even in a conversation with history (measured, docs/decisions/restart.md), and the transcript may quote its title: `Enter` there would go into the input box.
    #[test]
    fn enter_goes_to_the_switch_dialog_only_while_it_is_open() {
        let dialog = sample("claude", "2.1.332", "model-switch-dialog");
        let result = sample("claude", "2.1.332", "model-result");
        let picker = sample("claude", "2.1.332", "model-picker-opus-high");
        let set = Ok(Outcome::Set(
            "Set model to Opus 5.5 for this session only with high effort".to_string(),
        ));
        // Failing: the screen is closed and shows the dialog above the input box.
        let quoted = Script::new(
            vec![closed_screen(), picker.clone(), format!("{dialog}\n{result}")],
            &[(0, "Enter", 1), (1, "s", 2)],
        );
        assert_eq!(quoted.change(Some("Opus"), Some("high")), set);
        assert_eq!(quoted.sent(), keys_of(&["-l /model", "Enter", "s"]));
        // Passing: the dialog is open.
        let open = Script::new(
            vec![closed_screen(), picker, dialog, result],
            &[(0, "Enter", 1), (1, "s", 2), (2, "Enter", 3)],
        );
        assert_eq!(open.change(Some("Opus"), Some("high")), set);
        assert_eq!(open.sent(), keys_of(&["-l /model", "Enter", "s", "Enter"]));
    }

    // Both can stand on a screen that is not closed, and the lower one is the open one: `Enter` in the picker saves the model as the user's default.
    #[test]
    fn enter_goes_to_the_switch_dialog_only_when_it_stands_below_the_picker() {
        let dialog = sample("claude", "2.1.332", "model-switch-dialog");
        let picker = sample("claude", "2.1.332", "model-picker-opus-high");
        // Failing: the picker is still drawn after `s`, below a transcript that quotes the title of the dialog; `Escape` closes it.
        let stays = Script::new(
            vec![
                closed_screen(),
                picker.clone(),
                format!("  Switch model?\n{picker}"),
                closed_screen(),
            ],
            &[(0, "Enter", 1), (1, "s", 2), (2, "Escape", 3)],
        );
        assert!(
            stays
                .change(Some("Opus"), Some("high"))
                .is_err_and(|stop| !stop.unclosed)
        );
        assert_eq!(stays.sent(), keys_of(&["-l /model", "Enter", "s", "Escape"]));
        // Passing: the dialog is open below a transcript that quotes a picker.
        let open = Script::new(
            vec![
                closed_screen(),
                picker.clone(),
                format!("{picker}\n{dialog}"),
                sample("claude", "2.1.332", "model-result"),
            ],
            &[(0, "Enter", 1), (1, "s", 2), (2, "Enter", 3)],
        );
        assert!(open.change(Some("Opus"), Some("high")).is_ok());
        assert_eq!(open.sent(), keys_of(&["-l /model", "Enter", "s", "Enter"]));
    }

    // A transcript above the input box that quotes the picker or the slider is no open screen: nothing is read from it and no key goes to it, neither an arrow nor `s` nor `Escape`.
    #[test]
    fn a_quoted_screen_above_the_input_box_gets_no_key() {
        let quoted = |name: &str| format!("{}\n{}", sample("claude", "2.1.332", name), closed_screen());
        for (model, effort, name, command) in [
            (Some("Opus"), None, "model-picker", "-l /model"),
            (None, Some("medium"), "effort-slider", "-l /effort"),
            // The values that the quoted screen shows as current: reading it would say that the session already runs on them.
            (Some("Haiku"), None, "model-picker", "-l /model"),
            (None, Some("high"), "effort-slider", "-l /effort"),
        ] {
            let pane = Script::new(vec![closed_screen(), quoted(name)], &[(0, "Enter", 1)]);
            assert!(pane.change(model, effort).is_err_and(|stop| !stop.unclosed), "{name}");
            assert_eq!(pane.sent(), keys_of(&[command, "Enter"]), "{name}");
        }
        // The picker goes away after the first arrow and leaves such a transcript: the second arrow is not sent.
        let pane = Script::new(
            vec![
                closed_screen(),
                sample("claude", "2.1.332", "model-picker"),
                quoted("model-picker"),
            ],
            &[(0, "Enter", 1), (1, "Up", 2)],
        );
        assert!(pane.change(Some("Sonnet"), None).is_err_and(|stop| !stop.unclosed));
        assert_eq!(pane.sent(), keys_of(&["-l /model", "Enter", "Up"]));
    }
}
