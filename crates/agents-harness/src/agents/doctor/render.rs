//! The output of doctor for people: the lines of an item, the lines under it, and the summary.

use crate::i18n::{features, language};
use crate::msg;
use crate::pyjson::{self, value::Json as J};

use super::color::paint;
use super::conditions::conds::{Condition, Outcome};
use super::items::{ITEMS, item_name};
use super::refs::Refs;
use super::row::{CELLS, FAIL, MISSING, NOT_CHECKED, Row, State, UNCHECKED, item_state};
use super::tree::{item_severity, max_depth};
use super::words::{cell_name, list, severity_word, state_mark};

/// The list of headings that follow the line of an item (all of them are listed to align the widths). The index is
/// `HEAD_*`.
fn detail_heads() -> [String; 8] {
    [
        msg!("doctor.head.next", "次にすること"),
        msg!("doctor.head.not_checked", "確認しない理由"),
        msg!("doctor.head.overview", "概要"),
        msg!("doctor.head.check", "ソース"),
        msg!("doctor.head.setup", "導入方法"),
        cell_name("configured"),
        cell_name("installed"),
        cell_name("invocation"),
    ]
}
const HEAD_NEXT: usize = 0;
const HEAD_NOT_CHECKED: usize = 1;
const HEAD_OVERVIEW: usize = 2;
const HEAD_CHECK: usize = 3;
const HEAD_SETUP: usize = 4;
/// The heading of the conditions of the first cell; the headings of the cells follow in the order of `CELLS`.
const HEAD_CELL: usize = 5;

/// The note at the end of a line, in brackets: the word of the state, and for `defect` and `partial` the cells that are not
/// `pass` grouped by value with the cell names (example: `defect: installed fail`), and for `disabled` and `skipped` the
/// reason on the same line (example: `disabled: [github] workflows = false`). An `implemented` row has no note (with
/// `-v`, the cells that are not checked are listed: `動作 —`).
fn state_note(row: &Row, verbose: bool) -> String {
    let state = item_state(row);
    let mut values = Vec::new();
    match state {
        State::Defect | State::Partial => values.extend([FAIL, MISSING]),
        _ => {}
    }
    if verbose && state != State::Skipped && state != State::Disabled {
        values.push(UNCHECKED);
    }
    let mut groups = Vec::new();
    for value in values {
        let names: Vec<String> = CELLS
            .iter()
            .filter(|cell| row.cell(cell) == value)
            .map(|cell| cell_name(cell))
            .collect();
        if !names.is_empty() {
            groups.push(format!("{} {}", list(&names), value.as_str()));
        }
    }
    let groups = groups.join(&msg!("doctor.group_separator", "、"));
    if matches!(state, State::Disabled | State::Skipped) {
        let reason = row.evidence.get("reason").filter(|r| r.truthy()).map(|reason| {
            reason
                .as_str()
                .map_or_else(|| pyjson::dump::dumps_with(reason, None, false), str::to_string)
        });
        return match reason {
            Some(reason) => format!("{}: {reason}", state.as_str()),
            None => state.as_str().to_string(),
        };
    }
    match state {
        State::Implemented => groups,
        State::Defect | State::Partial if !groups.is_empty() => format!("{}: {groups}", state.as_str()),
        _ if !groups.is_empty() => format!("{}: {groups}", state.as_str()),
        _ => state.as_str().to_string(),
    }
}

/// Display width on a terminal. Full-width characters (East Asian Width F or W) count as 2 columns. Only the fixed
/// words of the headings are counted, so the ranges of kana, CJK, and full-width forms are enough.
pub fn display_width(text: &str) -> usize {
    text.chars()
        .map(|ch| {
            let code = ch as u32;
            let wide = (0x1100..=0x115F).contains(&code)
                || (0x2E80..=0x303E).contains(&code)
                || (0x3041..=0x33FF).contains(&code)
                || (0x3400..=0x4DBF).contains(&code)
                || (0x4E00..=0x9FFF).contains(&code)
                || (0xA000..=0xA4CF).contains(&code)
                || (0xAC00..=0xD7A3).contains(&code)
                || (0xF900..=0xFAFF).contains(&code)
                || (0xFE30..=0xFE4F).contains(&code)
                || (0xFF00..=0xFF60).contains(&code)
                || (0xFFE0..=0xFFE6).contains(&code);
            if wide { 2 } else { 1 }
        })
        .sum()
}

