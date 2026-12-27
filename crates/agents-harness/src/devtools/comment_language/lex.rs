//! The comments of one source text, by language. Only where each comment begins and ends is decided here; strings are
//! skipped so that a `//` or `#` inside one is not taken for a comment. Rust uses the crate's lexeme reader
//! (`rustlex`).

use crate::rustlex::{self, Lexeme};

/// One line of a comment, without its marker.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Line {
    /// The line number, from 1.
    pub line: usize,
    /// Whether nothing but blanks stands before the comment on its line. Full lines that follow one another form one
    /// block.
    pub full: bool,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Language {
    Rust,
    TypeScript,
    Toml,
    Yaml,
}

impl Language {
    pub(super) fn of(rel: &str) -> Option<Self> {
        match rel.rsplit_once('.')?.1 {
            "rs" => Some(Self::Rust),
            "ts" => Some(Self::TypeScript),
            "toml" => Some(Self::Toml),
            "yml" | "yaml" => Some(Self::Yaml),
            _ => None,
        }
    }
}

pub(super) fn comments(language: Language, source: &str) -> Vec<Line> {
    if language == Language::Yaml {
        return yaml(source);
    }
    let chars: Vec<char> = source.chars().collect();
    let spans = match language {
        Language::Rust => rust_spans(&chars),
        Language::TypeScript => typescript_spans(&chars),
        _ => toml_spans(&chars),
    };
    lines_of(&chars, &spans)
}

/// A comment as (start, end) positions in the text, the marker included.
type Span = (usize, usize);

/// Splits the spans into lines and removes the markers (`//`, `///`, `//!`, `/*`, `*/`, a leading `*`, `#`).
fn lines_of(chars: &[char], spans: &[Span]) -> Vec<Line> {
    let mut out = Vec::new();
    let (mut line, mut at) = (1, 0);
    for &(start, end) in spans {
        line += chars[at..start].iter().filter(|&&ch| ch == '\n').count();
        at = start;
        let full = chars[..start]
            .iter()
            .rev()
            .take_while(|&&ch| ch != '\n')
            .all(|ch| ch.is_whitespace());
        let raw: String = chars[start..end].iter().collect();
        let block = raw.starts_with("/*");
        for (offset, part) in raw.split('\n').enumerate() {
            let mut body = part.trim();
            if block {
                body = body.strip_prefix("/*").unwrap_or(body);
                body = body.strip_suffix("*/").unwrap_or(body);
                body = body.trim_start_matches('*');
            } else if let Some(rest) = body.strip_prefix("//") {
                body = rest.trim_start_matches(['/', '!']);
            } else {
                body = body.trim_start_matches('#');
            }
            out.push(Line {
                line: line + offset,
                full: full || offset > 0,
                text: body.trim().to_string(),
            });
        }
    }
    out
}

fn rust_spans(chars: &[char]) -> Vec<Span> {
    let mut spans = Vec::new();
    let (mut pos, mut line) = (0, 1);
    while pos < chars.len() {
        match rustlex::lexeme_at(chars, pos, &mut line) {
            Some(lexeme) => {
                if let Lexeme::Comment { end } = lexeme {
                    spans.push((pos, end));
                }
                pos = lexeme.end().max(pos + 1);
            }
            None => pos += 1,
        }
    }
    spans
}

/// The position after the line comment or block comment that starts at `pos`, if one does.
fn slash_comment(chars: &[char], pos: usize) -> Option<usize> {
    match (chars.get(pos), chars.get(pos + 1)) {
        (Some('/'), Some('/')) => Some((pos..chars.len()).find(|&i| chars[i] == '\n').unwrap_or(chars.len())),
        (Some('/'), Some('*')) => Some(
            (pos + 2..chars.len())
                .find(|&i| chars[i] == '*' && chars.get(i + 1) == Some(&'/'))
                .map_or(chars.len(), |i| i + 2),
        ),
        _ => None,
    }
}

