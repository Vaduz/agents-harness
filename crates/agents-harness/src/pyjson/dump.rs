//! The writer: the same strings as Python's `json.dump` (used for hook standard output, doctor's `--json`, the check's `--json`, and sync's `.claude/settings.json`).
//!
//! Origin: the comments name functions of CPython's Lib/json/encoder.py. The history does not show whether its source was followed; it is treated as if it was. Copyright (c) 2001, 2002, 2003, 2004, 2005, 2006, 2007, 2008, 2009, 2010, 2011, 2012, 2013, 2014, 2015, 2016, 2017, 2018, 2019, 2020, 2021, 2022, 2023 Python Software Foundation; All Rights Reserved. The PSF licence is in
//! `src/devtools/release_assets/license_texts/cpython-LICENSE`, and is shipped in each Release archive.
//!
//! - The default `json.dump(obj, fp)` (`dumps`) uses `, ` and `: ` as separators and writes characters outside ASCII as `\uXXXX` (outside the BMP as a pair of
//!   surrogates).
//! - With `indent` (`dumps_with`), separators become `,` plus a newline and indentation (an empty object and array are `{}` and `[]`). If `ensure_ascii` is
//!   false, only `"`, `\`, and control characters (0x00 to 0x1f) are escaped, and characters outside ASCII are written as they are.

use std::fmt::Write as _;

use super::value::Json;

/// `json.dumps(value)` (default arguments: ensure_ascii, separators `, ` and `: `).
pub fn dumps(value: &Json) -> String {
    dumps_with(value, None, true)
}

/// `json.dumps(value, indent=indent, ensure_ascii=ensure_ascii)`.
pub fn dumps_with(value: &Json, indent: Option<usize>, ensure_ascii: bool) -> String {
    let mut out = String::new();
    let style = Style {
        indent,
        ensure_ascii,
        compact: false,
    };
    write(value, &style, 0, &mut out);
    out
}

/// A TOML basic string (the same way of writing as a JSON string, with non-ASCII characters left as they are, is enough).
pub fn quoted(text: &str) -> String {
    dumps_with(&Json::str(text), None, false)
}

/// `json.dumps(value, ensure_ascii=ensure_ascii, separators=(",", ":"))` (compact, 1 line. Used by the restart record).
pub fn dumps_compact(value: &Json, ensure_ascii: bool) -> String {
    let mut out = String::new();
    let style = Style {
        indent: None,
        ensure_ascii,
        compact: true,
    };
    write(value, &style, 0, &mut out);
    out
}

/// Python's float repr (the shortest form that round-trips. An integer value gets `.0`).
pub fn float_repr(number: f64) -> String {
    if number.is_nan() {
        return "NaN".to_string();
    }
    if number.is_infinite() {
        return if number > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    let text = format!("{number:?}");
    // Rust writes the exponent as `1e16` and `1e-5`, and Python writes `1e+16` and `1e-05`.
    match text.split_once('e') {
        Some((mantissa, exponent)) => {
            let (sign, digits) = exponent
                .strip_prefix('-')
                .map_or(("+", exponent), |digits| ("-", digits));
            format!("{mantissa}e{sign}{digits:0>2}")
        }
        None => text,
    }
}

/// How to write (`indent`, `ensure_ascii`, whether to compact the separators).
struct Style {
    indent: Option<usize>,
    ensure_ascii: bool,
    /// `separators=(",", ":")`. If false, Python's default decided by whether there is indentation (`, ` and `: `; with indentation, `,` and `: `).
    compact: bool,
}

fn write(value: &Json, style: &Style, depth: usize, out: &mut String) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Json::Int(number) => out.push_str(&number.to_string()),
        Json::BigInt(text) => out.push_str(text),
        Json::Float(number) => out.push_str(&float_repr(*number)),
        Json::Str(text) => quote(text, style.ensure_ascii, out),
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                separate(index, style, depth + 1, out);
                write(item, style, depth + 1, out);
            }
            close(style.indent, depth, out);
            out.push(']');
        }
        Json::Object(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                separate(index, style, depth + 1, out);
                quote(key, style.ensure_ascii, out);
                out.push_str(if style.compact { ":" } else { ": " });
                write(item, style, depth + 1, out);
            }
            close(style.indent, depth, out);
            out.push('}');
        }
    }
}

