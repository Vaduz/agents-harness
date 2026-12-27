//! Reading a Rust source for the scan of the document references: where comments start, and the items that exist only
//! for tests. The lexemes (strings, raw strings, characters and comments) are read by `crate::rustlex`, the same as the
//! other readers of Rust source.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::rustlex::{Lexeme, lexeme_at};

/// The body with the test-only items of the Rust source (an item with `#[cfg(test)]`, such as `mod tests`, a test-only
/// `static` or `fn`, and a test-only statement) removed. Each removed line is left as an empty line, so the numbers of
/// the remaining lines do not change. Items after a test-only item are still scanned. Tests write fictitious document
/// names (the same reason as `is_test_source` removing test files).
pub fn without_unit_tests<'a>(rel: &str, body: &'a str) -> Cow<'a, str> {
    if !rel.ends_with(".rs") {
        return Cow::Borrowed(body);
    }
    let test_only = test_only_lines(body);
    if !test_only.contains(&true) {
        return Cow::Borrowed(body);
    }
    let kept: Vec<&str> = body
        .split('\n')
        .zip(&test_only)
        .map(|(line, &gone)| if gone { "" } else { line })
        .collect();
    Cow::Owned(kept.join("\n"))
}

/// The start of a line that begins in code at `pos` (a line that begins inside a string or a block comment is not
/// checked): the line that is only `#[cfg(test)]` starts a test-only item at the nesting depth `depth`. Pushes whether
/// the line belongs to a test-only item.
fn start_line(chars: &[char], pos: usize, item_depth: &mut Option<usize>, depth: usize, out: &mut Vec<bool>) {
    let text: String = chars[pos..].iter().take_while(|ch| **ch != '\n').collect();
    if item_depth.is_none() && text.trim() == "#[cfg(test)]" {
        *item_depth = Some(depth);
    }
    out.push(item_depth.is_some());
}

/// Per line of a Rust source (split by `\n`), whether it belongs to a test-only item. An item starts at a line that is
/// only `#[cfg(test)]` and ends at the first `;`, or the first `}` that closes a brace, at the nesting depth where the
/// attribute was. Strings, raw strings, characters and comments are read by the same lexemes as
/// `rust_comment_starts` (`crate::rustlex`), so a brace inside them is not counted. An item that does not end runs to
/// the end of the file.
fn test_only_lines(source: &str) -> Vec<bool> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut item_depth: Option<usize> = None;
    start_line(&chars, 0, &mut item_depth, depth, &mut out);
    let mut pos = 0;
    while pos < chars.len() {
        let ch = chars[pos];
        if ch == '\n' {
            pos += 1;
            start_line(&chars, pos, &mut item_depth, depth, &mut out);
            continue;
        }
        let mut lines = 0;
        if let Some(lexeme) = lexeme_at(&chars, pos, &mut lines) {
            // The lines a lexeme spans start inside it, and the item does not change inside it.
            out.extend(std::iter::repeat_n(item_depth.is_some(), lines));
            pos = lexeme.end();
            continue;
        }
        match ch {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if matches!(ch, ';' | '}') && item_depth == Some(depth) {
            item_depth = None;
        }
        pos += 1;
    }
    out
}

