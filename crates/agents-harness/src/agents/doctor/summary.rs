//! The summary of doctor for people: the counts of items and cells, the legends, and the lines about the run.

use crate::{config, msg};

use super::color::paint;
use super::h;
use super::row::STATES;
use super::row::{FAIL, MISSING, PASS, Row, Scope, State, UNCHECKED, Verdict, item_state};
use super::words::{list, severity_word, state_mark};

/// The order the values of the cells are counted in.
const CELL_ORDER: [Verdict; 4] = [PASS, FAIL, MISSING, UNCHECKED];

/// How many items are in each state (in the order of `STATES`) and how many cells have each value (in the order of
/// `CELL_ORDER`; only the items in the scope are counted).
struct Tally {
    items: [usize; 6],
    cells: [usize; 4],
}

impl Tally {
    fn of(rows: &[Row]) -> Tally {
        let mut tally = Tally {
            items: [0; 6],
            cells: [0; 4],
        };
        for row in rows {
            let state = item_state(row);
            let index = STATES.iter().position(|s| *s == state).unwrap_or(0);
            tally.items[index] += 1;
            if row.scope == Scope::Active {
                for value in row.values() {
                    tally.cells[CELL_ORDER.iter().position(|v| *v == value).unwrap_or(0)] += 1;
                }
            }
        }
        tally
    }

    fn skipped(&self) -> usize {
        self.items[STATES.iter().position(|s| *s == State::Skipped).unwrap_or(0)]
    }

    /// The counts of the states, each with the mark of the rows (a state with no item is dimmed).
    fn items_text(&self, color: bool) -> String {
        let parts: Vec<String> = STATES
            .iter()
            .zip(self.items.iter())
            .map(|(state, n)| {
                paint(
                    &format!("{} {} {n}", state_mark(*state), state.as_str()),
                    if *n > 0 { state.as_str() } else { "dim" },
                    color,
                )
            })
            .collect();
        list(&parts)
    }

    /// The counts of the values of the cells, in words (a value with no cell is dimmed).
    fn cells_text(&self, color: bool) -> String {
        let parts: Vec<String> = CELL_ORDER
            .iter()
            .zip(self.cells.iter())
            .map(|(value, n)| {
                paint(
                    &match value {
                        Verdict::Unchecked => format!("{} {n}", msg!("doctor.value.unchecked", "確認なし")),
                        other => format!("{} {n}", other.as_str()),
                    },
                    if *n > 0 { value.as_str() } else { "dim" },
                    color,
                )
            })
            .collect();
        list(&parts)
    }
}

/// The summary. One line each for items and cells. The line of items counts every state in the order implemented, defect,
/// partial, missing, disabled, skipped, and carries the same marks as the rows, which makes that line the legend of the
/// marks; the line right after it is the legend of the severity words. Without `-v`, a line says that the `skipped` items
/// are not shown.
pub fn summary_lines(rows: &[Row], seconds: f64, color: bool, verbose: bool) -> Vec<String> {
    let tally = Tally::of(rows);
    let mut out = vec![
        String::new(),
        msg!(
            "doctor.summary_items",
            "項目 {count} 件: {tally}（行ごとの記号。{seconds} 秒）",
            count = rows.len(),
            tally = tally.items_text(color),
            seconds = format!("{seconds:.1}")
        ),
    ];
    if !verbose && tally.skipped() > 0 {
        out.push(msg!(
            "doctor.summary_skipped",
            "skipped の {count} 項目は出力していない（-v で理由と一緒に出力する）",
            count = tally.skipped()
        ));
    }
    out.push(msg!(
        "doctor.summary_severity",
        "重要度は {required}・{high}・{medium}・{low}の 4 段階（{required}は、欠けると事故を止められない項目と、ほかの項目の前提になる項目）",
        required = severity_word(1),
        high = severity_word(2),
        medium = severity_word(3),
        low = severity_word(4)
    ));
    out.extend(with_ai_lines(rows));
    out.push(msg!(
        "doctor.summary_cells",
        "観点ごとの結果 {count} 件: {tally}（対象の項目の設定・実体・動作）",
        count = tally.cells.iter().sum::<usize>(),
        tally = tally.cells_text(color)
    ));
    out.extend(failing_lines(rows, color));
    out.extend(run_lines(color));
    out
}

