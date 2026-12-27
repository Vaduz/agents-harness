//! The reader of the lexemes of Rust source (strings, raw strings, characters and comments). The one place that decides
//! where they begin and end: the string table of the hook bodies and the scan of the message markers (`i18n`), and the
//! scan of the document references in the code (`doc::check_docs`) use it, and each keeps only its own purpose on top.
//!
//! How the lexemes are read (`lexeme_at`).
//!
//! - Strings are `"…"`, `r"…"`, `r#"…"#` (any number of `#`), `b"…"`, `br"…"`, `br#"…"#`, and the same forms with a `c`
//!   prefix (`c"…"`, `cr"…"`, `cr#"…"#`). A prefix letter that ends an identifier (`for"`) is not a prefix.
//! - Line comments (`//`, including the doc comments `///` and `//!`) end just before the newline. Block comments
//!   (`/* … */`) can nest.
//! - Character literals (`'"'`, `'\''`, `'\\'`, `b'"'`) and lifetimes (`'a`) are skipped without reading the quote inside
//!   as the start of a string. A character literal does not span lines, and a newline is never part of one.
//! - The content of a string is kept as written in the source (escapes are not resolved). The exception is a `\` at the
//!   end of a line that continues to the next line (string continuation): as with the value, the `\`, the newline, and
//!   the leading whitespace of the next line are dropped. A raw string has no escapes, so its content is returned as it
//!   is. An unclosed string or block comment takes everything up to the end of the source.
//! - A lexeme that spans lines adds the number of newlines in it to the line counter the caller passes.

/// Whether the character can be part of an identifier (if `r` or `b` is part of an identifier, it is not the head of a
/// string).
pub(crate) fn ident_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// One lexeme read at a position (see the description at the top of the module).
pub(crate) enum Lexeme {
    /// A line comment or a block comment. `end` is the position after it (for a line comment, just before the newline).
    Comment { end: usize },
    /// A character literal or the `'` of a lifetime. `end` is the position after it.
    Char { end: usize },
    /// A string. `text` is its content, and `end` is the position after the closing.
    Str { text: String, end: usize },
}

impl Lexeme {
    /// The position after the lexeme.
    pub(crate) fn end(&self) -> usize {
        match self {
            Lexeme::Comment { end } | Lexeme::Char { end } | Lexeme::Str { end, .. } => *end,
        }
    }
}

/// If a comment, a character literal, a lifetime or a string starts at `pos`, reads it and adds the newlines in it to
/// `line`. Anything else (a single character of code) is `None`.
pub(crate) fn lexeme_at(chars: &[char], pos: usize, line: &mut usize) -> Option<Lexeme> {
    if pos >= chars.len() {
        return None;
    }
    if let Some(end) = skip_comment(chars, pos, line) {
        return Some(Lexeme::Comment { end });
    }
    if chars[pos] == '\'' {
        return Some(Lexeme::Char {
            end: skip_quote(chars, pos),
        });
    }
    let StringStart { raw, hashes, open } = string_start(chars, pos)?;
    let (text, end) = if raw {
        raw_body(chars, open + 1, hashes, line)
    } else {
        escaped_body(chars, open + 1, line)
    };
    Some(Lexeme::Str { text, end })
}

/// The head of a string literal: whether it is raw, the number of `#`, and the position of the opening quote.
struct StringStart {
    raw: bool,
    hashes: usize,
    open: usize,
}

/// If a string literal starts at `at`, returns its head.
fn string_start(chars: &[char], at: usize) -> Option<StringStart> {
    if chars[at] == '"' {
        return Some(StringStart {
            raw: false,
            hashes: 0,
            open: at,
        });
    }
    if !matches!(chars[at], 'b' | 'c' | 'r') || (at > 0 && ident_char(chars[at - 1])) {
        return None;
    }
    let mut pos = at;
    if matches!(chars[pos], 'b' | 'c') {
        pos += 1;
    }
    let raw = chars.get(pos) == Some(&'r');
    if raw {
        pos += 1;
    }
    let mut hashes = 0;
    while raw && chars.get(pos) == Some(&'#') {
        hashes += 1;
        pos += 1;
    }
    // If what follows the prefix is not a quote, it is not a string (an identifier `r` or `b`, a raw identifier such as
    // `r#type`, and so on).
    (chars.get(pos) == Some(&'"')).then_some(StringStart { raw, hashes, open: pos })
}

