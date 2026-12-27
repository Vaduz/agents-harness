//! The reader: the values `json.loads` returns, with the same error messages and positions (used for the check's wiring stage `loads_kind` and sync's wiring).
//!
//! Origin: the reader follows CPython's C reader of `json` (Modules/_json.c), rewritten in Rust. Copyright (c) 2001, 2002, 2003, 2004, 2005, 2006, 2007, 2008, 2009, 2010, 2011, 2012, 2013, 2014, 2015, 2016, 2017, 2018, 2019, 2020, 2021, 2022, 2023 Python Software Foundation; All Rights Reserved. The PSF licence is in
//! `src/devtools/release_assets/license_texts/cpython-LICENSE`, and is shipped in each Release archive.
//!
//! - The reader (`loads`) reads in the same order as the C reader of Python 3.12's `json`, and the messages and positions for unreadable input are also the same. An object is
//!   kept in key order. The nesting depth is limited to `MAX_DEPTH` (the only difference from Python. See the note on `MAX_DEPTH` for the reason).

use super::error::LoadError;
use super::value::{Json, insert};

/// The upper limit of the nesting depth the reader reads (objects and arrays counted together; → docs/decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す). The reader reads recursively, so without a limit
/// deep input uses up the stack and terminates abnormally (with a debug build and an 8 MB stack, depth 5,000 could be read and 10,000 terminated
/// abnormally). Python 3.12.3's `json.loads` reads up to depth 9,997 and raises `RecursionError` for anything deeper (measured on the same
/// machine. 2026-10-04). This stops at 1,000 and makes it an error with the same message as Python's `RecursionError` (the position is the bracket where it stopped).
pub(super) const MAX_DEPTH: usize = 1000;

/// The top-level kind of the value read (the wiring stage looks only at whether it is an object).
#[derive(Debug, PartialEq)]
pub enum Kind {
    Object,
    Other,
}

/// The reason it could not be read (corresponds to Python's `StopIteration` and `JSONDecodeError`).
enum Error {
    /// A position with no value (the caller turns it into "Expecting value").
    Stop(usize),
    Fail(&'static str, usize),
}

struct Reader {
    chars: Vec<char>,
}

fn is_space(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r')
}

impl Reader {
    /// JSONDecodeError (the line and column are counted from the position. The column counts the start of the line as 1).
    fn error(&self, msg: &str, pos: usize) -> LoadError {
        let before = &self.chars[..pos.min(self.chars.len())];
        let lineno = before.iter().filter(|ch| **ch == '\n').count() + 1;
        let colno = pos - before.iter().rposition(|ch| *ch == '\n').map_or(0, |at| at + 1) + 1;
        LoadError {
            msg: msg.to_string(),
            pos,
            lineno,
            colno,
        }
    }

    fn at(&self, pos: usize) -> Option<char> {
        self.chars.get(pos).copied()
    }

    fn skip(&self, mut pos: usize) -> usize {
        while self.at(pos).is_some_and(is_space) {
            pos += 1;
        }
        pos
    }

    fn word(&self, pos: usize, word: &str) -> bool {
        word.chars().enumerate().all(|(n, ch)| self.at(pos + n) == Some(ch))
    }

