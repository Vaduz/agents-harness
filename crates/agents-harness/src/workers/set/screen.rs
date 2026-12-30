//! Reading the screens of Claude Code's `/model` picker and `/effort` slider, and the steps that move them to a wanted value. Pure: the caller reads the screen and sends the keys.
//! Measured with Claude Code 2.1.325 (2026-11-15, an isolated home): `/model` opens a picker (the models with numbers and the cursor `❯`, the effort under them, `←/→` to adjust the effort, `s` to use the choice for this session only);
//! `/effort` opens a slider (the levels in a row, `▲` over the chosen one, `←/→`, `s` for this session only). `/model <name>` and `/effort <level>` typed with the value are not used, because they
//! save the choice as the user's default (`~/.claude/settings.json`); a number key in the picker chooses and saves at once, so it is not used either.

use std::sync::LazyLock;

use regex::Regex;

use crate::launch::profile::EFFORTS;
use crate::watch::core::sessions::auto_restart::draft::input_box_end;

/// One model of the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelRow {
    pub number: u32,
    /// The name as the picker writes it, up to the first run of two spaces or the `✔` (`Sonnet`, `Sonnet 5.5`, `Default`; the `(recommended)` is left out).
    pub name: String,
    /// The cursor is on this row (`❯`).
    pub cursor: bool,
    /// The session runs on this model now (`✔`).
    pub current: bool,
}

/// The picker as it is on the screen now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    pub rows: Vec<ModelRow>,
    /// The effort it shows (`low` … `max`), None when no effort line is drawn.
    pub effort: Option<String>,
    /// The picker is drawn to its last line, the one that names the keys (`s to use this session only`). On a loaded machine a screen can be read while the rows or the effort line are still to come.
    pub complete: bool,
    /// The list is scrolled: rows above or below the shown ones are not drawn (`↑ 3 more`), so a model that is not among the rows may still be in the picker.
    pub scrolled: bool,
}

static ROW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(❯)?\s*(\d+)\.\s+(.+?)(?:\s+(✔))?(?:\s{2,}.*)?$").unwrap());
static EFFORT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*\S\s+(low|medium|high|xhigh|max) effort\b").unwrap());

static MORE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*[↑↓] \d+ more\b").unwrap());
/// The chosen level as a narrow pane draws the slider of `/effort` (`‹ medium ›`): the row of the five levels does not fit there.
static NARROW_LEVEL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"‹ (low|medium|high|xhigh|max) ›").unwrap());

/// What a screen says about the picker, the confirmation and the slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenState {
    /// One of them is on the screen, so a key typed now goes to it.
    Open,
    /// The input box is drawn under whatever the screen holds, so none of them is open.
    Closed,
    /// Neither is read: it is not counted as closed, and no key is sent to it.
    Unknown,
}

/// A line that begins a panel of the CLI that takes the place of the input box: its border (`▔▔▔…`) or a title.
fn begins_panel(line: &str) -> bool {
    let text = line.trim();
    text.starts_with("▔▔▔▔▔▔▔▔▔▔") || text == "Select model" || text == "Switch model?"
}

/// Whether the lines show a part that only the picker, the confirmation or the slider draws. A small pane does not show the whole of them: the title scrolls out at the top, or the CLI cuts the bottom (`↓`), so more
/// than one part is looked for (measured with Claude Code 2.1.358 in panes of 31 columns and 9 to 19 rows).
fn shows_part(lines: &[&str]) -> bool {
    let text = lines.join("\n");
    if lines
        .iter()
        .any(|line| matches!(line.trim(), "Select model" | "Switch model?") || NARROW_LEVEL_RE.is_match(line))
        || parse_slider(&text).is_some()
    {
        return true;
    }
    // The last lines, joined: a narrow pane makes the CLI break the line of the keys.
    let mut last: Vec<&str> = lines
        .iter()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(6)
        .copied()
        .collect();
    last.reverse();
    let joined = last
        .iter()
        .flat_map(|line| line.split_whitespace())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    joined.contains("use this session only")
        || joined.contains("←/→ to adjust")
        || (joined.contains("yes, switch to") && joined.contains("no, go back"))
}

