//! The vocabulary the screen is drawn with: colour, columns, the frame, one event row. Pure.
//!
//! Colour disappears entirely under `Paint::new(false)`, so nothing reaches a pipe, and **width is always measured with colour stripped**
//! (`text_width`).

use super::text_width::{display_width, pad_display, wrap_display};
use super::types::event::{Mark, Tone};

/// How a semantic tone looks: ANSI colour on a terminal, nothing elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    color: bool,
}

impl Paint {
    pub fn new(color: bool) -> Paint {
        Paint { color }
    }

    fn code(tone: Tone) -> &'static str {
        match tone {
            Tone::Plain => "",
            Tone::Dim => "2",
            Tone::Bold => "1",
            Tone::Ok => "32",
            Tone::Warn => "33",
            Tone::Bad => "31",
            Tone::Crit => "1;31",
            Tone::Accent => "36",
        }
    }

    /// Colours a text. With colour off, or for the plain tone, the text comes back as it is.
    pub fn paint(self, text: &str, tone: Tone) -> String {
        let code = Paint::code(tone);
        if !self.color || code.is_empty() {
            return text.to_string();
        }
        format!("\x1b[{code}m{text}\x1b[0m")
    }

    /// The same, for a row that may have no colour of its own (`None`): an ordinary row gets none, so that only trouble stands out.
    pub fn paint_row(self, text: &str, tone: Option<Tone>) -> String {
        self.paint(text, tone.unwrap_or(Tone::Plain))
    }
}

/// One table cell. `text` is what gets measured; colour is applied after padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub tone: Option<Tone>,
    /// Right-align (numeric columns).
    pub right: bool,
}

impl Cell {
    pub fn new(text: impl Into<String>, tone: Option<Tone>) -> Cell {
        Cell {
            text: text.into(),
            tone,
            right: false,
        }
    }

    pub fn plain(text: impl Into<String>) -> Cell {
        Cell::new(text, None)
    }

    pub fn dim(text: impl Into<String>) -> Cell {
        Cell::new(text, Some(Tone::Dim))
    }

    pub fn right(mut self) -> Cell {
        self.right = true;
        self
    }
}

/// Aligns columns by display width. No row is a header; the caller decides colour per cell. Columns are joined with two spaces and each row is
/// right-trimmed.
pub fn render_cells(rows: &[Vec<Cell>], paint: Paint) -> Vec<String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|at| {
            rows.iter()
                .map(|row| row.get(at).map_or(0, |cell| display_width(&cell.text)))
                .max()
                .unwrap_or(0)
        })
        .collect();
    rows.iter()
        .map(|row| {
            let joined: Vec<String> = row
                .iter()
                .enumerate()
                .map(|(at, cell)| {
                    let padded = if cell.right {
                        format!(
                            "{}{}",
                            " ".repeat(widths[at].saturating_sub(display_width(&cell.text))),
                            cell.text
                        )
                    } else {
                        pad_display(&cell.text, widths[at])
                    };
                    paint.paint_row(&padded, cell.tone)
                })
                .collect();
            joined.join("  ").trim_end().to_string()
        })
        .collect()
}

/// A percentage as a bar in eighth-of-a-cell steps (`██▌`), padded with `·` to `width`.
pub fn bar(percent: f64, width: usize) -> String {
    let clamped = percent.clamp(0.0, 100.0);
    let eighths = (clamped / 100.0 * width as f64 * 8.0).round() as usize;
    let (full, rest) = (eighths / 8, eighths % 8);
    let mut out = "█".repeat(full);
    if rest > 0 {
        out.push("▏▎▍▌▋▊▉".chars().nth(rest - 1).unwrap_or(' '));
    }
    let used = out.chars().count();
    out.push_str(&"·".repeat(width.saturating_sub(used)));
    out
}

/// Elapsed time in at most two units (`3d4h`, `1h22m`, `32m`, `45s`). Missing is `-`.
pub fn format_uptime(seconds: Option<u64>) -> String {
    let Some(seconds) = seconds else {
        return "-".to_string();
    };
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3_600 % 24, seconds / 60 % 60);
    if days > 0 {
        if hours > 0 {
            format!("{days}d{hours}h")
        } else {
            format!("{days}d")
        }
    } else if hours > 0 {
        if minutes > 0 {
            format!("{hours}h{minutes}m")
        } else {
            format!("{hours}h")
        }
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
    }
}

