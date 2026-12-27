//! Where comments start in each language, and the paths in backticks inside comments.

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;

use super::char_at;
use super::rust::rust_comment_starts;
use crate::doc::check_docs::paths::path_tokens;

/// The part from character position `at` onward (`line[at:]`).
fn from_char(line: &str, at: usize) -> &str {
    line.char_indices().nth(at).map_or("", |(byte, _)| &line[byte..])
}

/// Reads one line of a language with `//` and `/* */`. Returns (the column where a comment starts, whether the line
/// ends inside a block). Does not look inside strings.
fn slash_comment_at(line: &str, in_block: bool) -> (Option<usize>, bool) {
    let chars: Vec<char> = line.chars().collect();
    let starts_with = |at: usize, pair: &str| {
        let mut pair = pair.chars();
        let (first, second) = (pair.next(), pair.next());
        chars.get(at).copied() == first && chars.get(at + 1).copied() == second
    };
    let mut in_block = in_block;
    let mut start = if in_block { Some(0) } else { None };
    let mut quote: Option<char> = None;
    let mut index = 0;
    while index < chars.len() {
        if in_block {
            if starts_with(index, "*/") {
                in_block = false;
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        let ch = chars[index];
        if let Some(open) = quote {
            if ch == '\\' {
                index += 2;
                continue;
            }
            if ch == open {
                quote = None;
            }
            index += 1;
            continue;
        }
        if matches!(ch, '\'' | '"' | '`') {
            quote = Some(ch);
            index += 1;
            continue;
        }
        if starts_with(index, "//") {
            return (Some(start.unwrap_or(index)), false);
        }
        if starts_with(index, "/*") {
            start.get_or_insert(index);
            in_block = true;
            index += 2;
            continue;
        }
        index += 1;
    }
    (start, in_block)
}

/// Whether `line` is the marker line that opens a copy of a subcommand's `-h` output in the dispatcher's comments:
/// `// harness <name> -h` (the form `help-comments` writes).
fn is_help_copy_marker(line: &str) -> bool {
    let Some(body) = line.trim().strip_prefix("// harness ") else {
        return false;
    };
    let Some(name) = body.strip_suffix(" -h") else {
        return false;
    };
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

/// `starts` without the lines of the copies of `-h` output (from a marker line to the end of the run of `//` lines).
/// The copy is the output of `-h` as it is, and `help-comments` checks it against the output, so it is not a comment that
/// someone wrote and the rules for written comments (an anchor on every document, the paths in backticks) do not apply.
/// The document references in it are still looked at as references from code, as they were in the string they are copied from.
fn without_help_copies(source: &str, mut starts: BTreeMap<usize, usize>) -> BTreeMap<usize, usize> {
    let mut in_copy = false;
    for (index, line) in source.split('\n').enumerate() {
        if is_help_copy_marker(line) {
            in_copy = true;
        } else if !line.trim_start().starts_with("//") {
            in_copy = false;
        }
        if in_copy {
            starts.remove(&(index + 1));
        }
    }
    starts
}

/// Line number → the column where a comment starts on that line. Lines without a comment are not included.
pub(super) fn comment_starts(rel: &str, source: &str) -> BTreeMap<usize, usize> {
    let mut out = BTreeMap::new();
    if rel.ends_with(".toml") {
        return source
            .split('\n')
            .enumerate()
            .map(|(index, _)| (index + 1, 0))
            .collect();
    }
    if rel.ends_with(".rs") {
        return without_help_copies(source, rust_comment_starts(source));
    }
    let hash_style = rel.ends_with(".py") || rel.ends_with(".sh");
    let slash_style = [".ts", ".tsx", ".mjs", ".cjs", ".js"]
        .iter()
        .any(|suffix| rel.ends_with(suffix));
    let mut in_doc: Option<&str> = None;
    let mut in_block = false;
    for (index, line) in source.split('\n').enumerate() {
        let number = index + 1;
        if hash_style {
            if let Some(quote) = in_doc {
                out.insert(number, 0);
                if line.contains(quote) {
                    in_doc = None;
                }
                continue;
            }
            match ["\"\"\"", "'''"].into_iter().find(|quote| line.contains(quote)) {
                Some(quote) => {
                    out.insert(number, 0);
                    if line.matches(quote).count() == 1 {
                        in_doc = Some(quote);
                    }
                }
                None => {
                    if let Some(at) = line.find('#') {
                        out.insert(number, char_at(line, at));
                    }
                }
            }
            continue;
        }
        if slash_style {
            let (at, block) = slash_comment_at(line, in_block);
            in_block = block;
            if let Some(at) = at {
                out.insert(number, at);
            }
        }
    }
    out
}

/// The path candidates enclosed in backticks inside code comments (in order of appearance, duplicates removed).
pub(super) fn extract_comment_paths(
    source: &str,
    extension_re: &Regex,
    starts: &BTreeMap<usize, usize>,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, line) in source.split('\n').enumerate() {
        let Some(at) = starts.get(&(index + 1)) else {
            continue;
        };
        for token in path_tokens(from_char(line, *at), extension_re) {
            if seen.insert(token.clone()) {
                out.push((index + 1, token));
            }
        }
    }
    out
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    /// The decision of where comments are itself (③ and ⑥ go through the same `comment_starts`). It does not misread
    /// `/*` and `//` inside strings.
    #[test]
    fn comment_starts_skip_strings() {
        let source = "const files = ['**/*.test.ts'];\n\
                      const real = 1;  // `a/b.ts` を見る\n\
                      const tpl = `a/b.ts`;\n\
                      const esc = 'it\\'s /* not */ a comment';\n\
                      const url = 'https://example.invalid/x';  // ここから\n\
                      /* 本当の block\n   の続き */\n\
                      const after = 3;\n";
        let lines: Vec<&str> = source.split('\n').collect();
        let got: Vec<(usize, &str)> = comment_starts("s.ts", source)
            .into_iter()
            .map(|(number, at)| (number, from_char(lines[number - 1], at)))
            .collect();
        assert_eq!(
            got,
            vec![
                (2, "// `a/b.ts` を見る"),
                (5, "// ここから"),
                (6, "/* 本当の block"),
                (7, "   の続き */")
            ]
        );
    }

    /// Languages with `#` also look at docstrings. A column is counted in characters.
    #[test]
    fn comment_starts_hash_style() {
        let source = "x = '日本' # 説明\n\"\"\"始まり\n中\n終わり\"\"\"\ny = 1\n";
        let got: Vec<(usize, usize)> = comment_starts("s.py", source).into_iter().collect();
        assert_eq!(got, vec![(1, 9), (2, 0), (3, 0), (4, 0)]);
    }

    /// A Rust source does not read `//` inside strings (including those that span lines and raw strings) and character
    /// literals as a comment. A lifetime is not a quotation, so a comment after it is picked up. Nesting of block
    /// comments is counted.
    #[test]
    fn comment_starts_rust() {
        let source = concat!(
            "fn f<'a>(x: &'a str) -> char { '/' } // 説明\n",
            "const URL: &str = \"https://example.invalid/x\"; // 後ろ\n",
            "const LONG: &str = \"1 行目\n",
            "// 文字列の中\n",
            "\"; let q = '\\''; // 閉じた後\n",
            "let raw = r#\"a \"// b\" c\"#; let s = 1;\n",
            "/* 外 /* 内 */ まだ外\n",
            "続き */ let t = 2;\n",
            "let u = 3;\n",
        );
        let lines: Vec<&str> = source.split('\n').collect();
        let got: Vec<(usize, &str)> = comment_starts("s.rs", source)
            .into_iter()
            .map(|(number, at)| (number, from_char(lines[number - 1], at)))
            .collect();
        assert_eq!(
            got,
            vec![
                (1, "// 説明"),
                (2, "// 後ろ"),
                (5, "// 閉じた後"),
                (7, "/* 外 /* 内 */ まだ外"),
                (8, "続き */ let t = 2;"),
            ]
        );
    }

    /// The copy of `-h` output in the dispatcher's comments is not a comment that someone wrote: a document without an anchor
    /// in it is not a `no-anchor` problem, while the same line in a comment that someone wrote is. The line after the run of
    /// `//` lines is not part of the copy.
    #[test]
    fn help_copies_are_not_comments() {
        let source = "// 書いたコメント docs/a.md\n\
                      // harness x -h\n\
                      // 写し docs/a.md\n\
                      //\n\
                      // 写し docs/a.md\n\
                      \"x\" => Some(()),  // docs/a.md\n\
                      // 次のコメント docs/a.md\n";
        let starts = comment_starts("src/cli.rs", source);
        assert_eq!(starts.keys().copied().collect::<Vec<_>>(), vec![1, 6, 7]);
        for (line, want) in [
            ("// harness x -h", true),
            ("        // harness lint-x2 -h", true),
            ("// harness  -h", false),
            ("// harness X -h", false),
            ("// harness x -h (en)", false),
            ("// 写し harness x -h", false),
        ] {
            assert_eq!(is_help_copy_marker(line), want, "{line}");
        }
    }
}
