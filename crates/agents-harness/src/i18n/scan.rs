//! Scanning of the message markers (`msg!`, `msg_in!`) (→ docs/decisions/i18n.md#文面は-msg-の印と英語の訳の表で持ち自己検査が欠けと古さを止める). Used by the self-check (`super::audit`) and by the table of
//! hook message translations that doctor's T08 reads (`crate::i18n::lexer`).
//!
//! Collects marker calls from `.rs` sources and reads the key, the Japanese text, and the names of the interpolations passed.
//!
//! - The key and the Japanese text (the 1st and 2nd arguments of `msg!`, the 2nd and 3rd arguments of `msg_in!`) must be string literals (not raw
//!   ones). The 1st argument of `msg_in!` (the language) is an identifier or a path.
//! - The arguments after the text are a sequence of `name = value` (the macro's form; a trailing `,` is allowed). A value is read as one up to a `,` or `)` at
//!   depth 0, skipping the depth of brackets (`()`, `[]`, `{}`), string and character literals, and comments. An argument that does not start with `name =`
//!   is returned as unreadable (a value that has a `,` at depth 0, such as the argument list of a closure not enclosed in brackets, also falls here).
//!
//! The way string literals and comments are read is `crate::rustlex`, the same as the hook string table
//! (`crate::i18n::lexer`) and the scan of the document references in the code.

use std::collections::BTreeSet;

use crate::rustlex::{escaped_body, ident_char, lexeme_at};

/// One marker call.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub file: String,
    pub line: usize,
    pub key: String,
    /// The Japanese text (the value with escapes resolved; what the macro receives).
    pub ja: String,
    /// The names of the interpolations passed (the names in `name = value`).
    pub names: BTreeSet<String>,
}

/// Collects the marker calls in a source. Returns (calls, reasons for unreadable ones).
pub fn calls(file: &str, source: &str) -> (Vec<Call>, Vec<String>) {
    let chars: Vec<char> = source.chars().collect();
    let len = chars.len();
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let mut line = 1;
    let mut pos = 0;
    while pos < len {
        if chars[pos] == '\n' {
            line += 1;
            pos += 1;
        } else if let Some(lexeme) = lexeme_at(&chars, pos, &mut line) {
            pos = lexeme.end();
        } else if let Some((name, with_lang)) = mark_at(&chars, pos) {
            let start = line;
            let width = name.chars().count();
            let unreadable = |why: String| format!("{file}:{start}: {name} を読めない（{why}）");
            match invocation(&chars, pos + width, with_lang, &mut line) {
                Ok(Invocation { key, ja, end }) => {
                    // Markers inside interpolation values (`x = msg!(…)`) are also counted, so the scan continues from after the text (lines of the value are counted
                    // by the copy of the lookahead).
                    let mut ahead = line;
                    match named_args(&chars, end, &mut ahead) {
                        Ok(names) => found.push(Call {
                            file: file.to_string(),
                            line: start,
                            key,
                            ja,
                            names,
                        }),
                        Err(why) => problems.push(unreadable(why)),
                    }
                    pos = end;
                }
                Err(why) => {
                    problems.push(unreadable(why));
                    pos += width;
                }
            }
        } else {
            pos += 1;
        }
    }
    (found, problems)
}

/// The name of a message marker, and whether it has a language argument at the head.
const MARKS: [(&str, bool); 2] = [("msg!", false), ("msg_in!", true)];

/// If a message marker (`msg!`, `msg_in!`) starts at `pos`, its name, and whether it has a language argument at the head.
fn mark_at(chars: &[char], pos: usize) -> Option<(&'static str, bool)> {
    if pos > 0 && ident_char(chars[pos - 1]) {
        return None;
    }
    MARKS.into_iter().find(|(name, _)| {
        name.chars()
            .enumerate()
            .all(|(at, ch)| chars.get(pos + at) == Some(&ch))
    })
}

/// What a message marker holds: the key, the Japanese text, and the position after reading.
struct Invocation {
    key: String,
    ja: String,
    end: usize,
}