/// A size in bytes in at most four characters with the unit of its magnitude (`512M`, `1.2G`, `64G`): one decimal below 10, none above. The units are powers of 1024.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    // 1023.6 would round to 1024 and break the width: it is shown in the next unit.
    if value >= 1023.5 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 || value >= 9.95 {
        format!("{value:.0}{}", UNITS[unit])
    } else {
        format!("{value:.1}{}", UNITS[unit])
    }
}

/// A percentage without a decimal (`250%`). Missing is `-`.
pub fn format_percent(percent: Option<f64>) -> String {
    percent.map_or_else(|| "-".to_string(), |percent| format!("{:.0}%", percent.max(0.0)))
}

/// The glyph at the head of an event row and its default tone: a different glyph per kind, so the left edge alone says what kind of row it is.
/// They avoid code points a terminal draws as emoji (two cells), which would shift the right border of that one row.
pub fn mark_glyph(mark: Mark) -> (&'static str, Tone) {
    match mark {
        Mark::Change => ("⇣", Tone::Accent),
        Mark::Step => ("○", Tone::Dim),
        Mark::Task => ("▸", Tone::Accent),
        Mark::Session => ("◆", Tone::Accent),
        Mark::Prompt => ("✎", Tone::Accent),
        Mark::Rename => ("✱", Tone::Accent),
        Mark::Version => ("✧", Tone::Accent),
        Mark::Watch => ("◎", Tone::Bold),
        Mark::Cmd => ("»", Tone::Accent),
        Mark::Warn => ("▲", Tone::Warn),
        Mark::Error => ("✕", Tone::Bad),
        Mark::Info => ("·", Tone::Dim),
    }
}

/// One row with a timestamp: `  HH:MM:SS ◆ text`. The dashboard prints nothing in any other shape, so the time column never steps.
pub fn event_line(clock: &str, mark: Mark, text: &str, paint: Paint, tone: Option<Tone>) -> String {
    let (glyph, default_tone) = mark_glyph(mark);
    format!(
        "  {} {} {text}",
        paint.paint(clock, Tone::Dim),
        paint.paint(glyph, tone.unwrap_or(default_tone))
    )
}

/// Indent for wrapped body rows, matching the width of the timestamp column.
pub const BODY_INDENT: &str = "         ";

/// A divider rule. `corners` is the two corner characters.
fn rule(corners: [char; 2], title: &str, paint: Paint, width: usize) -> String {
    let dashes = width.saturating_sub(display_width(title) + 5).max(2);
    paint.paint(
        &format!("{}─ {title} {}{}", corners[0], "─".repeat(dashes), corners[1]),
        Tone::Dim,
    )
}

/// A section below the body: a divider and its content. One with no rows is omitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FramePane {
    pub title: String,
    pub lines: Vec<String>,
}

/// Puts content in a frame. The width comes from the terminal, not from the content. Panes go below a divider, keeping "how things are now"
/// (above) apart from "what happened" (below). A row that overflows is wrapped, not cut: the tail is where the error message is.
pub fn frame(title: &str, body: &[String], panes: &[FramePane], paint: Paint, width: usize) -> Vec<String> {
    let side = paint.paint("│", Tone::Dim);
    let inner = width.saturating_sub(4);
    let bars = |line: &String| -> Vec<String> {
        wrap_display(line, inner, BODY_INDENT)
            .into_iter()
            .map(|row| format!("{side} {} {side}", pad_display(&row, inner)))
            .collect()
    };
    let mut rows = vec![String::new(), rule(['╭', '╮'], title, paint, width)];
    rows.extend(body.iter().flat_map(bars));
    for pane in panes.iter().filter(|pane| !pane.lines.is_empty()) {
        rows.push(rule(['├', '┤'], &pane.title, paint, width));
        rows.extend(pane.lines.iter().flat_map(bars));
    }
    rows.push(paint.paint(&format!("╰{}╯", "─".repeat(width.saturating_sub(2))), Tone::Dim));
    rows.push(String::new());
    rows
}

