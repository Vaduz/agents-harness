//! The string table of Rust source: the string literals as (head line, content) (the string table of the hook bodies,
//! and the scan of the message markers in `scan`, use the same lexemes; the reading of the lexemes is `crate::rustlex`;
//! → docs/decisions/doctor.md#t08-は同梱した-hook-の本体の文字列リテラルの表を読む).
//!
//! How string literals are collected (`string_literals`).
//!
//! - What is looked at are the strings of `crate::rustlex` (`"…"`, `r#"…"#`, `b"…"`, `br"…"`, `c"…"`, `cr"…"` and their
//!   `#` forms). Comments, character literals and lifetimes are skipped, so a quote in them is not the start of a string,
//!   and doc comments do not appear in the table.
//! - The content is kept as written in the source (escapes are not resolved). An escape such as `\n` remains as two
//!   characters, so `ADR\s*\d{4}` of T08 does not match across an escaped newline. The exception is a `\` at the end
//!   of a line that continues to the next line (string continuation): as with the value, the `\`, the newline, and
//!   the leading whitespace of the next line are dropped, and the parts are joined as the displayed text. A raw string
//!   has no escapes, so its content is returned as it is.
//! - The line is that of the head of the literal (the `r` or `b` prefix, or the opening quote), counted from 1. A
//!   literal that spans several lines is also reported at its head line.

use crate::rustlex::{Lexeme, lexeme_at};

/// Returns the string literals of Rust source as (head line, content) (see the description at the top of the module for
/// how they are collected). An unclosed literal takes everything up to the end of the file as its content.
pub fn string_literals(source: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = source.chars().collect();
    let len = chars.len();
    let mut out = Vec::new();
    let mut line = 1;
    let mut pos = 0;
    while pos < len {
        if chars[pos] == '\n' {
            line += 1;
            pos += 1;
            continue;
        }
        let start_line = line;
        match lexeme_at(&chars, pos, &mut line) {
            Some(Lexeme::Str { text, end }) => {
                out.push((start_line, text));
                pos = end;
            }
            Some(other) => pos = other.end(),
            None => pos += 1,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<(usize, String)> {
        string_literals(source)
    }

    fn one(line: usize, text: &str) -> (usize, String) {
        (line, text.to_string())
    }

    // Escapes are not resolved and are returned as written in the source. An escaped quote does not close the string.
    #[test]
    fn escapes_stay_as_written() {
        assert_eq!(
            texts(r#"let a = "x\"y\\"; let b = "p\nq";"#),
            [one(1, r#"x\"y\\"#), one(1, r"p\nq")]
        );
    }

    // A form continued with a `\` at the end of a line is joined by dropping the newline and the leading whitespace of
    // the next line. The line is that of the head of the literal.
    #[test]
    fn continuation_joins_lines() {
        let source = "x();\nlet a = \"one \\\n        two\";\nlet b = \"z\";\n";
        assert_eq!(texts(source), [one(2, "one two"), one(4, "z")]);
    }

    // A multi-line literal keeps its newlines as they are, and the line of the next literal advances by the number of
    // newlines.
    #[test]
    fn multi_line_strings_start_at_their_first_line() {
        let source = "\n\nlet a = \"first\nsecond\";\nlet b = r#\"x\ny\"#;\nlet c = \"c\";\n";
        assert_eq!(texts(source), [one(3, "first\nsecond"), one(5, "x\ny"), one(7, "c")]);
    }

    // A raw string decides its closing by the number of `#`, and is not closed by an inner quote or the shorter form
    // `"#`.
    #[test]
    fn raw_strings_with_hashes() {
        let source = "let a = r\"a\\b\"; let b = r#\"say \"hi\"\"#; let c = r##\"x\"#y\"##;";
        assert_eq!(texts(source), [one(1, r"a\b"), one(1, r#"say "hi""#), one(1, "x\"#y")]);
    }

    // Byte strings (b"…", br"…", br#"…"#) and c strings are also read. A raw identifier (r#type) is not a string.
    #[test]
    fn byte_strings_and_raw_identifiers() {
        let source =
            "let a = b\"bytes\\n\"; let b = br\"raw\\\"; let c = br#\"q\"q\"#; let r#type = c\"cs\"; let d = cr\"cr\";";
        assert_eq!(
            texts(source),
            [
                one(1, r"bytes\n"),
                one(1, r"raw\"),
                one(1, "q\"q"),
                one(1, "cs"),
                one(1, "cr")
            ]
        );
    }

    // A quote inside a comment is not read as the start of a string (line comments, doc comments, and nested block
    // comments).
    #[test]
    fn quotes_inside_comments_are_skipped() {
        let source =
            "// \"no\"\n/// \"doc\"\n//! \"inner\"\n/* \"a\" /* \"nested\" */ \"still\" */\nlet a = \"yes\";\n";
        assert_eq!(texts(source), [one(5, "yes")]);
    }

    // A quote inside a character literal ('"', '\'', '\\', b'"', '\u{22}') is not read as the start of a string.
    #[test]
    fn char_literals_with_quotes() {
        let source = r#"if c == '"' || c == '\'' || c == '\\' || b == b'"' || u == '\u{22}' { f("ok") }"#;
        assert_eq!(texts(source), [one(1, "ok")]);
    }

    // The `'` of a lifetime or label is not read as an unclosed character literal.
    #[test]
    fn lifetimes_are_not_char_literals() {
        let source = "fn f<'a>(x: &'a str) -> &'static str { 'outer: loop { break 'outer; } \"after\" }";
        assert_eq!(texts(source), [one(1, "after")]);
    }

    // An `r` or `b` in an identifier (part of a name, or the name itself) is not the head of a string.
    #[test]
    fn identifiers_are_not_prefixes() {
        assert_eq!(texts("let r = bar; let b = r#type; f(b, \"s\");"), [one(1, "s")]);
    }

    // Every prefix of a raw string (`r`, `br`, `cr`), with 0 to 2 `#`, is one string: a `//`, a `/*` and a `"` shorter than
    // its closing inside it start no comment and do not close it, and the same symbols after it are a comment (so a string
    // in that comment is not read). `cr` was once read differently by the scan of the document references; both readers
    // are `crate::rustlex` now (see the same table in `doc::check_docs::code::rust`).
    #[test]
    fn raw_strings_of_every_prefix_hide_comment_starts() {
        for prefix in ["r", "br", "cr"] {
            for hashes in 0..=2 {
                let h = "#".repeat(hashes);
                let quote = if hashes == 0 { "" } else { "\"b" };
                let source = format!("let a = {prefix}{h}\"a{quote} // x /* y \"{h}; // \"no\" /* z\nlet c = \"yes\";");
                assert_eq!(
                    texts(&source),
                    [one(1, &format!("a{quote} // x /* y ")), one(2, "yes")],
                    "{source}"
                );
            }
        }
    }
}
