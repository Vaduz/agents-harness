//! What the checks need to produce the same results as Python's string handling (how lines are split, and the string
//! forms `str()` and `repr()` give). This is the only place that writes these forms. The text of Python's exceptions is
//! not among them (→ `crate::reasons`).
//!
//! Python's `str.splitlines()` also splits lines on `\r`, `\r\n`, `\x0b`, `\x0c`, `\x1c` to `\x1e`, `\x85`, U+2028 and U+2029,
//! in addition to `\n`. `str::lines()` splits only on `\n` and `\r\n`, so this module is used by the checks that count positions (rewriting the delivered `.md`) and the
//! checks that select lines (the reason an install failed).

use std::fmt::Write as _;

fn is_break(ch: char) -> bool {
    matches!(
        ch,
        '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// `str.splitlines(keepends=True)`.
pub fn splitlines_keepends(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        if !is_break(ch) {
            continue;
        }
        let mut end = at + ch.len_utf8();
        if ch == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n') {
            chars.next();
            end += 1;
        }
        out.push(&text[start..end]);
        start = end;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// `str.splitlines()` (without the trailing separators).
pub fn splitlines(text: &str) -> Vec<&str> {
    splitlines_keepends(text)
        .into_iter()
        .map(|line| line.trim_end_matches(is_break))
        .collect()
}

/// Whether the character is one for `str.isspace()`. Rust's `char::is_whitespace` (Unicode White_Space) plus the
/// `\x1c` to `\x1f` (separator control characters) that Python counts as whitespace.
pub fn is_space(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\x1c'..='\x1f')
}

/// `str.strip()` (no arguments).
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The set of characters matching Python's `\s` inside a regular expression (the same as `str.isspace()`. Rust's regex `\s` does not include `\x1c` to `\x1f`,
/// so they are added). Can be written both inside and outside a character set (regex accepts nested sets).
pub const SPACE: &str = r"[\s\x1c-\x1f]";
/// The set of characters matching Python's `\S`.
pub const NOT_SPACE: &str = r"[^\s\x1c-\x1f]";

/// `str.split()` (no arguments. Splits on runs of whitespace and discards whitespace at both ends).
pub fn split_whitespace(text: &str) -> Vec<&str> {
    text.split(is_space).filter(|part| !part.is_empty()).collect()
}

/// One character of `str.isalnum()` (a letter or number category. The Han numerals that Python's isnumeric counts have category Lo, so they are included here).
pub fn is_alnum(ch: char) -> bool {
    static ALNUM: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^[\p{L}\p{N}]$").unwrap());
    let mut buffer = [0u8; 4];
    ALNUM.is_match(ch.encode_utf8(&mut buffer))
}

/// Python's `repr(text)` (a string). The quote is `"` if it contains `'` and not `"`, otherwise `'`. Unprintable characters are escaped.
pub fn py_repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ if ch == quote => {
                out.push('\\');
                out.push(ch);
            }
            _ if printable(ch) => out.push(ch),
            _ => {
                let code = ch as u32;
                if code < 0x100 {
                    let _ = write!(out, "\\x{code:02x}");
                } else if code < 0x10000 {
                    let _ = write!(out, "\\u{code:04x}");
                } else {
                    let _ = write!(out, "\\U{code:08x}");
                }
            }
        }
    }
    out.push(quote);
    out
}

/// One character of Python's `str.isprintable()` (an approximation that excludes control characters, whitespace separators (other than the space itself), and format characters).
fn printable(ch: char) -> bool {
    !(ch.is_control()
        || matches!(
            ch,
            '\u{a0}' | '\u{ad}' | '\u{1680}' | '\u{2000}'..='\u{200f}' | '\u{2028}'..='\u{202f}' | '\u{205f}'..='\u{2064}'
                | '\u{3000}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_like_python() {
        // python3 -c 'print([hex(c) for c in range(0x110000) if chr(c).isspace()])'
        let python: Vec<u32> = [
            0x9, 0xa, 0xb, 0xc, 0xd, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x85, 0xa0, 0x1680, 0x2000, 0x2001, 0x2002, 0x2003,
            0x2004, 0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200a, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000,
        ]
        .to_vec();
        let ours: Vec<u32> = (0..0x11_0000u32)
            .filter_map(char::from_u32)
            .filter(|ch| is_space(*ch))
            .map(|ch| ch as u32)
            .collect();
        assert_eq!(ours, python);
        assert_eq!(strip("\x1c a b\u{3000}\n"), "a b");
        let space = regex::Regex::new(&format!("^{SPACE}+$")).unwrap();
        assert!(space.is_match("\x1c\x1f \t"));
        assert!(!regex::Regex::new(&format!("^{NOT_SPACE}$")).unwrap().is_match("\x1e"));
    }

    #[test]
    fn split_and_alnum_like_python() {
        // python3 -c 'print(" a\x1c b\u3000c ".split(), "一".isalnum(), "²".isalnum(), "\u0301".isalnum(), "_".isalnum())'
        assert_eq!(split_whitespace(" a\x1c b\u{3000}c "), vec!["a", "b", "c"]);
        assert!(is_alnum('一') && is_alnum('²') && !is_alnum('\u{301}') && !is_alnum('_'));
    }

    #[test]
    fn splits_like_python() {
        assert_eq!(splitlines_keepends("a\nb\r\nc\rd"), vec!["a\n", "b\r\n", "c\r", "d"]);
        assert_eq!(splitlines("a\n\nb\n"), vec!["a", "", "b"]);
        assert_eq!(splitlines("a\u{2028}b"), vec!["a", "b"]);
        assert!(splitlines("").is_empty());
    }

    #[test]
    fn repr_like_python() {
        // python3 -c 'print([repr(x) for x in ["a", "it'"'"'s", "'"'"'\"", "a\\b\n", "a\x85b", "a\u200bb", "a\x7fb", "a\x9fb", "\xa0", "a\u2028b", "é", "\U0001f600", "a\x00b"]])'
        let cases = [
            ("a", "'a'"),
            ("it's", "\"it's\""),
            ("'\"", "'\\'\"'"),
            ("a\\b\n", "'a\\\\b\\n'"),
            ("a\u{85}b", "'a\\x85b'"),
            ("a\u{200b}b", "'a\\u200bb'"),
            ("a\u{7f}b", "'a\\x7fb'"),
            ("a\u{9f}b", "'a\\x9fb'"),
            ("\u{a0}", "'\\xa0'"),
            ("a\u{2028}b", "'a\\u2028b'"),
            ("é", "'é'"),
            ("\u{1f600}", "'\u{1f600}'"),
            ("a\u{0}b", "'a\\x00b'"),
        ];
        for (text, want) in cases {
            assert_eq!(py_repr_str(text), want, "{text:?}");
        }
    }
}