/// Rows the frame itself costs: two blank lines, two rules, and one divider per pane.
pub fn chrome_lines(panes: usize) -> usize {
    4 + panes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_folded_to_its_magnitude_in_four_characters_and_a_percentage_has_no_decimal() {
        for (bytes, shown) in [
            (0, "0B"),
            (900, "900B"),
            (1024, "1.0K"),
            (512 * 1024 * 1024, "512M"),
            (1_288_490_189, "1.2G"),
            (64 * 1024 * 1024 * 1024, "64G"),
            (1023 * 1024 * 1024 + 900 * 1024, "1.0G"),
            (3 * 1024 * 1024 * 1024 * 1024, "3.0T"),
        ] {
            assert_eq!(format_bytes(bytes), shown, "{bytes}");
        }
        assert_eq!(format_percent(Some(249.6)), "250%");
        assert_eq!(format_percent(Some(0.2)), "0%");
        assert_eq!(format_percent(Some(-3.0)), "0%");
        assert_eq!(format_percent(None), "-");
    }

    #[test]
    fn paint_passes_text_through_when_colour_is_off_and_keeps_the_width_when_on() {
        assert_eq!(Paint::new(false).paint("up", Tone::Ok), "up");
        let coloured = Paint::new(true).paint("up", Tone::Ok);
        assert_ne!(coloured, "up");
        assert_eq!(display_width(&coloured), 2);
        // The plain tone has no code, even with colour on.
        assert_eq!(Paint::new(true).paint("up", Tone::Plain), "up");
    }

    #[test]
    fn bar_keeps_the_same_width_at_every_percentage() {
        for percent in [0.0, 3.0, 26.0, 50.0, 99.0, 100.0, 130.0] {
            assert_eq!(display_width(&bar(percent, 12)), 12, "{percent}");
        }
        assert_eq!(bar(50.0, 4), "██··");
        assert_eq!(bar(0.0, 4), "····");
    }

    #[test]
    fn format_uptime_shows_at_most_two_units() {
        for (seconds, text) in [
            (45, "45s"),
            (32 * 60, "32m"),
            (3_600 + 22 * 60, "1h22m"),
            (3 * 86_400 + 4 * 3_600, "3d4h"),
            (2 * 3_600, "2h"),
            (2 * 86_400, "2d"),
        ] {
            assert_eq!(format_uptime(Some(seconds)), text);
        }
        assert_eq!(format_uptime(None), "-");
    }

    #[test]
    fn render_cells_lines_up_columns_even_with_cjk() {
        let rows = render_cells(
            &[
                vec![Cell::plain("admin"), Cell::plain("prod")],
                vec![Cell::plain("見張り"), Cell::plain("dev")],
            ],
            Paint::new(false),
        );
        let heads: Vec<usize> = rows
            .iter()
            .map(|row| display_width(&row[..row.rfind(' ').map_or(0, |at| at + 1)]))
            .collect();
        assert_eq!(heads[0], heads[1], "{rows:?}");
        // A right-aligned cell and trailing blanks.
        let numbers = render_cells(
            &[
                vec![Cell::plain("a"), Cell::plain("1").right()],
                vec![Cell::plain("b"), Cell::plain("100").right()],
                vec![Cell::plain("c"), Cell::plain("")],
            ],
            Paint::new(false),
        );
        assert_eq!(numbers, ["a    1", "b  100", "c"]);
    }

    #[test]
    fn event_line_is_time_mark_and_text_and_each_kind_has_its_own_glyph() {
        let paint = Paint::new(false);
        assert_eq!(
            event_line("19:42:07", Mark::Change, "pulled 4 commits", paint, None),
            "  19:42:07 ⇣ pulled 4 commits"
        );
        let glyphs: std::collections::BTreeSet<&str> = Mark::ALL.into_iter().map(|mark| mark_glyph(mark).0).collect();
        assert_eq!(glyphs.len(), Mark::ALL.len());
        // Every glyph is one cell wide.
        assert!(glyphs.iter().all(|glyph| display_width(glyph) == 1));
    }

    #[test]
    fn frame_closes_every_row_at_the_same_width() {
        let paint = Paint::new(false);
        let rows = frame(
            "title",
            &["body row".to_string(), "見張り".to_string()],
            &[
                FramePane {
                    title: "events".to_string(),
                    lines: vec!["x".repeat(100)],
                },
                FramePane {
                    title: "empty".to_string(),
                    lines: Vec::new(),
                },
            ],
            paint,
            40,
        );
        let drawn = &rows[1..rows.len() - 1];
        assert!(drawn.iter().all(|row| display_width(row) == 40), "{rows:?}");
        // The empty pane has no divider, and a long row wraps instead of being cut.
        assert!(!rows.iter().any(|row| row.contains("empty")));
        assert_eq!(chrome_lines(2), 6);
        let letters: usize = rows.iter().map(|row| row.matches('x').count()).sum();
        assert_eq!(letters, 100);
    }
}