/// If a comment (a line comment, or a block comment that can nest) starts at `pos`, the next position (for a line comment, just before the newline).
fn skip_comment(chars: &[char], mut pos: usize, line: &mut usize) -> Option<usize> {
    match (chars.get(pos), chars.get(pos + 1)) {
        (Some('/'), Some('/')) => {
            while pos < chars.len() && chars[pos] != '\n' {
                pos += 1;
            }
            Some(pos)
        }
        (Some('/'), Some('*')) => {
            let mut depth = 0;
            while pos < chars.len() {
                let pair = (chars[pos], chars.get(pos + 1).copied());
                if pair == ('/', Some('*')) {
                    depth += 1;
                    pos += 2;
                } else if pair == ('*', Some('/')) {
                    depth -= 1;
                    pos += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if chars[pos] == '\n' {
                        *line += 1;
                    }
                    pos += 1;
                }
            }
            Some(pos)
        }
        _ => None,
    }
}

/// Skips a character literal or lifetime that starts with `'` and returns the next position to read. For `'\`, it is an
/// escaped character, up to the closing `'` (within the same line only; a newline is not skipped). For the form `'x'`
/// (`x` is not a newline), it is 3 characters. Anything else is a lifetime or label, so only the `'` is skipped.
fn skip_quote(chars: &[char], at: usize) -> usize {
    if chars.get(at + 1) == Some(&'\\') {
        if chars.get(at + 2) == Some(&'\n') {
            return at + 2;
        }
        // Skips the one escaped character (including the `'` of `\'`) and then looks for the closing `'` (`\u{…}` and
        // `\x..` differ in length).
        let mut pos = (at + 3).min(chars.len());
        while pos < chars.len() && chars[pos] != '\'' && chars[pos] != '\n' {
            pos += 1;
        }
        return if chars.get(pos) == Some(&'\'') { pos + 1 } else { pos };
    }
    if chars.get(at + 1) != Some(&'\n') && chars.get(at + 2) == Some(&'\'') {
        return at + 3;
    }
    at + 1
}

/// The content of a string with escapes (from just after the opening quote). Returns (content, just after the closing
/// quote).
pub(crate) fn escaped_body(chars: &[char], from: usize, line: &mut usize) -> (String, usize) {
    let mut text = String::new();
    let mut pos = from;
    while pos < chars.len() {
        let ch = chars[pos];
        if ch == '"' {
            return (text, pos + 1);
        }
        if ch == '\\' {
            let escaped = chars.get(pos + 1).copied();
            let newline = match escaped {
                Some('\n') => Some(pos + 1),
                Some('\r') if chars.get(pos + 2) == Some(&'\n') => Some(pos + 2),
                _ => None,
            };
            if let Some(at) = newline {
                // A `\` at the end of a line: drops the newline and the following whitespace (including newlines)
                // from the value.
                *line += 1;
                pos = at + 1;
                while pos < chars.len() && matches!(chars[pos], ' ' | '\t' | '\n' | '\r') {
                    if chars[pos] == '\n' {
                        *line += 1;
                    }
                    pos += 1;
                }
                continue;
            }
            text.push('\\');
            if let Some(escaped) = escaped {
                text.push(escaped);
            }
            pos += 2;
            continue;
        }
        if ch == '\n' {
            *line += 1;
        }
        text.push(ch);
        pos += 1;
    }
    (text, chars.len())
}