/// The position after the closing quote of a string that starts at `pos` and takes `\` escapes.
fn escaped_string(chars: &[char], pos: usize, quote: char) -> usize {
    let mut i = pos + 1;
    while i < chars.len() && chars[i] != quote && chars[i] != '\n' {
        i += if chars[i] == '\\' { 2 } else { 1 };
    }
    (i + 1).min(chars.len())
}

/// The keywords after which a `/` starts a regular expression.
const BEFORE_REGEX: &[&str] = &[
    "return", "typeof", "case", "of", "in", "delete", "void", "throw", "yield", "await",
];

/// Whether a `/` at `pos` starts a regular expression: what stands before it cannot end a value.
fn regex_here(chars: &[char], pos: usize) -> bool {
    let Some(last) = (0..pos).rev().find(|&i| !chars[i].is_whitespace()) else {
        return true;
    };
    if rustlex::ident_char(chars[last]) {
        let start = (0..=last)
            .rev()
            .find(|&i| !rustlex::ident_char(chars[i]))
            .map_or(0, |i| i + 1);
        let word: String = chars[start..=last].iter().collect();
        return BEFORE_REGEX.contains(&word.as_str());
    }
    !matches!(chars[last], ')' | ']' | '"' | '\'' | '`')
}

/// The position after the regular expression that starts at `pos` (it cannot span lines).
fn regex_literal(chars: &[char], pos: usize) -> usize {
    let (mut i, mut class) = (pos + 1, false);
    while i < chars.len() && chars[i] != '\n' {
        match chars[i] {
            '\\' => i += 1,
            '[' => class = true,
            ']' => class = false,
            '/' if !class => return i + 1,
            _ => {}
        }
        i += 1;
    }
    i
}

fn typescript_spans(chars: &[char]) -> Vec<Span> {
    let mut spans = Vec::new();
    // The open braces: true for the `${` of a template literal, whose `}` returns to the template.
    let mut braces: Vec<bool> = Vec::new();
    let (mut pos, mut in_template) = (0, false);
    while pos < chars.len() {
        let (ch, next) = (chars[pos], chars.get(pos + 1).copied());
        if in_template {
            match (ch, next) {
                ('\\', _) => pos += 1,
                ('`', _) => in_template = false,
                ('$', Some('{')) => {
                    braces.push(true);
                    in_template = false;
                    pos += 1;
                }
                _ => {}
            }
            pos += 1;
            continue;
        }
        if let Some(end) = slash_comment(chars, pos) {
            spans.push((pos, end));
            pos = end;
            continue;
        }
        match ch {
            '"' | '\'' => pos = escaped_string(chars, pos, ch),
            '/' if regex_here(chars, pos) => pos = regex_literal(chars, pos),
            _ => {
                match ch {
                    '`' => in_template = true,
                    '{' => braces.push(false),
                    '}' => in_template = braces.pop() == Some(true),
                    _ => {}
                }
                pos += 1;
            }
        }
    }
    spans
}

fn toml_spans(chars: &[char]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut pos = 0;
    let triple = |at: usize, quote: char| (0..3).all(|i| chars.get(at + i) == Some(&quote));
    while pos < chars.len() {
        let ch = chars[pos];
        match ch {
            '#' => {
                let end = (pos..chars.len()).find(|&i| chars[i] == '\n').unwrap_or(chars.len());
                spans.push((pos, end));
                pos = end;
            }
            '"' | '\'' if triple(pos, ch) => {
                let mut i = pos + 3;
                while i < chars.len() && !triple(i, ch) {
                    i += if ch == '"' && chars[i] == '\\' { 2 } else { 1 };
                }
                pos = i + 3;
            }
            '"' => pos = escaped_string(chars, pos, ch),
            '\'' => {
                pos = (pos + 1..chars.len())
                    .find(|&i| chars[i] == ch || chars[i] == '\n')
                    .map_or(chars.len(), |i| i + 1);
            }
            _ => pos += 1,
        }
    }
    spans
}