/// For a Rust source, line number → the column where a comment starts on that line. Strings are followed across lines,
/// and the inside of raw strings and character literals (`'x'`, `'\n'`) is not looked at. A lifetime (`'a`) is not read
/// as a quotation. Nesting of block comments is counted. A line that starts inside a block comment is a comment from
/// column 0. The lexemes are read by `crate::rustlex`.
pub(super) fn rust_comment_starts(source: &str) -> BTreeMap<usize, usize> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = BTreeMap::new();
    let mut line = 1;
    let mut line_start = 0;
    let mut pos = 0;
    while pos < chars.len() {
        if chars[pos] == '\n' {
            line += 1;
            pos += 1;
            line_start = pos;
            continue;
        }
        let first = line;
        let Some(lexeme) = lexeme_at(&chars, pos, &mut line) else {
            pos += 1;
            continue;
        };
        let end = lexeme.end();
        if matches!(lexeme, Lexeme::Comment { .. }) {
            out.entry(first).or_insert(pos - line_start);
            for inner in first + 1..=line {
                out.insert(inner, 0);
            }
        }
        if line > first {
            line_start = chars[pos..end]
                .iter()
                .rposition(|ch| *ch == '\n')
                .map_or(line_start, |at| pos + at + 1);
        }
        pos = end;
    }
    out
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    /// Every prefix of a raw string (`r`, `br`, `cr`), with 0 to 2 `#`, is one string for the comment starts: a `//` and
    /// a `/*` inside it start no comment, a `"` inside it (shorter than its closing) does not end it, and the same
    /// symbols after it do start comments. Failing example before the fix: `cr` was not read as a raw string, so the
    /// `"` inside ended it.
    #[test]
    fn raw_strings_of_every_prefix_hide_comment_starts() {
        for prefix in ["r", "br", "cr"] {
            for hashes in 0..=2 {
                let h = "#".repeat(hashes);
                // A `"` inside is shorter than the closing only when there is a `#`.
                let quote = if hashes == 0 { "" } else { "\"b" };
                let head = format!("let a = {prefix}{h}\"a{quote} // x /* y ");
                let string_len = head.chars().count();
                let source = format!("{head}\"{h}; // real\nlet b = 1; /* tail");
                let starts = rust_comment_starts(&source);
                assert_eq!(
                    starts,
                    BTreeMap::from([(1, string_len + hashes + 3), (2, 11)]),
                    "{source}"
                );
            }
        }
    }

    /// The comment starts of the other lexemes: a lifetime and a character literal hide nothing, a block comment that
    /// nests and spans lines is a comment from column 0 on the lines after the first, and a line comment inside a
    /// block comment adds nothing.
    #[test]
    fn comment_starts_of_the_other_lexemes() {
        let source =
            "fn f<'a>(c: char) { c == '/'; } // one\nlet s = \"//\"; /* a\n/* b */ // c\n*/ let x = 1; // two\n";
        assert_eq!(
            rust_comment_starts(source),
            BTreeMap::from([(1, 32), (2, 14), (3, 0), (4, 0)])
        );
    }

    /// The braces in a raw string of every prefix (`r`, `br`, `cr`), with 0 to 2 `#`, do not end a test-only item, and
    /// the same braces outside a string do.
    #[test]
    fn braces_in_raw_strings_of_every_prefix_do_not_end_an_item() {
        for prefix in ["r", "br", "cr"] {
            for hashes in 0..=2 {
                let h = "#".repeat(hashes);
                // A `"` inside is shorter than the closing only when there is a `#`.
                let quote = if hashes == 0 { "" } else { "\"x" };
                let inside = format!(
                    "#[cfg(test)]\nfn f() {{\n    let a = {prefix}{h}\"}}{quote}\"{h};\n}}\n// kept docs/a.md\n"
                );
                assert_eq!(
                    without_unit_tests("src/a.rs", &inside),
                    "\n\n\n\n// kept docs/a.md\n",
                    "{inside}"
                );
                let outside = "#[cfg(test)]\nfn f() {}\n// kept docs/a.md\n";
                assert_eq!(without_unit_tests("src/a.rs", outside), "\n\n// kept docs/a.md\n");
            }
        }
    }

    /// The Rust test-only items (`#[cfg(test)]`) are not scanned, and the rest of the body is, wherever the attribute is.
    /// Each removed line stays as an empty line, so line numbers do not change. Other languages are kept as they are.
    #[test]
    fn test_only_items_are_cut_from_rust_sources() {
        let cut = |body: &str| without_unit_tests("src/a.rs", body).to_string();
        // Passing examples: no attribute, and other languages.
        assert_eq!(cut("fn g() {}\n"), "fn g() {}\n");
        let tests = "// 本体 docs/a.md\nfn f() {}\n\n#[cfg(test)]\nmod tests {\n    // 架空 x.md\n}\n";
        assert_eq!(without_unit_tests("src/a.py", tests), tests);
        // The test module at the end.
        assert_eq!(cut(tests), "// 本体 docs/a.md\nfn f() {}\n\n\n\n\n\n");
        // A test-only static before the body: the body after it is kept.
        let before = "#[cfg(test)]\nstatic X: u8 = {\n    1\n};\n// 本体 docs/a.md\nfn f() {}\n";
        assert_eq!(cut(before), "\n\n\n\n// 本体 docs/a.md\nfn f() {}\n");
        // An indented attribute (a statement in a function), and a one-line item.
        let inner = "fn f() {\n    #[cfg(test)]\n    if x {\n        y();\n    }\n    // 本体 docs/a.md\n}\n\
                     #[cfg(test)]\nuse a::b;\n// 本体 docs/b.md\n";
        assert_eq!(
            cut(inner),
            "fn f() {\n\n\n\n\n    // 本体 docs/a.md\n}\n\n\n// 本体 docs/b.md\n"
        );
        // A test module in the middle, with other attributes between: the items after it are kept.
        let middle =
            "#[cfg(test)]\n#[allow(dead_code)]\nmod tests {\n    // 架空 x.md\n}\n// 本体 docs/a.md\nfn f() {}\n";
        assert_eq!(cut(middle), "\n\n\n\n\n// 本体 docs/a.md\nfn f() {}\n");
        // Braces inside a raw string (even at column 0), a string, a character and a comment do not end the item.
        let braces = "#[cfg(test)]\nmod tests {\n    const C: &str = r#\"\n}\n\"#;\n    fn f() { let _ = (\"}\", '}'); } // }\n}\n\
                      // 本体 docs/a.md\n";
        assert_eq!(cut(braces), "\n\n\n\n\n\n\n// 本体 docs/a.md\n");
        // An item that does not end runs to the end of the file.
        assert_eq!(
            cut("// 本体 docs/a.md\n#[cfg(test)]\nfn f() {\n"),
            "// 本体 docs/a.md\n\n\n"
        );
        // An attribute that is not only `#[cfg(test)]` is not a test-only item.
        assert_eq!(cut("#[cfg(not(test))]\nfn f() {}\n"), "#[cfg(not(test))]\nfn f() {}\n");
    }

    /// The body is scanned and the test-only item is not, wherever `#[cfg(test)]` is in the file (a test-only `static`
    /// before the body, an indented statement, and a test module in the middle). Failing examples before the fix: the
    /// scan stopped at the first `#[cfg(test)]` line.
    #[test]
    fn body_after_a_test_only_item_is_scanned() {
        for (body, scanned, skipped) in [
            (
                "#[cfg(test)]\nstatic X: u8 = 1;\nfn f() {} // docs/a.md\n",
                "docs/a.md",
                "static X",
            ),
            (
                "fn f() {\n    #[cfg(test)]\n    g();\n    h(); // docs/a.md\n}\n",
                "docs/a.md",
                "g();",
            ),
            (
                "#[cfg(test)]\nmod tests {\n    // x.md\n}\nfn f() {} // docs/a.md\n",
                "docs/a.md",
                "x.md",
            ),
            (
                "fn f() {} // docs/a.md\n#[cfg(test)]\nmod tests {\n    // x.md\n}\n",
                "docs/a.md",
                "x.md",
            ),
        ] {
            let cut = without_unit_tests("src/a.rs", body);
            assert!(cut.contains(scanned), "{body}");
            assert!(!cut.contains(skipped), "{body}");
        }
    }
}