/// The columns of the mark of a line and the space after it.
const MARK_WIDTH: usize = 2;
/// The columns a child is indented by, per level of the tree.
const INDENT: usize = 2;

/// The columns of the widest severity word in the display language. The words are padded to this width so that the id
/// column and the descriptions stay aligned.
fn severity_width() -> usize {
    (1..=4)
        .map(|level| display_width(&severity_word(level)))
        .max()
        .unwrap_or(1)
}

/// The columns before the id (the mark, the severity word, and the space after each), without the indent of the tree.
fn lead_width() -> usize {
    MARK_WIDTH + severity_width() + 1
}

fn id_width() -> usize {
    ITEMS.iter().map(|(id, _, _)| id.len()).max().unwrap_or(0)
}

fn head_width() -> usize {
    detail_heads().iter().map(|head| display_width(head)).max().unwrap_or(0)
}

/// One line under the line of an item: the index of its heading, the content, and for a condition the mark at its head
/// (the mark and the style that colors it).
struct Detail {
    head: usize,
    body: String,
    mark: Option<(&'static str, &'static str)>,
}

impl Detail {
    fn plain(head: usize, body: String) -> Detail {
        Detail { head, body, mark: None }
    }
}

/// A list of lines that follows the line of an item. An item out of the scope (`disabled`, `skipped`)
/// has none (its reason is in the brackets at the end of the line: `state_note()`). The others have the remediation (or, when there is none, why a cell is not checked), and unless
/// the item is `implemented`, the places of the overview, the check and the setup. With `-v`, an item that has conditions
/// lists them under the heading of each cell (one line each, with the mark of the result and, for a condition that is not
/// `pass`, the reason), which also shows why a cell is not checked; every other item lists the reasons for the cells that
/// are not checked.
fn details(row: &Row, refs: &Refs, state: State, verbose: bool) -> Vec<Detail> {
    if matches!(state, State::Disabled | State::Skipped) {
        return Vec::new();
    }
    let with_conditions = verbose && !row.conditions.is_empty();
    let mut out = Vec::new();
    // A remediation of several lines gets one line each under the same heading.
    out.extend(
        row.remediation
            .lines()
            .map(|line| Detail::plain(HEAD_NEXT, line.to_string())),
    );
    let reasons = row.evidence.get(NOT_CHECKED);
    if (verbose || (row.remediation.is_empty() && state != State::Implemented))
        && !with_conditions
        && let Some(J::Object(reasons)) = reasons
    {
        for (cell, why) in reasons {
            let name = cell_name(cell);
            let why = why
                .as_str()
                .map_or_else(|| pyjson::dump::dumps_with(why, None, false), str::to_string);
            out.push(Detail::plain(HEAD_NOT_CHECKED, format!("{name}: {why}")));
        }
    }
    if with_conditions {
        for (index, cell) in CELLS.iter().enumerate() {
            let own: Vec<&Condition> = row.conditions.iter().filter(|c| c.cell == *cell).collect();
            for condition in &own {
                out.push(Detail {
                    head: HEAD_CELL + index,
                    body: condition.line(),
                    mark: Some(condition.outcome.mark()),
                });
            }
            // A cell with no condition that is not checked keeps its reason (from evidence) in the same place.
            if own.is_empty()
                && row.cell(cell) == UNCHECKED
                && let Some(why) = reasons.and_then(|r| r.get(cell))
            {
                let why = why
                    .as_str()
                    .map_or_else(|| pyjson::dump::dumps_with(why, None, false), str::to_string);
                out.push(Detail {
                    head: HEAD_CELL + index,
                    body: why,
                    mark: Some(Outcome::NotChecked.mark()),
                });
            }
        }
    }
    if state == State::Implemented {
        return out;
    }
    for (id, name, at) in &refs.overview {
        let name = features::name(language::current(), id, name);
        out.push(Detail::plain(HEAD_OVERVIEW, format!("{at}  {name}")));
    }
    if let Some((function, at)) = &refs.check {
        out.push(Detail::plain(HEAD_CHECK, format!("{at}  {function}")));
    }
    if let Some(setup) = &refs.setup {
        out.push(Detail::plain(HEAD_SETUP, setup.clone()));
    }
    out
}