/// The lines about `--with-ai`: the items only it runs, when it was not given (the flag would otherwise be found only in
/// `-h`), and the count of launches, when it was given (the quota is spent per launch).
fn with_ai_lines(rows: &[Row]) -> Vec<String> {
    let mut out = Vec::new();
    let flagged: Vec<&str> = rows
        .iter()
        .filter(|row| row.scope == Scope::Skipped && row.evidence.get("needsFlag").is_some())
        .map(|row| row.id.as_str())
        .collect();
    if !flagged.is_empty() {
        out.push(msg!(
            "doctor.summary_with_ai",
            "{flag} で実行できる項目 {count}: {ids}（ホストのエージェントを起動し、AI を呼ぶ）",
            flag = h::host::with_ai::FLAG,
            count = flagged.len(),
            ids = list(&flagged)
        ));
    }
    if h::host::with_ai::mode().on() {
        out.push(msg!(
            "doctor.summary_launches",
            "ホストのエージェントを {count} 回起動した（AI を呼び、利用枠を消費する）",
            count = h::host::with_ai::launches()
        ));
    }
    out
}

/// The ids of the `defect` items and of the `partial` items, one line each (none for a state with no item).
fn failing_lines(rows: &[Row], color: bool) -> Vec<String> {
    let ids_of = |wanted: State| -> Vec<&str> {
        rows.iter()
            .filter(|row| item_state(row) == wanted)
            .map(|row| row.id.as_str())
            .collect()
    };
    let mut out = Vec::new();
    for state in [State::Defect, State::Partial] {
        let ids = ids_of(state);
        if !ids.is_empty() {
            let text = if state == State::Defect {
                msg!(
                    "doctor.summary_defect",
                    "defect の項目 {count}: {ids}",
                    count = ids.len(),
                    ids = list(&ids)
                )
            } else {
                msg!(
                    "doctor.summary_partial",
                    "partial の項目 {count}: {ids}",
                    count = ids.len(),
                    ids = list(&ids)
                )
            };
            out.push(paint(&text, state.as_str(), color));
        }
    }
    out
}

/// The last lines: the display language and where it came from, and which executable it ran with.
fn run_lines(color: bool) -> Vec<String> {
    let mut out = Vec::new();
    // The display language and where it came from, and the language of the settings (the same as the evidence of C33;
    // it lets the reason a display changed be traced. →
    // docs/decisions/i18n.md#表示の言語は環境変数設定既定の順で実行ごとに-1-回決める).
    if let Some(line) = language_line() {
        out.push(paint(&line, "dim", color));
    }
    // Which executable it ran with (output that comes from the implementation).
    let exe = std::env::current_exe().map_or_default(|p| p.display().to_string());
    out.push(paint(&format!("harness: {exe}"), "dim", color));
    out
}