/// Reads, from after the `!` of the marker, the `(` and the two string literals (after the language argument for `msg_in!`).
/// The language argument is limited to an identifier or a path (`lang`, `Lang::En`, `self.lang`).
fn invocation(chars: &[char], from: usize, with_lang: bool, line: &mut usize) -> Result<Invocation, String> {
    let mut pos = skip_space(chars, from, line);
    if chars.get(pos) != Some(&'(') {
        return Err("( で始まらない".to_string());
    }
    pos = skip_space(chars, pos + 1, line);
    let (first, second) = if with_lang {
        let start = pos;
        while pos < chars.len() && (ident_char(chars[pos]) || chars[pos] == ':' || chars[pos] == '.') {
            pos += 1;
        }
        if pos == start {
            return Err("言語の引数が識別子かパスでない".to_string());
        }
        pos = skip_space(chars, pos, line);
        if chars.get(pos) != Some(&',') {
            return Err("言語の引数が識別子かパスでない".to_string());
        }
        pos = skip_space(chars, pos + 1, line);
        ("第 2 引数", "第 3 引数")
    } else {
        ("第 1 引数", "第 2 引数")
    };
    let (key, end) = literal(chars, pos, line).ok_or(format!("{first}が文字列リテラルでない"))?;
    pos = skip_space(chars, end, line);
    if chars.get(pos) != Some(&',') {
        return Err(format!("{first}の後に , が無い"));
    }
    pos = skip_space(chars, pos + 1, line);
    let (ja, end) = literal(chars, pos, line).ok_or(format!("{second}が文字列リテラルでない"))?;
    Ok(Invocation {
        key: unescape(&key)?,
        ja: unescape(&ja)?,
        end,
    })
}

/// Reads the sequence `, name = value` after the Japanese text, up to the closing `)` (a trailing `,` is allowed). Returns the set of names.
fn named_args(chars: &[char], from: usize, line: &mut usize) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    let mut pos = skip_space(chars, from, line);
    loop {
        match chars.get(pos) {
            Some(')') => return Ok(names),
            Some(',') => pos = skip_space(chars, pos + 1, line),
            _ => return Err("文面の後が , か ) でない".to_string()),
        }
        if chars.get(pos) == Some(&')') {
            return Ok(names);
        }
        let start = pos;
        while pos < chars.len() && ident_char(chars[pos]) {
            pos += 1;
        }
        let name: String = chars[start..pos].iter().collect();
        pos = skip_space(chars, pos, line);
        if name.is_empty() || chars.get(pos) != Some(&'=') || chars.get(pos + 1) == Some(&'=') {
            return Err("文面の後の引数が 名前 = 値 の形でない".to_string());
        }
        names.insert(name);
        pos = value_end(chars, pos + 1, line)?;
    }
}

/// The end of an interpolation value (the position of a `,` or `)` at depth 0).
fn value_end(chars: &[char], mut pos: usize, line: &mut usize) -> Result<usize, String> {
    let mut depth = 0usize;
    while pos < chars.len() {
        if let Some(lexeme) = lexeme_at(chars, pos, line) {
            pos = lexeme.end();
            continue;
        }
        match chars[pos] {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth > 0 => depth -= 1,
            ',' | ')' if depth == 0 => return Ok(pos),
            '\n' => *line += 1,
            _ => {}
        }
        pos += 1;
    }
    Err("閉じの ) が無い".to_string())
}

fn skip_space(chars: &[char], mut pos: usize, line: &mut usize) -> usize {
    while pos < chars.len() && chars[pos].is_whitespace() {
        if chars[pos] == '\n' {
            *line += 1;
        }
        pos += 1;
    }
    pos
}

/// A non-raw string literal starting at `pos`. Returns (the content as written in the source, the position after the closing).
fn literal(chars: &[char], pos: usize, line: &mut usize) -> Option<(String, usize)> {
    (chars.get(pos) == Some(&'"')).then(|| escaped_body(chars, pos + 1, line))
}