/// The lines for one item in the output for people. `depth` is the indent level to show (it is the level in the tree minus
/// the ancestors that are not shown).
pub fn row_lines(row: &Row, refs: &Refs, color: bool, verbose: bool, depth: usize) -> Vec<String> {
    let state = item_state(row);
    // The mark goes to the left of the id and the severity word to the right of the mark (`-` for an id that is not in
    // `TREE`), and a child is indented by 2 columns per level together with them. The word is padded to the widest word.
    // Only the mark is colored. The id column is widened by the deepest indent so that the descriptions stay aligned.
    let severity = item_severity(&row.id).map_or_else(|| "-".to_string(), severity_word);
    let head = format!(
        "{}{} {}{} {:<width$}  {}",
        " ".repeat(INDENT * depth),
        paint(state_mark(state), state.as_str(), color),
        severity,
        " ".repeat(severity_width() - display_width(&severity)),
        row.id,
        item_name(&row.id),
        width = id_width() + INDENT * (max_depth() - depth)
    );
    let note = state_note(row, verbose);
    let mut out = vec![if note.is_empty() {
        head
    } else {
        format!("{head}  {}", paint(&format!("[{note}]"), state.as_str(), color))
    }];
    let indent = " ".repeat(lead_width() + INDENT * depth);
    let heads = detail_heads();
    let width = head_width();
    let mut previous = None;
    for detail in details(row, refs, state, verbose) {
        let shown = if previous == Some(detail.head) {
            ""
        } else {
            heads[detail.head].as_str()
        };
        let body = match detail.mark {
            Some((mark, style)) => format!("{} {}", paint(mark, style, color), detail.body),
            None => detail.body,
        };
        out.push(format!(
            "{indent}{}{}  {body}",
            paint(shown, "dim", color),
            " ".repeat(width - display_width(shown))
        ));
        previous = Some(detail.head);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::conds::Conds;
    use crate::agents::doctor::fixtures::{PROBE_CONFIGURED, PROBE_DECLS, PROBE_INSTALLED, PROBE_INVOCATION, row_in};
    use crate::agents::doctor::row::PASS;
    use crate::agents::doctor::row::STATES;
    use crate::agents::doctor::tree::item_depth;
    use crate::here;

    /// The columns before the description of the first line of an item.
    fn description_column(row: &Row) -> usize {
        let lines = row_lines(row, &Refs::default(), false, false, item_depth(&row.id));
        let name = item_name(&row.id);
        display_width(&lines[0][..lines[0].find(&name).expect("the description is in the line")])
    }

    fn line_of(row: &Row) -> String {
        row_lines(row, &Refs::default(), false, false, item_depth(&row.id))[0].clone()
    }

    // Passing example: the state is shown by a mark placed to the left of the id and indented together with it (C04-claude
    // is a root, and C05 is one level under it), and an implemented row has no brackets and no state word. Failing example it
    // rules out: the word of the state in a fixed column at the left edge, where the indent of the tree comes after the column.
    #[test]
    fn row_shows_the_state_by_a_mark_left_of_the_id_and_indents_it_with_the_id() {
        let root = line_of(&row_in("C04-claude", State::Implemented));
        let child = line_of(&row_in("C05", State::Implemented));
        assert!(root.starts_with("✓ 必須 C04-claude  "), "{root}");
        assert!(child.starts_with("  ✓ 必須 C05  "), "{child}");
        for line in [&root, &child] {
            assert!(!line.contains("implemented") && !line.contains('['), "{line}");
        }
    }

    // The mark of each of the 6 states and the English word of the state at the end of the line (the cells that are not pass
    // are named after it, and the reason of a disabled or skipped row). The marks of implemented and defect are the same as `harness check`; partial is the `?` of init;
    // skipped is the `—` of the stage `harness check` did not start. A failing example: a state without its word.
    #[test]
    fn marks_and_words_tell_the_six_states_apart() {
        let marks = STATES.map(state_mark);
        assert_eq!(marks, ["✓", "✗", "?", "○", "⊘", "—"]);
        let cases = [
            (State::Defect, "  ✗ 必須 C05  ", "[defect: 設定・実体・動作 fail]"),
            (State::Partial, "  ? 必須 C05  ", "[partial: 実体 missing]"),
            (State::Missing, "  ○ 必須 C05  ", "[missing]"),
            (State::Disabled, "  ⊘ 必須 C05  ", "[disabled: 設定で無効]"),
            (State::Skipped, "  — 必須 C05  ", "[skipped: 対象外]"),
        ];
        for (state, head, tail) in cases {
            let line = line_of(&row_in("C05", state));
            assert!(line.starts_with(head), "{line}");
            assert!(line.ends_with(tail), "{line}");
        }
    }

    // A row with conditions shows them only with `-v`, under the heading of each cell with the mark of the result (a condition
    // that is not `pass` carries its reason), and the reason for a cell that is not checked is shown there instead of under
    // "確認しない理由". Without `-v` the lines are the same as for the row without conditions. Failing examples: conditions
    // shown without `-v`; the reason shown twice with `-v`. Passing example: a row without conditions keeps the line of
    // "確認しない理由" with `-v`.
    #[test]
    fn conditions_show_only_with_v_and_carry_the_reason_of_a_cell_that_is_not_checked() {
        let mut conds = Conds::new(PROBE_DECLS);
        conds.check(&PROBE_CONFIGURED, "満たす", true);
        conds.check(&PROBE_CONFIGURED, "満たさない", false);
        conds.check(&PROBE_INSTALLED, "", true);
        conds.put_exc(&PROBE_INVOCATION, "", "unreachable", "");
        let mut evidence = J::obj();
        evidence.entry(NOT_CHECKED).set("invocation", "理由X");
        let with = Row::new("C05", here!("probe"))
            .judged(conds)
            .evidence(evidence.clone())
            .remediation("直す");
        let mut without = with.clone();
        without.conditions.clear();
        let lines = |row: &Row, verbose: bool| row_lines(row, &Refs::default(), false, verbose, 1).join("\n");
        assert_eq!(lines(&with, false), lines(&without, false));
        assert!(!lines(&with, false).contains("満たす条件"));
        let verbose = lines(&with, true);
        assert!(verbose.contains("✓ 満たす条件"), "{verbose}");
        assert!(verbose.contains("✗ 満たさない条件"), "{verbose}");
        assert!(verbose.contains("✓ 実体の条件"), "{verbose}");
        assert!(verbose.contains("— 確認しない条件: 理由X"), "{verbose}");
        assert_eq!(verbose.matches("理由X").count(), 1, "{verbose}");
        assert!(!verbose.contains("確認しない理由"), "{verbose}");
        let old = lines(&without, true);
        assert!(old.contains("確認しない理由") && old.contains("動作: 理由X"), "{old}");
    }

    // `-v` lists the cells that are not checked on the line (`動作 —`), also for an implemented row; without `-v` they are not
    // listed. A failing example: the cells listed without `-v`.
    #[test]
    fn verbose_lists_the_cells_that_are_not_checked() {
        let row = Row::new("C05", here!("probe")).cells(PASS, PASS, UNCHECKED);
        let plain = row_lines(&row, &Refs::default(), false, false, 1)[0].clone();
        let verbose = row_lines(&row, &Refs::default(), false, true, 1)[0].clone();
        assert!(!plain.contains('['), "{plain}");
        assert!(verbose.ends_with("[動作 —]"), "{verbose}");
    }

    // A skipped or a disabled row has the reason in the brackets at the end of its line and no line under it, and the other
    // rows have the next step under them; an implemented row shows no places. A failing example: a skipped row with a
    // line of its own for the reason (the pair of the one-line form).
    #[test]
    fn out_of_scope_rows_show_the_reason_on_their_line_and_the_others_the_next_step() {
        for state in [State::Skipped, State::Disabled] {
            let row = row_in("C16", state);
            for verbose in [false, true] {
                let lines = row_lines(&row, &Refs::default(), false, verbose, 1);
                assert_eq!(lines.len(), 1, "{lines:?}");
                let reason = if state == State::Skipped {
                    "対象外"
                } else {
                    "設定で無効"
                };
                assert!(
                    lines[0].ends_with(&format!("[{}: {reason}]", state.as_str())),
                    "{}",
                    lines[0]
                );
            }
        }
        let partial = row_in("C05", State::Partial).remediation("入れる");
        let lines = row_lines(&partial, &Refs::default(), false, false, 1);
        assert!(lines[1].trim_start().starts_with("次にすること"), "{}", lines[1]);
        let implemented = row_in("C05", State::Implemented);
        assert_eq!(row_lines(&implemented, &Refs::default(), false, false, 1).len(), 1);
    }

    // The descriptions start in the same column whatever the depth, and the headings under a line start in the column of
    // the id (one level deeper for a child). A failing example: a line indented only in front of the mark, so that the
    // description of a child comes out of line.
    #[test]
    fn descriptions_align_and_headings_start_in_the_column_of_the_id() {
        assert_eq!(
            description_column(&row_in("C04-claude", State::Implemented)),
            description_column(&row_in("C05", State::Implemented))
        );
        assert_eq!(
            description_column(&row_in("C04-claude", State::Skipped)),
            description_column(&row_in("C05", State::Partial))
        );
        let detailed = |id: &str| {
            let row = row_in(id, State::Partial).remediation("次にこうする");
            row_lines(&row, &Refs::default(), false, false, item_depth(id))
        };
        let root = detailed("C04-claude");
        let child = detailed("C05");
        assert!(root[1].starts_with("       次にすること"), "{}", root[1]);
        assert!(!root[1].starts_with("        "), "{}", root[1]);
        assert!(child[1].starts_with("         次にすること"), "{}", child[1]);
        assert!(!child[1].starts_with("          "), "{}", child[1]);
    }

    // A child whose parent is not shown stands at the place of the parent (the indent counts only the ancestors that are
    // shown). A failing example: the indent of the tree for a child under a hidden parent.
    #[test]
    fn a_child_under_a_hidden_parent_stands_at_the_place_of_the_parent() {
        let child = row_in("C16", State::Missing);
        let line = |depth| row_lines(&child, &Refs::default(), false, false, depth)[0].clone();
        assert!(line(0).starts_with("○ 高   C16"), "{}", line(0));
        assert!(line(1).starts_with("  ○ 高   C16"), "{}", line(1));
        assert_eq!(
            description_column(&child),
            display_width(&line(1)[..line(1).find("使っていない").unwrap_or(0)])
        );
    }

    // The severity is the word for the level of `TREE` (required, high, medium, low), placed to the right of the mark,
    // padded to the widest word and indented together with the mark; an id that is not in `TREE` shows `-`. A failing
    // example: the number of the level on the line, no severity on the line, or a word placed after the id.
    #[test]
    fn row_shows_the_severity_word_to_the_right_of_the_mark_and_indents_it_with_the_mark() {
        let line = |id: &str, state| line_of(&row_in(id, state));
        assert!(
            line("C04-claude", State::Implemented).starts_with("✓ 必須 C04-claude  "),
            "{}",
            line("C04-claude", State::Implemented)
        );
        assert!(
            line("C30", State::Implemented).starts_with("  ✓ 低   C30  "),
            "{}",
            line("C30", State::Implemented)
        );
        assert!(
            line("C16", State::Skipped).starts_with("  — 高   C16  "),
            "{}",
            line("C16", State::Skipped)
        );
        assert!(
            line("T09", State::Implemented).starts_with("    ✓ 中   T09  "),
            "{}",
            line("T09", State::Implemented)
        );
        assert!(
            line("ZZ-probe", State::Partial).starts_with("? -    ZZ-probe  "),
            "{}",
            line("ZZ-probe", State::Partial)
        );
        for (id, word) in [
            ("C04-claude", "必須"),
            ("C05", "必須"),
            ("C07", "高"),
            ("C30", "低"),
            ("T10", "中"),
        ] {
            assert_eq!(item_severity(id).map(severity_word).as_deref(), Some(word), "{id}");
            let shown = line(id, State::Implemented);
            let after_mark = &shown[shown.find('✓').expect("the mark is in the line") + '✓'.len_utf8()..];
            assert!(after_mark.starts_with(&format!(" {word}")), "{shown}");
            let between = &after_mark[..after_mark.find(id).expect("the id is in the line")];
            assert!(
                !between.contains(|c: char| c.is_ascii_digit()),
                "the severity number appeared in the line: {shown}"
            );
        }
    }

    // The color of a mark is the color the name of the state had, and no escape sequence appears without color.
    #[test]
    fn mark_takes_the_color_of_the_state() {
        let defect = row_in("C05", State::Defect);
        let plain = row_lines(&defect, &Refs::default(), false, false, 1);
        assert!(!plain[0].contains('\u{1b}'), "{}", plain[0]);
        let painted = row_lines(&defect, &Refs::default(), true, false, 1);
        assert!(
            painted[0].starts_with("  \u{1b}[1;31m✗\u{1b}[0m 必須 C05"),
            "{}",
            painted[0]
        );
        let skipped_row = row_lines(&row_in("C05", State::Skipped), &Refs::default(), true, false, 1);
        assert!(
            skipped_row[0].starts_with("  \u{1b}[2m—\u{1b}[0m 必須 C05"),
            "{}",
            skipped_row[0]
        );
    }
}
