//! Measure and align text by the width it takes on a terminal, not by the number of characters.
//!
//! A session name can be CJK, and a CJK character takes two cells, so aligning by character count would shift every column to its right. The
//! set counted as width 2 lists the representative blocks of East Asian Wide and Fullwidth; it is an approximation good enough that the frame
//! does not break. Colour (an ANSI escape ending in `m`) takes no cells, so it is dropped before measuring.

/// Code point ranges counted as width 2 (both ends inclusive). The emoji of 2000-2FFF are islands, so each is listed; U+26A0 is Narrow and absent
/// on purpose (terminals draw it as 1 or 2).
const WIDE_RANGES: &[(u32, u32)] = &[
    (0x1100, 0x115f),
    (0x2e80, 0x303e),
    (0x3041, 0x33ff),
    (0x3400, 0x4dbf),
    (0x4e00, 0x9fff),
    (0xa000, 0xa4cf),
    (0xac00, 0xd7a3),
    (0xf900, 0xfaff),
    (0xfe10, 0xfe6f),
    (0xff00, 0xff60),
    (0xffe0, 0xffe6),
    (0x231a, 0x231b),
    (0x23e9, 0x23ec),
    (0x23f0, 0x23f0),
    (0x23f3, 0x23f3),
    (0x25fd, 0x25fe),
    (0x2614, 0x2615),
    (0x2648, 0x2653),
    (0x267f, 0x267f),
    (0x2693, 0x2693),
    (0x26a1, 0x26a1),
    (0x26aa, 0x26ab),
    (0x26bd, 0x26be),
    (0x26c4, 0x26c5),
    (0x26ce, 0x26ce),
    (0x26d4, 0x26d4),
    (0x26ea, 0x26ea),
    (0x26f2, 0x26f3),
    (0x26f5, 0x26f5),
    (0x26fa, 0x26fa),
    (0x26fd, 0x26fd),
    (0x2705, 0x2705),
    (0x270a, 0x270b),
    (0x2728, 0x2728),
    (0x274c, 0x274c),
    (0x274e, 0x274e),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27b0, 0x27b0),
    (0x27bf, 0x27bf),
    (0x2b1b, 0x2b1c),
    (0x2b50, 0x2b50),
    (0x2b55, 0x2b55),
    (0x1f300, 0x1f9ff),
    (0x20000, 0x3fffd),
];

/// Display width of one character (0, 1 or 2). Combining marks, variation selectors and the zero-width joiner sit on the previous character.
fn char_width(ch: char) -> usize {
    let code = u32::from(ch);
    if (0x0300..=0x036f).contains(&code) || code == 0xfe0f || code == 0x200d {
        return 0;
    }
    if WIDE_RANGES.iter().any(|&(low, high)| code >= low && code <= high) {
        2
    } else {
        1
    }
}

/// The length in bytes of the colour escape (`ESC [ digits and semicolons m`) at the start of `text`, or None when it does not start with one.
fn ansi_len(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("\x1b[")?;
    let body = rest
        .bytes()
        .take_while(|byte| byte.is_ascii_digit() || *byte == b';')
        .count();
    (rest.as_bytes().get(body) == Some(&b'm')).then_some(2 + body + 1)
}

/// Cells the text occupies on a terminal. Coloured text measures as its plain text.
pub fn display_width(text: &str) -> usize {
    let mut width = 0;
    let mut at = 0;
    while at < text.len() {
        if let Some(len) = ansi_len(&text[at..]) {
            at += len;
            continue;
        }
        let ch = text[at..].chars().next().unwrap_or(' ');
        width += char_width(ch);
        at += ch.len_utf8();
    }
    width
}

/// Pads on the right to a display width (the text is returned as it is when already wider).
pub fn pad_display(text: &str, width: usize) -> String {
    let pad = width.saturating_sub(display_width(text));
    format!("{text}{}", " ".repeat(pad))
}

/// Truncates to a display width, ending with `…` when something was cut (the ellipsis takes part of the budget).
pub fn truncate_display(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if display_width(text) <= width {
        return text.to_string();
    }
    if width == 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let w = char_width(ch);
        if used + w > width - 1 {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('…');
    out
}

/// One piece of a text: a colour escape (no cells) or a character with its display width.
enum Piece<'a> {
    Colour(&'a str),
    Char(char, usize),
}

/// Splits `text` into its colour escapes and characters.
fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if let Some(len) = ansi_len(&text[at..]) {
            out.push(Piece::Colour(&text[at..at + len]));
            at += len;
            continue;
        }
        let ch = text[at..].chars().next().unwrap_or(' ');
        out.push(Piece::Char(ch, char_width(ch)));
        at += ch.len_utf8();
    }
    out
}