    /// One value (C's `scan_once_unicode`). `depth` is the number of enclosing objects and arrays. Returns (value, next position).
    fn scan(&self, pos: usize, depth: usize) -> Result<(Json, usize), Error> {
        let Some(ch) = self.at(pos) else {
            return Err(Error::Stop(pos));
        };
        match ch {
            '"' => self.string(pos + 1).map(|(text, end)| (Json::Str(text), end)),
            '{' if depth >= MAX_DEPTH => Err(Error::Fail(
                "maximum recursion depth exceeded while decoding a JSON object from a unicode string",
                pos,
            )),
            '[' if depth >= MAX_DEPTH => Err(Error::Fail(
                "maximum recursion depth exceeded while decoding a JSON array from a unicode string",
                pos,
            )),
            '{' => self.object(pos + 1, depth + 1),
            '[' => self.array(pos + 1, depth + 1),
            'n' if self.word(pos, "null") => Ok((Json::Null, pos + 4)),
            't' if self.word(pos, "true") => Ok((Json::Bool(true), pos + 4)),
            'f' if self.word(pos, "false") => Ok((Json::Bool(false), pos + 5)),
            'N' if self.word(pos, "NaN") => Ok((Json::Float(f64::NAN), pos + 3)),
            'I' if self.word(pos, "Infinity") => Ok((Json::Float(f64::INFINITY), pos + 8)),
            '-' if self.word(pos, "-Infinity") => Ok((Json::Float(f64::NEG_INFINITY), pos + 9)),
            _ => self.number(pos),
        }
    }

    fn digit(&self, pos: usize) -> bool {
        self.at(pos).is_some_and(|ch| ch.is_ascii_digit())
    }

    /// A number (C's `_match_number_unicode`. Reads only ASCII digits. `1.` stops at 1, and `1e` goes back to 1).
    fn number(&self, start: usize) -> Result<(Json, usize), Error> {
        let len = self.chars.len();
        let mut pos = start;
        if self.at(pos) == Some('-') {
            pos += 1;
            if pos >= len {
                return Err(Error::Stop(start));
            }
        }
        match self.at(pos) {
            Some('1'..='9') => {
                pos += 1;
                while self.digit(pos) {
                    pos += 1;
                }
            }
            Some('0') => pos += 1,
            _ => return Err(Error::Stop(start)),
        }
        let mut float = false;
        if pos + 1 < len && self.at(pos) == Some('.') && self.digit(pos + 1) {
            float = true;
            pos += 2;
            while self.digit(pos) {
                pos += 1;
            }
        }
        if pos + 1 < len && matches!(self.at(pos), Some('e' | 'E')) {
            let e_start = pos;
            pos += 1;
            if pos + 1 < len && matches!(self.at(pos), Some('-' | '+')) {
                pos += 1;
            }
            while self.digit(pos) {
                pos += 1;
            }
            if self.digit(pos - 1) {
                float = true;
            } else {
                pos = e_start;
            }
        }
        let text: String = self.chars[start..pos].iter().collect();
        let value = if float {
            Json::Float(text.parse().unwrap_or(f64::NAN))
        } else {
            // `-0` becomes 0 (the same as Python's int). If it does not fit in i64, it is kept as a decimal string.
            match text.parse::<i64>() {
                Ok(number) => Json::Int(number),
                Err(_) => Json::BigInt(text),
            }
        };
        Ok((value, pos))
    }

    fn hex4(&self, from: usize) -> Option<u32> {
        (from..from + 4).try_fold(0u32, |code, pos| Some(code * 16 + self.at(pos)?.to_digit(16)?))
    }