/// The content of a raw string (from just after the opening quote to the closing, a quote followed by `hashes` `#`).
/// Returns (content, just after the closing).
fn raw_body(chars: &[char], from: usize, hashes: usize, line: &mut usize) -> (String, usize) {
    let closes = |at: usize| chars[at] == '"' && (1..=hashes).all(|n| chars.get(at + n) == Some(&'#'));
    let mut pos = from;
    while pos < chars.len() {
        if closes(pos) {
            return (chars[from..pos].iter().collect(), pos + 1 + hashes);
        }
        if chars[pos] == '\n' {
            *line += 1;
        }
        pos += 1;
    }
    (chars[from..].iter().collect(), chars.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(source: &str) -> Vec<char> {
        source.chars().collect()
    }

    /// Reads the lexeme at `pos` and returns it with the number of newlines in it.
    fn read(source: &str, pos: usize) -> Option<(Lexeme, usize)> {
        let mut lines = 0;
        lexeme_at(&chars(source), pos, &mut lines).map(|lexeme| (lexeme, lines))
    }

    fn string(source: &str) -> (String, usize) {
        match read(source, 0) {
            Some((Lexeme::Str { text, end }, _)) => (text, end),
            _ => panic!("not a string: {source}"),
        }
    }

    /// Every prefix of a raw string (`r`, `br`, `cr`), with 0 to 2 `#`, is one string whose content keeps the comment
    /// starts and the braces in it as they are, and ends at the closing quote with all its `#`. What follows the
    /// closing is not part of it. Passing examples of the same text outside a string are in `outside_a_string_is_code`.
    #[test]
    fn raw_strings_of_every_prefix_hold_their_symbols() {
        for prefix in ["r", "br", "cr"] {
            for hashes in 0..=2 {
                let h = "#".repeat(hashes);
                let source = format!("{prefix}{h}\"a // b /* c {{ ( \"{h}x // tail");
                let (text, end) = string(&source);
                assert_eq!(text, "a // b /* c { ( ", "{source}");
                assert_eq!(&source[end..], "x // tail", "{source}");
            }
        }
    }

    /// The same text outside a string: `//` and `/*` start comments, and a brace is code (`None`). The prefix letters
    /// alone (`r`, `br`, `cr` not followed by a quote) and a raw identifier are not strings.
    #[test]
    fn outside_a_string_is_code() {
        assert!(matches!(read("// b", 0), Some((Lexeme::Comment { end: 4 }, 0))));
        assert!(matches!(read("/* c */ x", 0), Some((Lexeme::Comment { end: 7 }, 0))));
        assert!(read("{", 0).is_none());
        assert!(read("(", 0).is_none());
        for source in ["r x", "br x", "cr x", "r#type", "cr#type"] {
            assert!(read(source, 0).is_none(), "{source}");
        }
        // A prefix letter that ends an identifier is not a prefix.
        assert!(read("xr\"a\"", 1).is_none());
        assert!(read("xcr\"a\"", 1).is_none());
        assert!(read("xcr\"a\"", 2).is_none());
    }

    /// A lexeme that spans lines adds its newlines to the count: a block comment (nested), a string, a raw string, and
    /// a continuation (a `\` at the end of a line). A line comment stops before the newline and a character literal never takes one.
    #[test]
    fn lexemes_count_their_newlines() {
        assert!(matches!(
            read("/* a\n/* b\n*/ c\n*/ d", 0),
            Some((Lexeme::Comment { end: 17 }, 3))
        ));
        assert!(matches!(read("// a\nb", 0), Some((Lexeme::Comment { end: 4 }, 0))));
        assert!(matches!(read("\"a\nb\" c", 0), Some((Lexeme::Str { end: 5, .. }, 1))));
        assert!(matches!(
            read("cr#\"a\nb\"# c", 0),
            Some((Lexeme::Str { end: 9, .. }, 1))
        ));
        assert_eq!(string("\"one \\\n    two\" x").0, "one two");
        assert!(matches!(read("\"a\\\n   \n  b\"", 0), Some((Lexeme::Str { .. }, 2))));
        // A character literal stops before a newline, so the newline is counted by the caller.
        assert!(matches!(read("'\\u{41\nx", 0), Some((Lexeme::Char { end: 6 }, 0))));
        assert!(matches!(read("'\\\nx'", 0), Some((Lexeme::Char { end: 2 }, 0))));
        assert!(matches!(read("'\n'", 0), Some((Lexeme::Char { end: 1 }, 0))));
    }

    /// A character literal ends at the closing `'` (also for the escapes `'\''`, `'\\'` and `'\u{22}'`), and a lifetime
    /// takes only its `'`.
    #[test]
    fn character_literals_and_lifetimes() {
        for (source, end) in [
            ("'x' a", 3),
            ("'\\n' a", 4),
            ("'\\'' a", 4),
            ("'\\\\' a", 4),
            ("'\\u{22}' a", 8),
        ] {
            assert!(
                matches!(read(source, 0), Some((Lexeme::Char { end: e }, 0)) if e == end),
                "{source}"
            );
        }
        assert!(matches!(read("'a str", 0), Some((Lexeme::Char { end: 1 }, 0))));
        assert!(matches!(read("'static", 0), Some((Lexeme::Char { end: 1 }, 0))));
    }
}
