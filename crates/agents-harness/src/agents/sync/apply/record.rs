//! Rewriting the text of the record (`rewrite_record`, `rewrite_language`).
//!
//! The record keeps the other keys and the comments and rewrites only the `delivered` block and the `language` line (the
//! language of the delivered documents).

use std::fmt::Write as _;

use crate::pyjson::{self, value::Json};
use crate::{msg, pin, pytext};

/// The `delivered = [...]` block. A TOML basic string can be written the same way as a JSON string
/// (Python's `json.dumps(rel, ensure_ascii=False)`).
fn record_block(paths: &[String]) -> String {
    let mut rows = String::new();
    for rel in paths {
        let _ = writeln!(rows, "  {},", pyjson::dump::dumps_with(&Json::str(rel), None, false));
    }
    format!("{} = [\n{rows}]\n", pin::DELIVERED)
}

/// Whether a character is whitespace for Python's `str.strip()` (Rust's `char::is_whitespace` plus the separator
/// control characters U+001C to U+001F).
fn python_space(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// Replace only the `delivered` block in the body of the record. If there is no block, append it at the end.
///
/// The other keys and the comments are kept. The block ends at the first line of only `]` after the `delivered = [`
/// line. That is the only form sync writes, so any other form is not reinterpreted and it stops.
pub(in crate::agents::sync) fn rewrite_record(text: &str, paths: &[String]) -> Result<String, String> {
    let lines = pytext::splitlines_keepends(text);
    let head = format!("{} = [", pin::DELIVERED);
    let block = record_block(paths);
    let Some(start) = lines.iter().position(|line| line.starts_with(&head)) else {
        let prefix = if text.is_empty() || text.ends_with('\n') {
            text.to_string()
        } else {
            format!("{text}\n")
        };
        return Ok(format!("{prefix}{block}"));
    };
    let end = if lines[start].trim_end_matches(python_space).ends_with(']') {
        start
    } else {
        (start + 1..lines.len())
            .find(|&index| lines[index].trim_matches(python_space) == "]")
            .ok_or_else(|| {
                msg!(
                    "sync.record_unclosed",
                    "{pin_file} の {delivered} の一覧の終わりを読めない（書き換えずに終了する）",
                    pin_file = pin::PATH,
                    delivered = pin::DELIVERED
                )
            })?
    };
    Ok(format!(
        "{}{block}{}",
        lines[..start].concat(),
        lines[end + 1..].concat()
    ))
}

/// Replace only the `language` line in the body of the record. If there is no such line, add it before the `delivered`
/// block; if there is no block either, append it at the end.
///
/// The other lines and the comments are kept. Only the form sync writes (one line `language = "<language>"`) is
/// reinterpreted.
pub(super) fn rewrite_language(text: &str, code: &str) -> String {
    let line = format!(
        "{} = {}\n",
        pin::LANGUAGE,
        pyjson::dump::dumps_with(&Json::str(code), None, false)
    );
    let lines = pytext::splitlines_keepends(text);
    let is_key = |found: &str, key: &str| {
        found
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with('='))
    };
    if let Some(at) = lines.iter().position(|found| is_key(found, pin::LANGUAGE)) {
        return format!("{}{line}{}", lines[..at].concat(), lines[at + 1..].concat());
    }
    if let Some(at) = lines.iter().position(|found| is_key(found, pin::DELIVERED)) {
        return format!("{}{line}{}", lines[..at].concat(), lines[at..].concat());
    }
    let prefix = if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    };
    format!("{prefix}{line}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(items: &[&str]) -> Vec<String> {
        items.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn record_keeps_other_lines() {
        let text = "# 手で書いた説明\nnote = \"v9.9.9\"\n\ndelivered = [\n  \"a.txt\",\n]\n\nextra = \"x\"\n";
        assert_eq!(
            rewrite_record(text, &paths(&["b", "c\"d"])).unwrap(),
            "# 手で書いた説明\nnote = \"v9.9.9\"\n\ndelivered = [\n  \"b\",\n  \"c\\\"d\",\n]\n\nextra = \"x\"\n"
        );
        // A one-line block is also replaced. If there is no block, append it at the end (adding a newline first if it
        // does not end with one).
        assert_eq!(
            rewrite_record("delivered = []\nx = 1\n", &paths(&["a"])).unwrap(),
            "delivered = [\n  \"a\",\n]\nx = 1\n"
        );
        assert_eq!(
            rewrite_record("x = 1", &paths(&[])).unwrap(),
            "x = 1\ndelivered = [\n]\n"
        );
        // A failing example: a form whose block end cannot be read stops without rewriting.
        assert_eq!(
            rewrite_record("delivered = [\n  \"a\",\n", &paths(&["a"]))
                .err()
                .as_deref(),
            Some(".agents/harness/harness-pin.toml の delivered の一覧の終わりを読めない（書き換えずに終了する）")
        );
    }

    // Replace only the language line; if it is absent, add it before the delivered block.
    #[test]
    fn language_line_keeps_other_lines() {
        let text = "# 手で書いた説明\nlanguage = \"ja\"\n\ndelivered = [\n  \"a\",\n]\n";
        assert_eq!(
            rewrite_language(text, "en"),
            "# 手で書いた説明\nlanguage = \"en\"\n\ndelivered = [\n  \"a\",\n]\n"
        );
        assert_eq!(
            rewrite_language("# 頭\ndelivered = [\n]\n", "ja"),
            "# 頭\nlanguage = \"ja\"\ndelivered = [\n]\n"
        );
        assert_eq!(rewrite_language("x = 1", "en"), "x = 1\nlanguage = \"en\"\n");
        // Another key whose name starts with language is not replaced.
        assert_eq!(
            rewrite_language("languages = 1\n", "en"),
            "languages = 1\nlanguage = \"en\"\n"
        );
        let written: toml::Table = rewrite_language(text, "en").parse().unwrap();
        assert_eq!(pin::files::written_language(&written).as_deref(), Some("en"));
    }
}