    /// A string (from just after the opening `"`. C's `scanstring_unicode` in strict mode). Returns (content, just after the closing `"`).
    fn string(&self, start: usize) -> Result<(String, usize), Error> {
        let len = self.chars.len();
        let begin = start - 1;
        let mut out = String::new();
        let mut end = start;
        loop {
            // Advances to any of a quote, `\`, or a control character (for a control character, stops at that position).
            let mut next = end;
            let mut last = None;
            while next < len {
                let ch = self.chars[next];
                last = Some(ch);
                if ch == '"' || ch == '\\' {
                    break;
                }
                if (ch as u32) <= 0x1f {
                    return Err(Error::Fail("Invalid control character at", next));
                }
                next += 1;
            }
            if next >= len || !matches!(last, Some('"' | '\\')) {
                return Err(Error::Fail("Unterminated string starting at", begin));
            }
            out.extend(&self.chars[end..next]);
            let quote = self.chars[next] == '"';
            next += 1;
            if quote {
                return Ok((out, next));
            }
            let Some(escaped) = self.at(next) else {
                return Err(Error::Fail("Unterminated string starting at", begin));
            };
            if escaped != 'u' {
                end = next + 1;
                out.push(match escaped {
                    '"' => '"',
                    '\\' => '\\',
                    '/' => '/',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    // The position is the `\`.
                    _ => return Err(Error::Fail("Invalid \\escape", end - 2)),
                });
                continue;
            }
            // `\uXXXX`. If there is not even 1 character after the 4 digits (no closing `"`), the C reader stops at the position of `u` before looking at the digits.
            next += 1;
            end = next + 4;
            if end >= len {
                return Err(Error::Fail("Invalid \\uXXXX escape", next - 1));
            }
            let Some(mut code) = self.hex4(next) else {
                return Err(Error::Fail("Invalid \\uXXXX escape", end - 5));
            };
            // A surrogate pair (there must also be 1 character after the following `\uXXXX`).
            if (0xd800..0xdc00).contains(&code)
                && end + 6 < len
                && self.at(end) == Some('\\')
                && self.at(end + 1) == Some('u')
            {
                let Some(low) = self.hex4(end + 2) else {
                    return Err(Error::Fail("Invalid \\uXXXX escape", end + 1));
                };
                if (0xdc00..0xe000).contains(&low) {
                    code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                    end += 6;
                }
            }
            // An unpaired surrogate cannot be placed in a Rust string, so it becomes the replacement character.
            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
        }
    }

    /// An object (from just after the opening `{`. C's `_parse_object_unicode`). A repeated key puts the later value at the earlier position.
    fn object(&self, start: usize, depth: usize) -> Result<(Json, usize), Error> {
        let mut entries = Vec::new();
        let mut pos = self.skip(start);
        if self.at(pos) != Some('}') {
            loop {
                if self.at(pos) != Some('"') {
                    return Err(Error::Fail("Expecting property name enclosed in double quotes", pos));
                }
                let (key, next) = self.string(pos + 1)?;
                pos = self.skip(next);
                if self.at(pos) != Some(':') {
                    return Err(Error::Fail("Expecting ':' delimiter", pos));
                }
                pos = self.skip(pos + 1);
                let (value, next) = self.scan(pos, depth)?;
                insert(&mut entries, &key, value);
                pos = self.skip(next);
                if self.at(pos) == Some('}') {
                    break;
                }
                if self.at(pos) != Some(',') {
                    return Err(Error::Fail("Expecting ',' delimiter", pos));
                }
                pos = self.skip(pos + 1);
            }
        }
        Ok((Json::Object(entries), pos + 1))
    }