/// The state of `screen` (a plain capture of the visible part of the pane). The input box wins over what is above it, so a transcript that quotes the picker is closed.
pub fn screen_state(screen: &str) -> ScreenState {
    let lines: Vec<&str> = screen.lines().collect();
    let box_end = input_box_end(&lines);
    if let Some(end) = box_end
        && !lines[end + 1..].iter().any(|line| begins_panel(line))
    {
        return ScreenState::Closed;
    }
    if shows_part(&lines[box_end.map_or(0, |end| end + 1)..]) {
        ScreenState::Open
    } else {
        ScreenState::Unknown
    }
}

/// The picker on `screen`, None when the screen is not the picker.
pub fn parse_picker(screen: &str) -> Option<Picker> {
    let lines: Vec<&str> = screen.lines().collect();
    let start = lines.iter().rposition(|line| line.trim() == "Select model")?;
    let mut rows = Vec::new();
    let mut effort = None;
    let mut below_rows = start + 1;
    let mut scrolled = false;
    for (at, line) in lines.iter().enumerate().skip(start + 1) {
        if let Some(found) = ROW_RE.captures(line) {
            below_rows = at + 1;
            rows.push(ModelRow {
                number: found[2].parse().ok()?,
                name: found[3].trim_end_matches(" (recommended)").to_string(),
                cursor: found.get(1).is_some(),
                current: found.get(4).is_some(),
            });
        } else if MORE_RE.is_match(line) {
            scrolled = true;
        } else if let Some(found) = EFFORT_RE.captures(line) {
            effort = Some(found[1].to_lowercase());
        }
    }
    // The line of the keys, joined: a narrow pane makes the CLI itself break it, and `-J` does not join what the CLI broke.
    let keys: Vec<&str> = lines[below_rows..]
        .iter()
        .flat_map(|line| line.split_whitespace())
        .collect();
    let complete = keys.join(" ").contains("this session only");
    (!rows.is_empty()).then_some(Picker {
        rows,
        effort,
        complete,
        scrolled,
    })
}

/// The level the slider of `/effort` has chosen, None when the screen is not the slider. The chosen level is the label under the `▲`.
pub fn parse_slider(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let labels_at = lines.iter().rposition(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.len() >= EFFORTS.len() && words[..EFFORTS.len()] == EFFORTS[..]
    })?;
    let marker = lines[..labels_at]
        .iter()
        .rev()
        .take(2)
        .find_map(|line| line.chars().position(|ch| ch == '▲'))?;
    let chars: Vec<char> = lines[labels_at].chars().collect();
    let mut found = None;
    let mut at = 0;
    while at < chars.len() {
        if chars[at].is_whitespace() {
            at += 1;
            continue;
        }
        let end = (at..chars.len())
            .find(|index| chars[*index].is_whitespace())
            .unwrap_or(chars.len());
        let word: String = chars[at..end].iter().collect();
        // The label under the marker, or the nearest one when the marker is between two.
        if EFFORTS.contains(&word.as_str()) && (at..end).contains(&marker) {
            found = Some(word);
        }
        at = end;
    }
    found
}

/// Whether the confirmation that a model change costs a re-read of the history is on the screen: its title, lower than any title of the picker (a picker that is still drawn below a transcript which quotes the title of the
/// confirmation is not the confirmation).
pub fn has_switch_dialog(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().collect();
    let last = |title: &str| lines.iter().rposition(|line| line.trim() == title);
    last("Switch model?").is_some_and(|dialog| last("Select model").is_none_or(|picker| picker < dialog))
}

/// The line that says the choice was taken for this session only (`Set model to Haiku 5.5 for this session only with medium effort`, `Set effort level to medium (this session only): …`), the last one on the screen.
pub fn session_only_line(screen: &str) -> Option<String> {
    screen
        .lines()
        .rev()
        .map(|line| {
            line.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '⎿')
                .trim()
        })
        .find(|line| {
            (line.starts_with("Set model to ") || line.starts_with("Set effort level to "))
                && (line.contains("for this session only") || line.contains("(this session only)"))
        })
        .map(str::to_string)
}