/// Resolves the escapes in the content of a string written in the source (the line-end `\` continuation has already been handled by the scan).
fn unescape(written: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = written.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some(ch @ ('\\' | '"' | '\'')) => out.push(ch),
            Some('x') => {
                let hex: String = chars.by_ref().take(2).collect();
                let code = u8::from_str_radix(&hex, 16).map_err(|_| format!("\\x{hex} を読めない"))?;
                out.push(char::from(code));
            }
            Some('u') => {
                let body: String = chars.by_ref().take_while(|ch| *ch != '}').collect();
                let code = body
                    .strip_prefix('{')
                    .and_then(|hex| u32::from_str_radix(&hex.replace('_', ""), 16).ok())
                    .and_then(char::from_u32)
                    .ok_or_else(|| format!("\\u{body}}} を読めない"))?;
                out.push(code);
            }
            other => {
                return Err(format!("知らない escape \\{}", other.map_or_default(String::from)));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(std::string::ToString::to_string).collect()
    }

    const CODE: &str = r#"
fn f(name: &str) -> String {
    // msg!("comment.ignored", "コメントの中は数えない")
    let _ = "msg!(\"string.ignored\", \"文字列の中も数えない\")";
    msg!("cli.unknown_command", "知らない下位コマンド: {name}", name = name)
}
"#;

    #[test]
    fn calls_read_literals_outside_comments_and_strings() {
        let (found, problems) = calls("src/x.rs", CODE);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            found,
            [Call {
                file: "src/x.rs".to_string(),
                line: 5,
                key: "cli.unknown_command".to_string(),
                ja: "知らない下位コマンド: {name}".to_string(),
                names: names(&["name"]),
            }]
        );
        // A line-end `\` continuation and escapes are read as the value the macro receives.
        let (found, _) = calls("a.rs", "msg!(\n  \"a.b\",\n  \"一行目\\n\\\n   二行目 \\u{3042}\"\n)");
        assert_eq!(found[0].ja, "一行目\n二行目 あ");
        assert_eq!(found[0].line, 1);
    }

    // Failing examples: arguments that are not literals. The passing example is CODE above.
    #[test]
    fn non_literal_arguments_fail() {
        for text in [
            "msg!(KEY, \"日本語\")",
            "msg!(\"a.b\", JA)",
            "msg!(\"a.b\", r\"日本語\")",
        ] {
            let (found, problems) = calls("a.rs", text);
            assert!(found.is_empty(), "{text}");
            assert_eq!(problems.len(), 1, "{text}");
        }
    }

    // msg_in! skips the language argument and reads the key and the Japanese text the same as msg!.
    #[test]
    fn msg_in_reads_after_the_language() {
        // Passing examples: language as an identifier, a path, or a field.
        for (text, line) in [
            ("msg_in!(lang, \"a.b\", \"日本語 {x}\", x = 1)", 1),
            (
                "crate::msg_in!(\n  Lang::En,\n  \"a.b\",\n  \"日本語 {x}\",\n  x = 1,\n)",
                1,
            ),
            ("let s = msg_in!(self.lang , \"a.b\" , \"日本語 {x}\" , x = 1);", 1),
        ] {
            let (found, problems) = calls("a.rs", text);
            assert!(problems.is_empty(), "{text}: {problems:?}");
            assert_eq!(
                found,
                [Call {
                    file: "a.rs".to_string(),
                    line,
                    key: "a.b".to_string(),
                    ja: "日本語 {x}".to_string(),
                    names: names(&["x"]),
                }],
                "{text}"
            );
        }
        // Failing examples: a language argument that is a call or a literal, no language argument, a key that is not a literal.
        for text in [
            "msg_in!(lang(), \"a.b\", \"日本語\")",
            "msg_in!(\"en\", \"a.b\", \"日本語\")",
            "msg_in!(\"a.b\", \"日本語\")",
            "msg_in!(lang, KEY, \"日本語\")",
            "msg_in!(lang, \"a.b\", JA)",
        ] {
            let (found, problems) = calls("a.rs", text);
            assert!(found.is_empty(), "{text}");
            assert_eq!(problems.len(), 1, "{text}: {problems:?}");
            assert!(problems[0].contains("msg_in! を読めない"), "{problems:?}");
        }
        // Another macro whose name partly matches is not counted.
        let (found, problems) = calls("a.rs", "my_msg_in!(x, \"a.b\", \"c\"); xmsg!(\"a.b\", \"c\")");
        assert!(found.is_empty() && problems.is_empty(), "{found:?} {problems:?}");
    }

    // Reads the interpolation `name = value` up to the closing `)`. A `,` or `)` inside a value is not counted as a separator if it is inside
    // brackets, a string or character literal, or a comment.
    #[test]
    fn named_arguments_are_read_to_the_closing_paren() {
        // Passing examples: no interpolation, a trailing `,`, brackets, strings, characters, and comments inside a value, multiple lines.
        for (text, want) in [
            ("msg!(\"a.b\", \"x\")", &[][..]),
            ("msg!(\"a.b\", \"x\",)", &[]),
            ("msg!(\"a.b\", \"{a}\", a = 1,)", &["a"]),
            ("msg!(\"a.b\", \"{a}{b}\", a = f(x, y), b = [1, 2].len())", &["a", "b"]),
            ("msg!(\"a.b\", \"{a}{b}\", a = g(\",)\"), b = ',')", &["a", "b"]),
            (
                "msg!(\"a.b\", \"{a}{b}\", a = h(/* , ) */ 1), b = { let v = (1, 2); v.0 })",
                &["a", "b"],
            ),
            (
                "msg!(\n  \"a.b\",\n  \"{a}{b}\",\n  a = x // , b = y\n  ,\n  b = r#\"q,\"#,\n)",
                &["a", "b"],
            ),
            (
                "msg!(\"a.b\", \"{a}\", a = list.iter().map(|(k, v)| k + v).sum::<u32>())",
                &["a"],
            ),
        ] {
            let (found, problems) = calls("a.rs", text);
            assert!(problems.is_empty(), "{text}: {problems:?}");
            assert_eq!(found.len(), 1, "{text}");
            assert_eq!(found[0].names, names(want), "{text}");
        }
        // Lines after crossing a value, and markers inside a value (nested msg!), are also counted.
        let (found, problems) = calls(
            "a.rs",
            "msg!(\"a.b\", \"{a}\",\n a = (1,\n 2).0);\nmsg!(\"c.d\", \"{e}\", e = msg!(\"f.g\", \"{h}\",\n h = 1));\nmsg!(\"i.j\", \"x\")",
        );
        assert!(problems.is_empty(), "{problems:?}");
        let places: Vec<(&str, usize, BTreeSet<String>)> = found
            .iter()
            .map(|call| (call.key.as_str(), call.line, call.names.clone()))
            .collect();
        assert_eq!(
            places,
            [
                ("a.b", 1, names(&["a"])),
                ("c.d", 4, names(&["e"])),
                ("f.g", 4, names(&["h"])),
                ("i.j", 6, names(&[])),
            ]
        );
        // Failing examples: a value without a name, `==`, a call without a closing, the argument list of a closure not enclosed in brackets.
        for text in [
            "msg!(\"a.b\", \"{a}\", a)",
            "msg!(\"a.b\", \"{a}\", 1 + 2)",
            "msg!(\"a.b\", \"{a}\", a == 1)",
            "msg!(\"a.b\", \"{a}\", a = f(1",
            "msg!(\"a.b\", \"{a}\", a = |x, y| x + y)",
            "msg!(\"a.b\", \"{a}\" a = 1)",
        ] {
            let (found, problems) = calls("a.rs", text);
            assert!(found.is_empty(), "{text}: {found:?}");
            assert_eq!(problems.len(), 1, "{text}: {problems:?}");
            assert!(problems[0].contains("msg! を読めない"), "{problems:?}");
        }
    }

    // A marker inside a raw string of every prefix (`r`, `br`, `cr`), with 0 to 2 `#`, is not a call, and the marker
    // after the string is. The `"` and `//` inside the string do not end the string or start a comment.
    #[test]
    fn markers_inside_raw_strings_of_every_prefix_are_not_calls() {
        for prefix in ["r", "br", "cr"] {
            for hashes in 0..=2 {
                let h = "#".repeat(hashes);
                let quote = if hashes == 0 { "" } else { "\"b" };
                let source = format!(
                    "let a = {prefix}{h}\"{quote} // msg!(\"in.raw\", \"中\") \"{h};\nmsg!(\"out.side\", \"外\");\n"
                );
                let (found, problems) = calls("a.rs", &source);
                assert!(problems.is_empty(), "{source}: {problems:?}");
                let keys: Vec<(&str, usize)> = found.iter().map(|call| (call.key.as_str(), call.line)).collect();
                assert_eq!(keys, [("out.side", 2)], "{source}");
            }
        }
    }
}