    /// An array (from just after the opening `[`. C's `_parse_array_unicode`).
    fn array(&self, start: usize, depth: usize) -> Result<(Json, usize), Error> {
        let mut items = Vec::new();
        let mut pos = self.skip(start);
        if self.at(pos) != Some(']') {
            loop {
                let (value, next) = self.scan(pos, depth)?;
                items.push(value);
                pos = self.skip(next);
                if self.at(pos) == Some(']') {
                    break;
                }
                if self.at(pos) != Some(',') {
                    return Err(Error::Fail("Expecting ',' delimiter", pos));
                }
                pos = self.skip(pos + 1);
            }
        }
        Ok((Json::Array(items), pos + 1))
    }
}

/// `json.loads(text)` (the same rules as Python 3.12's json.decoder and the C reader. BOM, trailing data, and the handling of NaN and Infinity are also the same. Only the nesting
/// depth is stopped at `MAX_DEPTH`). If unreadable, the JSONDecodeError message and position.
pub fn loads(text: &str) -> Result<Json, LoadError> {
    let reader = Reader {
        chars: text.chars().collect(),
    };
    if reader.at(0) == Some('\u{feff}') {
        return Err(reader.error("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0));
    }
    let (value, end) = reader.scan(reader.skip(0), 0).map_err(|err| match err {
        Error::Stop(pos) => reader.error("Expecting value", pos),
        Error::Fail(msg, pos) => reader.error(msg, pos),
    })?;
    let end = reader.skip(end);
    if end != reader.chars.len() {
        return Err(reader.error("Extra data", end));
    }
    Ok(value)
}

/// Whether `json.loads(text)` succeeds. If it does, the top-level kind; if not, the JSONDecodeError message and position (the same rules as `loads`).
pub fn loads_kind(text: &str) -> Result<Kind, LoadError> {
    loads(text).map(|value| match value {
        Json::Object(_) => Kind::Object,
        _ => Kind::Other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pyjson::dump::dumps_with;

    #[test]
    fn loads_matches_python_json() {
        // Written out from the answers of json.loads in .venv/bin/python (3.12) (the C scanner).
        // (string, the top-level kind that could be read, or the error (message, position, line, column)).
        type Case<'a> = (&'a str, Result<Kind, (&'a str, usize, usize, usize)>);
        let cases: &[Case] = &[
            (
                "{\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(ls:*)\"\n      \"Bash(pwd)\"\n    ]\n  }\n}\n",
                Err(("Expecting ',' delimiter", 61, 5, 7)),
            ),
            ("{\"hooks\": {}\n", Err(("Expecting ',' delimiter", 13, 2, 1))),
            ("[]\n", Ok(Kind::Other)),
            ("{}", Ok(Kind::Object)),
            ("", Err(("Expecting value", 0, 1, 1))),
            ("   ", Err(("Expecting value", 3, 1, 4))),
            (
                "{\"a\": 1,}",
                Err(("Expecting property name enclosed in double quotes", 8, 1, 9)),
            ),
            ("{\"a\" 1}", Err(("Expecting ':' delimiter", 5, 1, 6))),
            (
                "{a: 1}",
                Err(("Expecting property name enclosed in double quotes", 1, 1, 2)),
            ),
            ("[1, 2,]", Err(("Expecting value", 6, 1, 7))),
            ("[1 2]", Err(("Expecting ',' delimiter", 3, 1, 4))),
            ("\"abc", Err(("Unterminated string starting at", 0, 1, 1))),
            ("\"a\nb\"", Err(("Invalid control character at", 2, 1, 3))),
            ("\"\\q\"", Err(("Invalid \\escape", 1, 1, 2))),
            ("\"\\u12G4\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\uD83D\\uDE00\"", Ok(Kind::Other)),
            ("{\"a\": tru}", Err(("Expecting value", 6, 1, 7))),
            ("NaN", Ok(Kind::Other)),
            ("-Infinity", Ok(Kind::Other)),
            ("{\"a\": NaN}", Ok(Kind::Object)),
            ("1 2", Err(("Extra data", 2, 1, 3))),
            (
                "\u{feff}{}",
                Err(("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0, 1, 1)),
            ),
            ("{\"a\": [1, {\"b\": null}]} x", Err(("Extra data", 24, 1, 25))),
            ("{\"x\": \"\\u00e9\"}", Ok(Kind::Object)),
            ("[1.5e3, -0, 0.1]", Ok(Kind::Other)),
            ("{\"a\":1}\n\n", Ok(Kind::Object)),
            ("01", Err(("Extra data", 1, 1, 2))),
            ("-", Err(("Expecting value", 0, 1, 1))),
            ("{\"\u{e9}\": \"\u{fc}\"", Err(("Expecting ',' delimiter", 9, 1, 10))),
            ("\"\u{2028}\"", Ok(Kind::Other)),
            ("{\"a\": \"\t\"}", Err(("Invalid control character at", 7, 1, 8))),
            ("{\"a\": 1, \"b\": }", Err(("Expecting value", 14, 1, 15))),
            ("[", Err(("Expecting value", 1, 1, 2))),
            ("{", Err(("Expecting property name enclosed in double quotes", 1, 1, 2))),
            ("{\"a\"", Err(("Expecting ':' delimiter", 4, 1, 5))),
            ("{\"a\":", Err(("Expecting value", 5, 1, 6))),
            ("\"\\u\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\u123\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\u 123\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\u+123\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\u_123\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\u1_23\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\ux123\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\u12_3\"", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\u{663}", Err(("Expecting value", 0, 1, 1))),
            ("[\u{663}]", Err(("Expecting value", 1, 1, 2))),
            // A form where an unterminated string ends exactly at `\uXXXX` (the C reader stops before looking at the digits. Until it was aligned with sync's reader,
            // this answered Unterminated string).
            ("\"\\u1234", Err(("Invalid \\uXXXX escape", 2, 1, 3))),
            ("\"\\ud83d\\udc00", Err(("Invalid \\uXXXX escape", 8, 1, 9))),
            ("\"\\ud83d\\udc00x", Err(("Unterminated string starting at", 0, 1, 1))),
        ];
        for (text, want) in cases {
            let got = loads_kind(text).map_err(|err| (err.msg.clone(), err.pos, err.lineno, err.colno));
            let want = want.as_ref().map(|kind| match kind {
                Kind::Object => Kind::Object,
                Kind::Other => Kind::Other,
            });
            let want = want.map_err(|(msg, pos, lineno, colno)| (msg.to_string(), *pos, *lineno, *colno));
            assert_eq!(got, want, "{text:?}");
        }
    }

    // --- Checks of the order-preserving JSON ------------------------------------------

    #[test]
    fn load_error_text_matches_python() {
        // (body, the `str()` of the reason of Python 3.12's json.loads).
        let rows = [
            ("", "Expecting value: line 1 column 1 (char 0)"),
            (" ", "Expecting value: line 1 column 2 (char 1)"),
            (
                "{",
                "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)",
            ),
            ("[", "Expecting value: line 1 column 2 (char 1)"),
            ("{\"a\"", "Expecting ':' delimiter: line 1 column 5 (char 4)"),
            ("{\"a\":", "Expecting value: line 1 column 6 (char 5)"),
            ("{\"a\":1", "Expecting ',' delimiter: line 1 column 7 (char 6)"),
            (
                "{\"a\":1,",
                "Expecting property name enclosed in double quotes: line 1 column 8 (char 7)",
            ),
            (
                "{\"a\":1,}",
                "Expecting property name enclosed in double quotes: line 1 column 8 (char 7)",
            ),
            ("[1,]", "Expecting value: line 1 column 4 (char 3)"),
            ("[1", "Expecting ',' delimiter: line 1 column 3 (char 2)"),
            ("[1 2]", "Expecting ',' delimiter: line 1 column 4 (char 3)"),
            ("{\"a\" 1}", "Expecting ':' delimiter: line 1 column 6 (char 5)"),
            (
                "{a:1}",
                "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)",
            ),
            ("\"abc", "Unterminated string starting at: line 1 column 1 (char 0)"),
            ("\"a\\x\"", "Invalid \\escape: line 1 column 3 (char 2)"),
            ("\"a\\u12\"", "Invalid \\uXXXX escape: line 1 column 4 (char 3)"),
            ("\"a\\u12g4\"", "Invalid \\uXXXX escape: line 1 column 4 (char 3)"),
            ("\"a\u{1}\"", "Invalid control character at: line 1 column 3 (char 2)"),
            ("{} x", "Extra data: line 1 column 4 (char 3)"),
            ("1.", "Extra data: line 1 column 2 (char 1)"),
            ("-", "Expecting value: line 1 column 1 (char 0)"),
            ("tru", "Expecting value: line 1 column 1 (char 0)"),
            ("{\"a\":1}}", "Extra data: line 1 column 8 (char 7)"),
            (
                "\u{feff}{}",
                "Unexpected UTF-8 BOM (decode using utf-8-sig): line 1 column 1 (char 0)",
            ),
            ("[1,\n 2,\n x]", "Expecting value: line 3 column 2 (char 9)"),
            ("\"\\", "Unterminated string starting at: line 1 column 1 (char 0)"),
            ("01", "Extra data: line 1 column 2 (char 1)"),
            ("[-]", "Expecting value: line 1 column 2 (char 1)"),
            ("{\"a\":-}", "Expecting value: line 1 column 6 (char 5)"),
        ];
        for (text, want) in rows {
            assert_eq!(
                loads(text).err().map(|err| err.python_text()).as_deref(),
                Some(want),
                "{text:?}"
            );
        }
    }

    #[test]
    fn loads_then_dumps_matches_python() {
        // (body, Python's json.dumps(json.loads(body), ensure_ascii=False, indent=2)).
        let rows = [
            ("1e5", "100000.0"),
            ("1E+2", "100.0"),
            ("-0", "0"),
            ("-0.0", "-0.0"),
            ("1.5e-7", "1.5e-07"),
            ("123456789012345678901234567890", "123456789012345678901234567890"),
            ("-9223372036854775809", "-9223372036854775809"),
            ("9223372036854775807", "9223372036854775807"),
            ("NaN", "NaN"),
            ("-Infinity", "-Infinity"),
            ("1e400", "Infinity"),
            ("0.1", "0.1"),
            ("1e16", "1e+16"),
            ("1e15", "1000000000000000.0"),
            ("12345.678", "12345.678"),
            ("1e-5", "1e-05"),
            ("0.0001", "0.0001"),
            ("2.5e+20", "2.5e+20"),
            ("-1e-400", "-0.0"),
            ("[]", "[]"),
            ("{}", "{}"),
            (
                "\"\\u00e9\\ud83d\\ude00\\n\\u001f\\u007f\\t\\b\\f\\r\\\"\\\\\\/\"",
                "\"é😀\\n\\u001f\u{7f}\\t\\b\\f\\r\\\"\\\\/\"",
            ),
            (
                "{\"a\": {}, \"b\": [], \"c\": [1, {\"d\": null}], \"a\": 2}",
                "{\n  \"a\": 2,\n  \"b\": [],\n  \"c\": [\n    1,\n    {\n      \"d\": null\n    }\n  ]\n}",
            ),
            (
                " {\"x\" : [ true , false ] } ",
                "{\n  \"x\": [\n    true,\n    false\n  ]\n}",
            ),
        ];
        for (text, want) in rows {
            let value = loads(text).unwrap_or_else(|why| panic!("{text:?}: {why}"));
            assert_eq!(dumps_with(&value, Some(2), false), want, "{text:?}");
        }
        assert_eq!(
            loads("9223372036854775808"),
            Ok(Json::BigInt("9223372036854775808".to_string()))
        );
        assert_eq!(loads("-0"), Ok(Json::Int(0)));
    }

    // The depth limit. Example that fails: an array and an object 1 over the limit (the same message as Python's RecursionError. The position is the bracket where it stopped).
    // Example that passes: exactly the limit depth.
    #[test]
    fn loads_stops_at_max_depth() {
        let array = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let object = |depth: usize| format!("{}1{}", "{\"a\": ".repeat(depth), "}".repeat(depth));
        assert!(loads(&array(MAX_DEPTH)).is_ok());
        assert!(loads(&object(MAX_DEPTH)).is_ok());
        let err = loads(&array(MAX_DEPTH + 1)).unwrap_err();
        assert_eq!(
            (err.msg.as_str(), err.pos),
            (
                "maximum recursion depth exceeded while decoding a JSON array from a unicode string",
                MAX_DEPTH
            )
        );
        let err = loads(&object(MAX_DEPTH + 1)).unwrap_err();
        assert_eq!(
            (err.msg.as_str(), err.pos),
            (
                "maximum recursion depth exceeded while decoding a JSON object from a unicode string",
                MAX_DEPTH * 6
            )
        );
    }
}