/// `session_only_line`, but only from the lines after the last `❯ <command>` that the CLI echoed for the command just typed (`/model`, `/effort`): the result line of an earlier choice stays on the screen, and
/// must not be taken for this one.
pub fn result_after(screen: &str, command: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let echoed = lines.iter().rposition(|line| {
        line.trim().trim_start_matches('❯').trim() == command && line.trim_start().starts_with('❯')
    })?;
    // The result is a block of lines: a narrow pane makes the CLI itself wrap it, with a hanging indent (`only): Comprehensive …` on the next line), and `-J` does not join what the CLI broke. The block runs to the next message,
    // the rule of the input box, or the footer; its lines are joined with one space.
    let block: Vec<&str> = lines[echoed + 1..]
        .iter()
        .take_while(|line| {
            let text = line.trim();
            !(text.starts_with('❯')
                || text.starts_with('⏵')
                || text.ends_with("· /effort")
                || text.chars().take_while(|ch| *ch == '─').count() >= 10)
        })
        .map(|line| {
            line.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '⎿')
                .trim()
        })
        .filter(|line| !line.is_empty())
        .collect();
    session_only_line(&block.join(" "))
}

/// Whether the line that `session_only_line` found names the model of the picker row (`Sonnet` is in `Set model to Sonnet 5.5 …`) or, for the slider, the effort.
pub fn line_names(line: &str, model: Option<&str>, effort: Option<&str>) -> bool {
    let lower = line.to_lowercase();
    let model_ok = model.is_none_or(|name| lower.starts_with("set model to") && lower.contains(&name.to_lowercase()));
    // The model line names the effort only when the effort changed with it (`… with medium effort`); a line of a model change that says nothing of the effort left the effort as it was, which is what was wanted when it
    // already was the wanted one (measured: `/model` to Opus with the effort `high` kept says `Set model to Opus 5.5 for this session only`).
    let effort_ok = effort.is_none_or(|level| {
        lower.contains(&format!("effort level to {level}"))
            || lower.contains(&format!("with {level} effort"))
            || (lower.starts_with("set model to") && !lower.contains(" effort"))
    });
    model_ok && effort_ok
}

/// The index of the row that `name` (case ignored) names: the row whose whole name it is, else the only row whose first word it is (`sonnet` for `Sonnet 5.5`, the picker of one shape writes the version, the other does not).
/// None when no row has it, or when several rows share the first word (nothing is guessed). The description column is not part of the name, so `Fable` is not the row `Default (recommended)  Fable 5.2`.
pub fn row_named(picker: &Picker, name: &str) -> Option<usize> {
    let whole = picker.rows.iter().position(|row| row.name.eq_ignore_ascii_case(name));
    if whole.is_some() {
        return whole;
    }
    let first_word = |row: &ModelRow| {
        row.name
            .split_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case(name))
    };
    let mut found = picker.rows.iter().enumerate().filter(|(_, row)| first_word(row));
    match (found.next(), found.next()) {
        (Some((at, _)), None) => Some(at),
        _ => None,
    }
}

/// Whether the cursor is on the row that `name` names.
pub fn cursor_on(picker: &Picker, name: &str) -> bool {
    row_named(picker, name).is_some_and(|at| picker.rows[at].cursor)
}

/// How many times to press `Down` (positive) or `Up` (negative) to bring the cursor from its row to the row that `name` names. None when no row (or no single row) has the name.
pub fn cursor_steps(picker: &Picker, name: &str) -> Option<i32> {
    let from = picker.rows.iter().position(|row| row.cursor)?;
    let to = row_named(picker, name)?;
    i32::try_from(to).ok()?.checked_sub(i32::try_from(from).ok()?)
}

/// How many times to press `Right` (positive) or `Left` (negative) to bring the effort from `from` to `to`. None when either is not a level.
pub fn effort_steps(from: &str, to: &str) -> Option<i32> {
    let at = |level: &str| {
        EFFORTS
            .iter()
            .position(|each| *each == level)
            .and_then(|index| i32::try_from(index).ok())
    };
    Some(at(to)? - at(from)?)
}

/// The keys for `steps` presses along one axis: `forward` for a positive number, `back` for a negative one, nothing for 0.
pub fn keys(steps: i32, forward: &str, back: &str) -> Vec<String> {
    let key = if steps >= 0 { forward } else { back };
    vec![key.to_string(); steps.unsigned_abs() as usize]
}

#[cfg(test)]
mod tests {
    //! The screens are the ones that Claude Code 2.1.325 drew in the measurement (2026-11-15), with the trailing blank rows removed.
    use std::sync::LazyLock;

    use super::*;
    use crate::host_screens::screen;
    use crate::workers::set::pane;

    static PICKER: LazyLock<String> = LazyLock::new(|| screen("claude", "2.1.325", "model-picker"));
    static SLIDER: LazyLock<String> = LazyLock::new(|| screen("claude", "2.1.325", "effort-slider"));