/// The separator before an element (without indentation, `, ` from the 2nd (`,` if compact); with it, `,` from the 2nd, plus a newline and indentation each time).
fn separate(index: usize, style: &Style, depth: usize, out: &mut String) {
    match style.indent {
        None if index > 0 => out.push_str(if style.compact { "," } else { ", " }),
        None => {}
        Some(width) => {
            if index > 0 {
                out.push(',');
            }
            out.push('\n');
            out.push_str(&" ".repeat(width * depth));
        }
    }
}

/// The newline and indentation before the closing bracket (only when there is indentation).
fn close(indent: Option<usize>, depth: usize, out: &mut String) {
    if let Some(width) = indent {
        out.push('\n');
        out.push_str(&" ".repeat(width * depth));
    }
}

/// Python's `py_encode_basestring_ascii` (ensure_ascii. Escapes `[\\"]` and characters outside space to `~`) and
/// `py_encode_basestring` (escapes only `[\\"]` and control characters).
fn quote(text: &str, ensure_ascii: bool, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(ch),
            _ if !ensure_ascii && ch as u32 >= 0x20 => out.push(ch),
            _ => {
                let mut units = [0u16; 2];
                for unit in ch.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python_json_dump() {
        let value = Json::object(vec![
            ("a", Json::str("禁止\n\"x\"\u{7f}\u{1f600}")),
            ("b", Json::object(vec![("c", Json::str(""))])),
        ]);
        // python3 -c 'import json; print(json.dumps({"a": "禁止\n\"x\"\x7f\U0001F600", "b": {"c": ""}}))'
        let u = |hex: &str| format!("\\u{hex}");
        let want = format!(
            "{{\"a\": \"{}{}\\n\\\"x\\\"{}{}{}\", \"b\": {{\"c\": \"\"}}}}",
            u("7981"),
            u("6b62"),
            u("007f"),
            u("d83d"),
            u("de00")
        );
        assert_eq!(dumps(&value), want);
    }

    #[test]
    fn compact_matches_python() {
        // python3 -c 'import json; print(json.dumps({"mode": "resume", "requested": 1000, "requested_boot": 12.5,
        //   "root": "/x#y é", "by": [1, 2]}, ensure_ascii=False, separators=(",", ":")))'
        let value = Json::object(vec![
            ("mode", Json::str("resume")),
            ("requested", Json::Int(1000)),
            ("requested_boot", Json::Float(12.5)),
            ("root", Json::str("/x#y é")),
            ("by", Json::Array(vec![Json::Int(1), Json::Int(2)])),
        ]);
        assert_eq!(
            dumps_compact(&value, false),
            "{\"mode\":\"resume\",\"requested\":1000,\"requested_boot\":12.5,\"root\":\"/x#y é\",\"by\":[1,2]}"
        );
    }

    // python3 -c 'import json; print(json.dumps({"id": "T01", "evidence": {}, "list": [], "nested": {"b": 1,
    //   "a": ["x", None, True]}}, indent=2, ensure_ascii=False))'
    #[test]
    fn indent_matches_python() {
        let mut row = Json::obj();
        row.set("id", "T01")
            .set("evidence", Json::obj())
            .set("list", Json::Array(vec![]));
        let mut nested = Json::obj();
        nested
            .set("b", 1i64)
            .set("a", Json::Array(vec!["x".into(), Json::Null, true.into()]));
        row.set("nested", nested);
        let want = "{\n  \"id\": \"T01\",\n  \"evidence\": {},\n  \"list\": [],\n  \"nested\": {\n    \"b\": 1,\n    \"a\": [\n      \"x\",\n      null,\n      true\n    ]\n  }\n}";
        assert_eq!(dumps_with(&row, Some(2), false), want);
        // Without indentation, the default separators.
        assert_eq!(
            dumps_with(&Json::Array(vec![1i64.into(), Json::Null]), None, true),
            "[1, null]"
        );
    }

    // python3 -c 'import json; print(json.dumps("日本語\"\\\n\t\x01\x7f", ensure_ascii=False))'
    #[test]
    fn ensure_ascii_false_keeps_non_ascii() {
        let value = Json::Str("日本語\"\\\n\t\u{1}\u{7f}".to_string());
        assert_eq!(dumps_with(&value, None, false), "\"日本語\\\"\\\\\\n\\t\\u0001\u{7f}\"");
    }
}