/// The language line of the summary (example: "Language: display en (from LC_ALL), setting ja"). It is not printed
/// before the language is decided (unit tests).
fn language_line() -> Option<String> {
    use crate::i18n::{self, language::Source};
    let decision = i18n::language::decided()?;
    let from = match decision.source {
        Source::Config => msg!("doctor.language_from_config", "設定から"),
        Source::Default => msg!("doctor.language_from_default", "既定"),
        other => msg!("doctor.language_from_env", "{name} から", name = other.name()),
    };
    let repository = match config::section::written_value("language", "repository") {
        Some(value) => value.as_str().map_or_else(|| value.to_string(), str::to_string),
        None => msg!(
            "doctor.language_unwritten",
            "書かれていない（既定は {default}）",
            default = i18n::language::default_lang().code()
        ),
    };
    let mut line = msg!(
        "doctor.language",
        "言語: 表示 {display}（{from}）・設定 {repository}",
        display = decision.lang.code(),
        from = from,
        repository = repository
    );
    if let Some(value) = &decision.ignored {
        line.push_str(&msg!(
            "doctor.language_ignored",
            "・{env}={value} は言語を示さないので使っていない",
            env = i18n::language::ENV,
            value = value
        ));
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::fixtures::{row_in, row_of};
    use crate::agents::doctor::tree::TREE;

    // The line of items in the summary counts the 6 states with the same marks before its values and doubles as the legend;
    // the line of cells keeps the words (pass, fail, missing and `確認なし` for the cells that are not checked) and counts only the
    // items in the scope. A failing example: marks on the line of cells, or no mark on the line of items.
    #[test]
    fn summary_line_of_items_is_the_legend_of_the_marks() {
        let rows = [
            row_in("C04-claude", State::Implemented),
            row_in("C05", State::Defect),
            row_in("C06", State::Partial),
            row_in("C07", State::Missing),
            row_in("C08", State::Disabled),
            row_in("C09", State::Skipped),
        ];
        let lines = summary_lines(&rows, 0.5, false, true);
        assert!(
            lines[1].starts_with(
                "項目 6 件: ✓ implemented 1・✗ defect 1・? partial 1・○ missing 1・⊘ disabled 1・— skipped 1（行ごとの記号。0.5 秒）"
            ),
            "{}",
            lines[1]
        );
        assert_eq!(
            lines[2],
            "重要度は 必須・高・中・低の 4 段階（必須は、欠けると事故を止められない項目と、ほかの項目の前提になる項目）"
        );
        assert!(
            lines[3].starts_with("観点ごとの結果 12 件: pass 5・fail 3・missing 4・確認なし 0（"),
            "{}",
            lines[3]
        );
        assert!(!lines[3].contains('✓') && !lines[3].contains('?'), "{}", lines[3]);
        assert!(
            lines.iter().any(|line| line.starts_with("defect の項目 1: C05")),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|line| line.starts_with("partial の項目 1: C06")),
            "{lines:?}"
        );
    }

    // Without `-v`, the summary says how many `skipped` items are not shown; with `-v` it does not. A failing example: the
    // line without `-v` that does not name the count.
    #[test]
    fn summary_says_how_many_skipped_items_are_hidden_without_verbose() {
        let rows = [row_in("C05", State::Implemented), row_in("C16", State::Skipped)];
        let hidden = summary_lines(&rows, 0.5, false, false);
        assert!(
            hidden
                .iter()
                .any(|line| line == "skipped の 1 項目は出力していない（-v で理由と一緒に出力する）"),
            "{hidden:?}"
        );
        let shown = summary_lines(&rows, 0.5, false, true);
        assert!(!shown.iter().any(|line| line.contains("出力していない")), "{shown:?}");
    }

    // The legend line of the severity follows the line of items and no color is added to it. A failing example: the legend
    // at another position, or the words of the legend that differ from the words of the lines.
    #[test]
    fn summary_has_the_legend_of_the_severity_right_after_the_line_of_items() {
        let rows = [row_of("C05", PASS)];
        for color in [false, true] {
            let lines = summary_lines(&rows, 0.5, color, false);
            assert!(lines[1].starts_with("項目 1 件: "), "{}", lines[1]);
            assert!(
                lines[2].starts_with("重要度は 必須・高・中・低の 4 段階（"),
                "{color} {}",
                lines[2]
            );
            assert!(!lines[2].contains('\u{1b}'), "{color} {}", lines[2]);
        }
        let words: Vec<String> = (1..=4).map(severity_word).collect();
        assert_eq!(words, ["必須", "高", "中", "低"]);
        assert_eq!(severity_word(0), "-");
        assert_eq!(TREE.iter().map(|(_, _, severity)| *severity).max(), Some(4));
        assert_eq!(TREE.iter().map(|(_, _, severity)| *severity).min(), Some(1));
    }
}