    #[test]
    fn the_picker_gives_its_rows_the_cursor_the_current_model_and_the_effort() {
        let picker = parse_picker(&PICKER).expect("a picker");
        assert_eq!(picker.rows.len(), 5);
        assert_eq!(
            picker.rows[1],
            ModelRow {
                number: 2,
                name: "Sonnet".into(),
                cursor: true,
                current: true
            }
        );
        assert_eq!(picker.rows[0].name, "Default");
        assert!(!picker.rows[0].cursor && !picker.rows[0].current);
        assert_eq!(picker.effort.as_deref(), Some("high"));
        // The effort labels the picker drew in the measurement.
        for (drawn, level) in [
            ("○ Low effort", "low"),
            ("◐ Medium effort (default)", "medium"),
            ("● High effort", "high"),
            ("◉ xHigh effort", "xhigh"),
            ("◈ Max effort", "max"),
        ] {
            let screen = PICKER.replace("● High effort", drawn);
            assert_eq!(parse_picker(&screen).unwrap().effort.as_deref(), Some(level), "{drawn}");
        }
        // Failing examples: a screen that is not the picker.
        assert_eq!(parse_picker(&SLIDER), None);
        assert_eq!(parse_picker("❯ \n"), None);
        assert_eq!(parse_picker("   Select model\n   no rows\n"), None);
    }

    // The picker of the production shape (Claude Code 2.1.325, 2026-11-15, a pane of 189 columns): the names carry the version, two spaces follow the number, the order differs, and a row without a number follows.
    static PRODUCTION: LazyLock<String> = LazyLock::new(|| screen("claude", "2.1.325", "model-picker-189"));