/// YAML is read by line. A quote opens a string only where a value can start, so that the apostrophe of a plain scalar
/// does not; inside a block scalar (`run: |`) the content is a script, where a quote opens a string anywhere.
fn yaml(source: &str) -> Vec<Line> {
    let mut out = Vec::new();
    // The indent of the line that opened the current block scalar.
    let mut block: Option<usize> = None;
    for (index, line) in source.split('\n').enumerate() {
        let indent = line.len() - line.trim_start().len();
        if block.is_some_and(|open| !line.trim().is_empty() && indent <= open) {
            block = None;
        }
        let comment = yaml_comment(line, block.is_some());
        if let Some(at) = comment {
            out.push(Line {
                line: index + 1,
                full: line[..at].trim().is_empty(),
                text: line[at..].trim_start_matches('#').trim().to_string(),
            });
        }
        let value = line[..comment.unwrap_or(line.len())].trim_end();
        let header = value.trim_end_matches(['+', '-', '1', '2', '3', '4', '5', '6', '7', '8', '9']);
        if block.is_none() && (header.ends_with(": |") || header.ends_with(": >")) {
            block = Some(indent);
        }
    }
    out
}

/// The byte position of the `#` that starts the comment of one YAML line.
fn yaml_comment(line: &str, in_script: bool) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (at, ch) in line.char_indices() {
        let before = &line[..at];
        match quote {
            Some(open) => {
                if ch == open && !escaped {
                    quote = None;
                }
                escaped = ch == '\\' && open == '"' && !escaped;
            }
            None if matches!(ch, '"' | '\'') => {
                let prior = before.trim_end();
                if in_script || prior.is_empty() || prior.ends_with([':', '-', '[', '{', ',', '?']) {
                    quote = Some(ch);
                }
            }
            None if ch == '#' && (before.is_empty() || before.ends_with(char::is_whitespace)) => return Some(at),
            None => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(language: Language, source: &str) -> Vec<(usize, bool, String)> {
        comments(language, source)
            .into_iter()
            .map(|c| (c.line, c.full, c.text))
            .collect()
    }

    fn want(rows: &[(usize, bool, &str)]) -> Vec<(usize, bool, String)> {
        rows.iter().map(|(n, full, t)| (*n, *full, (*t).to_string())).collect()
    }

    /// Passing examples are the markers inside strings; failing examples are the comments beside them.
    #[test]
    fn rust_comments_skip_strings() {
        let source = "/// doc\nlet a = \"// no\"; // yes\n/* one\n * two */\n";
        assert_eq!(
            texts(Language::Rust, source),
            want(&[(1, true, "doc"), (2, false, "yes"), (3, true, "one"), (4, true, "two")])
        );
    }

    #[test]
    fn typescript_comments_skip_strings_templates_and_regexes() {
        let source = "const a = '// no'; // one\n\
                      const b = `// no ${x /* two */} // no\n// no`;\n\
                      const c = /[/]\\/\\/ no/; // three\n\
                      const d = e / 2; // four\n";
        assert_eq!(
            texts(Language::TypeScript, source),
            want(&[
                (1, false, "one"),
                (2, false, "two"),
                (4, false, "three"),
                (5, false, "four")
            ])
        );
    }

    #[test]
    fn toml_comments_skip_strings() {
        let source = "# one\na = \"# no\" # two\nb = '''\n# no\n'''\nc = \"\"\"\n\\\"\"\" # no\n\"\"\"\n";
        assert_eq!(
            texts(Language::Toml, source),
            want(&[(1, true, "one"), (2, false, "two")])
        );
    }

    #[test]
    fn yaml_comments_skip_strings() {
        let source = "# one\na: \"# no\" # two\nb: it's # three\nrun: |\n  echo ' # no'\n  # four\nc: x#no\n";
        assert_eq!(
            texts(Language::Yaml, source),
            want(&[
                (1, true, "one"),
                (2, false, "two"),
                (3, false, "three"),
                (6, true, "four")
            ])
        );
    }
}