/// If the pieces at `at` start a separator (2 or more spaces in a row, the gap between the items of a line), the index just after it.
fn separator_end(pieces: &[Piece<'_>], at: usize) -> Option<usize> {
    let is_space = |piece: Option<&Piece<'_>>| matches!(piece, Some(Piece::Char(' ', _)));
    if !is_space(pieces.get(at)) || (at > 0 && is_space(pieces.get(at - 1))) {
        return None;
    }
    let mut end = at;
    while is_space(pieces.get(end)) {
        end += 1;
    }
    (end - at >= 2).then_some(end)
}

/// Wraps at a display width instead of cutting; text that fits comes back as one row. A row breaks at the last separator (2 or more spaces in a row) that leaves it
/// within the width, and the separator is kept at neither the end of that row nor the head of the next, so an item (a number and its unit) is not split. A separator that
/// leaves nothing of the row after the indent is not used, and a row with no separator breaks exactly on the width, as before (what overflows without one is paths, URLs and
/// error messages). Colour does not count towards the width and is closed at the end of a row and reopened on the next. `indent` is put at the head of every row after the first.
pub fn wrap_display(text: &str, width: usize, indent: &str) -> Vec<String> {
    if width == 0 || display_width(indent) >= width || display_width(text) <= width {
        return vec![text.to_string()];
    }
    let pieces = pieces(text);
    let indent_width = display_width(indent);
    let mut rows = Vec::new();
    let mut open = String::new();
    let mut start = 0;
    while start < pieces.len() {
        let first = rows.is_empty();
        let mut used = if first { 0 } else { indent_width };
        let mut at = start;
        // The last separator that leaves the row within the width and some content after the indent: (where the row ends, where the next row starts).
        let mut cut: Option<(usize, usize)> = None;
        while at < pieces.len() {
            if used > indent_width
                && let Some(end) = separator_end(&pieces, at)
            {
                cut = Some((at, end));
            }
            if let Piece::Char(_, w) = pieces[at] {
                if used + w > width {
                    break;
                }
                used += w;
            }
            at += 1;
        }
        // When not even one character fits (a width of the indent plus 1 and a wide character), that character is put on the row anyway, so every turn of this loop moves on.
        let (row_end, next) = if at >= pieces.len() {
            (at, at)
        } else if at == start {
            cut.unwrap_or((at + 1, at + 1))
        } else {
            cut.unwrap_or((at, at))
        };
        let mut row = if first {
            String::new()
        } else {
            format!("{indent}{open}")
        };
        let mut visible = false;
        for piece in &pieces[start..row_end] {
            match piece {
                Piece::Colour(code) => {
                    open = if *code == "\x1b[0m" {
                        String::new()
                    } else {
                        (*code).to_string()
                    };
                    row.push_str(code);
                }
                Piece::Char(ch, _) => {
                    row.push(*ch);
                    visible = true;
                }
            }
        }
        if visible {
            rows.push(if open.is_empty() { row } else { format!("{row}\x1b[0m") });
        }
        start = next;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_width_counts_cjk_as_two_and_ignores_colour() {
        for (text, width) in [
            ("admin", 5),
            ("見張り", 6),
            ("web を立て直し", 3 + 1 + 10),
            ("（既定）", 8),
            ("\x1b[32mup\x1b[0m", 2),
            ("", 0),
            ("✨", 2),
            ("❌", 2),
            ("✅", 2),
            ("🌍", 2),
            ("✓", 1),
            ("▲", 1),
            ("⚠", 1),
        ] {
            assert_eq!(display_width(text), width, "{text:?}");
        }
    }

    #[test]
    fn pad_display_aligns_by_width_and_adds_nothing_when_wider() {
        assert_eq!(pad_display("見張り", 10), "見張り    ");
        assert_eq!(pad_display("watch", 10), "watch     ");
        assert_eq!(pad_display("見張り", 2), "見張り");
    }

    #[test]
    fn truncate_display_keeps_the_ellipsis_inside_the_budget() {
        assert_eq!(truncate_display("admin", 10), "admin");
        let cut = truncate_display("取り込みました", 8);
        assert!(cut.ends_with('…') && display_width(&cut) <= 8, "{cut}");
        assert_eq!(truncate_display("あいう", 5), "あい…");
        assert_eq!(truncate_display("あいう", 1), "…");
        assert_eq!(truncate_display("あいう", 0), "");
    }

    #[test]
    fn wrap_display_carries_the_overflow_and_never_splits_a_wide_character() {
        assert_eq!(wrap_display("admin", 10, ""), ["admin"]);
        assert_eq!(wrap_display("abcdefghij", 4, ""), ["abcd", "efgh", "ij"]);
        let rows = wrap_display("あいうえお", 4, "");
        assert_eq!(rows, ["あい", "うえ", "お"]);
        assert_eq!(wrap_display("abcdefgh", 4, "  "), ["abcd", "  ef", "  gh"]);
        // Failing example: a width that cannot hold anything returns the text untouched.
        assert_eq!(wrap_display("abcdef", 0, ""), ["abcdef"]);
        assert_eq!(wrap_display("abcdef", 2, "  "), ["abcdef"]);
    }

    #[test]
    fn wrap_display_closes_and_reopens_colour_per_row() {
        let rows = wrap_display("\x1b[31mabcdef\x1b[0m", 3, "");
        assert_eq!(rows, ["\x1b[31mabc\x1b[0m", "\x1b[31mdef\x1b[0m"]);
        assert!(rows.iter().all(|row| display_width(row) <= 3));
    }

    #[test]
    fn wrap_display_breaks_at_the_last_separator_that_fits_and_keeps_it_at_neither_row() {
        // Passing example: a line of items split by 2 spaces breaks between items, and a number stays with its unit.
        let line = "CPU 15%  load 8.0 13.8  mem 6.4G / 47G  disk 633G / 1007G";
        let rows = wrap_display(line, 30, "  ");
        assert_eq!(
            rows,
            ["CPU 15%  load 8.0 13.8", "  mem 6.4G / 47G", "  disk 633G / 1007G"]
        );
        assert!(rows.iter().all(|row| display_width(row) <= 30));
        // A line that fits stays one row, separators and all.
        assert_eq!(wrap_display("a  b", 10, "  "), ["a  b"]);
        // A separator right at the width ends the row there (the row is full), and the next row starts after it.
        assert_eq!(wrap_display("abcd  efgh", 4, ""), ["abcd", "efgh"]);
    }

    #[test]
    fn wrap_display_still_cuts_on_the_width_where_no_separator_can_be_used() {
        // Failing example: single spaces are not separators.
        assert_eq!(wrap_display("abcdefghij klmnop", 8, ""), ["abcdefgh", "ij klmno", "p"]);
        // A separator before the indent would leave a row with nothing after the indent, so the row breaks on the width.
        assert_eq!(
            wrap_display("ab  cdefghijklmnop", 8, "      "),
            ["ab  cdef", "      gh", "      ij", "      kl", "      mn", "      op"]
        );
    }

    #[test]
    fn wrap_display_breaks_wide_text_at_a_separator_within_the_width() {
        let rows = wrap_display("見張り  あいうえお  かきくけこ", 14, "  ");
        assert_eq!(rows, ["見張り", "  あいうえお", "  かきくけこ"]);
        assert!(rows.iter().all(|row| display_width(row) <= 14));
    }

    #[test]
    fn wrap_display_reopens_colour_after_a_row_that_broke_at_a_separator() {
        let rows = wrap_display("\x1b[31mabc  def  ghi\x1b[0m", 8, "  ");
        assert_eq!(rows, ["\x1b[31mabc  def\x1b[0m", "  \x1b[31mghi\x1b[0m"]);
    }

    #[test]
    fn wrap_display_returns_when_not_even_one_wide_character_fits_and_puts_it_on_the_row() {
        // Passing example: a width of the indent plus 2 holds the wide character.
        let rows = wrap_display("MACHINE  あいうえおかきくけこ", 11, "         ");
        assert!(rows.iter().all(|row| display_width(row) <= 11), "{rows:?}");
        // Failing example: a width of the indent plus 1 holds none, so each character is put on a row of its own (the row is 1 cell wider than the width, only then).
        let rows = wrap_display("MACHINE  あいうえおかきくけこ", 10, "         ");
        assert_eq!(rows.concat().replace(' ', ""), "MACHINEあいうえおかきくけこ");
        assert_eq!(wrap_display("あいう", 1, ""), ["あ", "い", "う"]);
        assert_eq!(wrap_display("あいう", 2, ""), ["あ", "い", "う"]);
    }

    /// `text` without its colour escapes and spaces.
    fn bare(text: &str) -> String {
        pieces(text)
            .into_iter()
            .filter_map(|piece| match piece {
                Piece::Char(' ', _) | Piece::Colour(_) => None,
                Piece::Char(ch, _) => Some(ch),
            })
            .collect()
    }

    #[test]
    fn wrap_display_returns_for_every_width_and_loses_no_character() {
        // Every width from 1 up to one more than the line, for lines with separators, with wide characters only, and with colour: it returns, every character comes out in order, and a row is
        // within the width unless the width cannot hold even one wide character after the indent.
        let lines = [
            "MACHINE  CPU 15%（32 コアのうち 4.8）  負荷 8.0 13.8 16.5  メモリ 6.4G / 47G（14%）  ディスク 空き 633G / 1007G（63%）",
            "MACHINE  あいうえおかきくけこ",
            "あいうえおかきくけこ",
            "\x1b[31mabc  def\x1b[0m  \x1b[33mghi  \x1b[0m jkl  mno",
            "a  b  c  d",
        ];
        for indent in ["", "  ", "         "] {
            for line in lines {
                for width in 1..=display_width(line) + 1 {
                    let rows = wrap_display(line, width, indent);
                    assert_eq!(bare(&rows.concat()), bare(line), "{line:?} {width} {indent:?}");
                    if width >= display_width(indent) + 2 {
                        assert!(rows.iter().all(|row| display_width(row) <= width), "{rows:?} {width}");
                    }
                }
            }
        }
    }
}