    #[test]
    fn the_picker_of_the_production_shape_is_read_row_by_row() {
        let picker = parse_picker(&PRODUCTION).expect("a picker");
        let names: Vec<&str> = picker.rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["Default", "Opus 5.5", "Fable 5.2", "Sonnet 5.5", "Haiku 5.5"]);
        assert_eq!(picker.rows[3].number, 4);
        assert!(picker.rows[3].cursor && picker.rows[3].current);
        assert_eq!(picker.rows.iter().filter(|row| row.cursor || row.current).count(), 1);
        assert_eq!(picker.effort.as_deref(), Some("high"));
        // (wanted, the row it names, the steps from the cursor on Sonnet). `Fable` is the row 3, not the Default row whose description says Fable 5.2; the row without a number and a model with no row name nothing.
        for (wanted, row, steps) in [
            ("sonnet", Some(3), Some(0)),
            ("Sonnet 5.5", Some(3), Some(0)),
            ("haiku", Some(4), Some(1)),
            ("opus", Some(1), Some(-2)),
            ("fable", Some(2), Some(-1)),
            ("default", Some(0), Some(-3)),
            ("models", None, None),
            ("more", None, None),
            ("5.2", None, None),
            ("gpt", None, None),
        ] {
            assert_eq!(row_named(&picker, wanted), row, "{wanted}");
            assert_eq!(cursor_steps(&picker, wanted), steps, "{wanted}");
        }
        assert!(cursor_on(&picker, "sonnet") && !cursor_on(&picker, "haiku") && !cursor_on(&picker, "models"));
        // Failing example: two rows that share the first word name nothing (nothing is guessed).
        let twice = PRODUCTION.replace("Haiku 5.5  ", "Opus 4.1   ");
        let twice = parse_picker(&twice).unwrap();
        assert_eq!(row_named(&twice, "opus"), None);
        assert_eq!(row_named(&twice, "Opus 4.1"), Some(4));
    }

    // A picker whose rows wrap (a pane of 39 columns) is not read as a picker, but it is not a closed screen: the title is on it. The closed screen (the input box) is the passing example.
    #[test]
    fn a_picker_that_cannot_be_read_is_not_a_closed_screen() {
        let wrapped = "  Select model\n  Switch between Claude models.\n    4. Sonnet              Sonnet 5.5\n                           ·\n                           Efficient\n  ❯ 5. Haiku ✔             Haiku 5.5\n  ○ Low effort ←/→ to adjust\n";
        assert!(!crate::workers::set::pane::closed(wrapped));
        assert_eq!(screen_state(wrapped), ScreenState::Open);
        assert_eq!(
            screen_state(&format!("❯ /model\n  ⎿  Kept model as Haiku 5.5\n{BOX}")),
            ScreenState::Closed
        );
    }

    /// The input box as Claude Code draws it under the transcript.
    const BOX: &str = "───────────────────────────────\n❯ \n───────────────────────────────\n  ⏵⏵ auto mode on\n";

    // The screens of Claude Code 2.1.358 in isolated panes of 31 columns (2026-12-29), and `model-picker-31x19-title-out`, the screen of the report of the defect, whose title scrolled out of the top of the pane.
    #[test]
    fn a_screen_of_a_small_pane_is_open_until_the_input_box_is_read() {
        // Open: the title out at the top with the line of the keys below, the title in with the line of the keys last, the bottom cut off (`↓`), the narrow slider, the confirmation, and a wide pane.
        let open = [
            screen("claude", "2.1.358", "model-picker-31x19-title-out"),
            screen("claude", "2.1.358", "model-picker-31x19"),
            screen("claude", "2.1.358", "model-picker-31x19-haiku"),
            screen("claude", "2.1.358", "model-picker-31x10"),
            screen("claude", "2.1.358", "effort-slider-31x19"),
            screen("claude", "2.1.358", "effort-slider-31x9"),
            screen("claude", "2.1.358", "model-switch-dialog-31x19"),
            screen("claude", "2.1.358", "model-picker-100"),
        ];
        for text in open {
            assert_eq!(screen_state(&text), ScreenState::Open, "{text}");
        }
        // Closed: the screens after `Escape`, also when the transcript above the input box quotes the picker.
        let closed = [
            screen("claude", "2.1.358", "model-closed-31x19"),
            screen("claude", "2.1.358", "effort-closed-31x19"),
            screen("claude", "2.1.358", "model-closed-31x10"),
        ];
        for after in closed {
            assert_eq!(screen_state(&after), ScreenState::Closed, "{after}");
            let quoting = format!("  Select model\n  s to use this session only\n{after}");
            assert_eq!(screen_state(&quoting), ScreenState::Closed, "{after}");
        }
        // Unknown: neither an input box nor a part of the screens. It is not counted as closed.
        for text in [
            "",
            "● working\n  … 12 files\n",
            "Do you want to proceed?\n❯ 1. Yes\n  esc to cancel\n",
        ] {
            assert_eq!(screen_state(text), ScreenState::Unknown, "{text:?}");
        }
        // Open: each part alone, as a pane that cuts the rest off shows it. Failing example of each: the same words quoted above the input box.
        for part in [
            "  s to use this session only\n  · enter to save · esc to\n  cancel\n",
            "  ◐ Medium effort (default)\n  ←/→ to adjust\n",
            "  ❯ 1. Yes, switch to Haiku\n       5.5\n    2. No, go back\n",
            "           ‹ medium ›\n",
            "  ────▲─────\n  low medium high xhigh max\n",
        ] {
            assert_eq!(screen_state(part), ScreenState::Open, "{part:?}");
            assert_eq!(screen_state(&format!("{part}{BOX}")), ScreenState::Closed, "{part:?}");
        }
        // Open: a panel below an input box (a transcript that quotes the box, then the picker that took the place of the real one).
        for panel in [
            "▔▔▔▔▔▔▔▔▔▔▔▔\n  ←/→ to adjust\n",
            "  Select model\n",
            "  Switch model?\n",
        ] {
            assert_eq!(screen_state(&format!("{BOX}{panel}")), ScreenState::Open, "{panel:?}");
        }
        // A list that is scrolled is told apart from a picker that has no such model; the picker of a wide pane is not scrolled.
        let small = parse_picker(&screen("claude", "2.1.358", "model-picker-31x19")).expect("the row that is shown");
        assert!(small.scrolled && small.rows.len() == 1);
        let wide = screen("claude", "2.1.358", "model-picker-100");
        assert!(!parse_picker(&wide).expect("a picker").scrolled);
        assert_eq!(
            parse_picker(&screen("claude", "2.1.358", "model-picker-31x19-title-out")),
            None
        );
    }

    #[test]
    fn the_slider_level_is_the_label_under_the_marker() {
        assert_eq!(parse_slider(&SLIDER).as_deref(), Some("high"));
        // The marker moves with the arrows: the column of each label.
        for (column, level) in [(60, "low"), (68, "medium"), (79, "high"), (88, "xhigh"), (100, "max")] {
            let marker = format!("{}▲", "─".repeat(column - 59));
            let screen = format!(
                "   Effort\n{}{}\n{}low     medium     high     xhigh      max      Tab to toggle\n",
                " ".repeat(59),
                marker,
                " ".repeat(59)
            );
            assert_eq!(parse_slider(&screen).as_deref(), Some(level), "{column}");
        }
        // Failing examples: the picker, and a slider whose marker is over no label.
        assert_eq!(parse_slider(&PICKER), None);
        let between = SLIDER.replace("────────────────────▲", "────────────────▲────");
        assert_eq!(parse_slider(&between), None);
    }

    #[test]
    fn the_confirmation_and_the_result_lines_are_told_apart() {
        let dialog = "   Switch model?\n   Your next response will be slower and use more tokens\n   ❯ 1. Yes, switch to Haiku 5.5\n     2. No, go back\n";
        assert!(has_switch_dialog(dialog));
        assert!(!has_switch_dialog(&PICKER));
        // The picker row `1. Yes, …` of the dialog is not a model row of the picker (there is no `Select model`).
        assert_eq!(parse_picker(dialog), None);
        let model = "  ⎿  Set model to Haiku 5.5 for this session only with medium effort\n                 ◐ medium · /effort\n";
        let slider = "  ⎿  Set effort level to medium (this session only): Balanced approach with standard implementation and testing\n";
        let saved = "  ⎿  Set model to Haiku 5.5 and saved as your default for new sessions\n";
        let line = session_only_line(model).expect("this session only");
        assert!(line_names(&line, Some("Haiku"), Some("medium")), "{line}");
        assert!(!line_names(&line, Some("Opus"), None), "{line}");
        assert!(!line_names(&line, Some("Haiku"), Some("low")), "{line}");
        // A model line that says nothing of the effort leaves it as it was.
        let plain = "Set model to Opus 5.5 for this session only";
        assert!(line_names(plain, Some("Opus"), Some("high")));
        assert!(!line_names(plain, Some("Sonnet"), None));
        // But a line that names another effort is a mismatch.
        assert!(!line_names(
            "Set model to Opus 5.5 for this session only with low effort",
            Some("Opus"),
            Some("high")
        ));
        let line = session_only_line(slider).expect("this session only");
        assert!(line_names(&line, None, Some("medium")), "{line}");
        assert!(!line_names(&line, None, Some("high")), "{line}");
        // The right-aligned indicator of the effort under the result (`◐ medium · /effort`, a real screen at 189 and 90 columns, Claude Code 2.1.325, 2026-11-15) is not part of the result.
        let wide = screen("claude", "2.1.325", "effort-result-wide");
        let line = result_after(&wide, "/effort").expect("a result above the indicator");
        assert!(
            line.ends_with("implementation and testing") && !line.contains("/effort"),
            "{line}"
        );
        assert!(line_names(&line, None, Some("medium")), "{line}");
        // The result wrapped by the CLI in a narrow pane (49 columns, Claude Code 2.1.325, 2026-11-15) is read as one line.
        let narrow = screen("claude", "2.1.325", "effort-result-narrow-49");
        let line = result_after(&narrow, "/effort").expect("a wrapped result");
        assert!(line_names(&line, None, Some("high")), "{line}");
        let narrow_model = screen("claude", "2.1.325", "model-result-narrow-49");
        let line = result_after(&narrow_model, "/model").expect("a wrapped model result");
        assert!(line_names(&line, Some("Haiku"), Some("low")), "{line}");
        // Failing example: the line after the block is not part of the result.
        assert_eq!(
            result_after(
                "❯ /effort\n  ⎿  Kept effort\n─────────────────────────────────────────────────\n  note: for this session only\n",
                "/effort"
            ),
            None
        );
        // The result of an earlier choice, above the command typed now, is not taken for this one.
        let both = format!("❯ /model\n{model}❯ /effort\n");
        assert_eq!(result_after(&both, "/effort"), None);
        assert!(result_after(&both, "/model").is_some());
        let both = format!("{both}{slider}");
        assert!(result_after(&both, "/effort").is_some_and(|line| line.contains("effort level to medium")));
        assert_eq!(result_after("no echo\n", "/effort"), None);
        // Failing example: the line that says the choice was saved is not taken as "this session only".
        assert_eq!(session_only_line(saved), None);
    }

    // The screens of Claude Code 2.1.332 (2026-11-27, isolated pane of 100 columns, `capture-pane -p -J`), in the order a change goes: the picker with the cursor on the current model (Haiku, medium effort), the picker after `Up` and `Right`,
    // the confirmation after `s`, and the result line. The picker of this version has no `(recommended)` row above the others and says `Your pick is the default for new sessions`; the slider has a cost line and `Ultracode` on the marker row.
    #[test]
    fn the_screens_of_claude_code_2_1_332_are_read_the_way_a_change_needs_and_a_changed_text_is_not() {
        let first = screen("claude", "2.1.332", "model-picker");
        let moved = screen("claude", "2.1.332", "model-picker-opus-high");
        let picker = parse_picker(&first).expect("a picker");
        let names: Vec<&str> = picker.rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["Default", "Sonnet", "Fable", "Opus", "Haiku"]);
        assert!(picker.rows[4].cursor && picker.rows[4].current);
        assert_eq!(picker.effort.as_deref(), Some("medium"));
        assert_eq!(cursor_steps(&picker, "opus"), Some(-1));
        let after = parse_picker(&moved).expect("a picker after Up and Right");
        assert!(cursor_on(&after, "opus") && after.rows[4].current && !after.rows[3].current);
        assert_eq!(after.effort.as_deref(), Some("high"));
        assert_eq!(effort_steps("medium", "high"), Some(1));
        // The confirmation is not a picker, and the picker is not the confirmation.
        let dialog = screen("claude", "2.1.332", "model-switch-dialog");
        assert!(has_switch_dialog(&dialog) && parse_picker(&dialog).is_none() && !pane::closed(&dialog));
        assert!(!has_switch_dialog(&moved));
        assert!(has_switch_dialog(&screen(
            "claude",
            "2.1.358",
            "model-switch-dialog-31x19"
        )));
        // The result of the change that was sent.
        let result = screen("claude", "2.1.332", "model-result");
        assert!(pane::closed(&result));
        let line = result_after(&result, "/model").expect("the result of /model");
        assert_eq!(line, "Set model to Opus 5.5 for this session only with high effort");
        assert!(line_names(&line, Some("Opus"), Some("high")) && !line_names(&line, Some("Haiku"), None));
        // The slider of `/effort` on high and, after `Left`, on medium; the result of `s` is wrapped by the CLI.
        assert_eq!(
            parse_slider(&screen("claude", "2.1.332", "effort-slider")).as_deref(),
            Some("high")
        );
        assert_eq!(
            parse_slider(&screen("claude", "2.1.332", "effort-slider-medium")).as_deref(),
            Some("medium")
        );
        let effort = screen("claude", "2.1.332", "effort-result");
        assert!(pane::closed(&effort));
        let line = result_after(&effort, "/effort").expect("the result of /effort");
        assert!(
            line.starts_with("Set effort level to medium (this session only): ")
                && line.ends_with("implementation and testing")
        );
        assert!(line_names(&line, None, Some("medium")) && !line_names(&line, None, Some("high")));
        // Failing: the picker without its title, the slider whose marker is over no label, and a result that says the choice was saved. These are the changes of a host update that make the reading give up.
        assert_eq!(parse_picker(&first.replace("Select model", "Choose a model")), None);
        assert_eq!(
            parse_slider(&screen("claude", "2.1.332", "effort-slider").replace('▲', "─")),
            None
        );
        assert_eq!(
            result_after(
                &result.replace("for this session only", "and saved as your default"),
                "/model"
            ),
            None
        );
    }

    #[test]
    fn the_steps_bring_the_cursor_and_the_effort_to_the_wanted_value() {
        let picker = parse_picker(&PICKER).unwrap();
        // (name, steps). The cursor is on Sonnet (row 2).
        for (name, steps) in [
            ("Haiku", Some(3)),
            ("haiku", Some(3)),
            ("Default", Some(-1)),
            ("Sonnet", Some(0)),
            ("Opus", Some(2)),
            ("gpt", None),
        ] {
            assert_eq!(cursor_steps(&picker, name), steps, "{name}");
        }
        for (from, to, steps) in [
            ("high", "medium", Some(-1)),
            ("low", "max", Some(4)),
            ("xhigh", "xhigh", Some(0)),
            ("high", "ultra", None),
        ] {
            assert_eq!(effort_steps(from, to), steps, "{from} {to}");
        }
        assert_eq!(keys(2, "Down", "Up"), ["Down", "Down"]);
        assert_eq!(keys(-1, "Down", "Up"), ["Up"]);
        assert!(keys(0, "Down", "Up").is_empty());
    }
}
