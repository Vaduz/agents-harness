//! The rules of a line: the form at the start of a line (quote, list marker, thematic break), tables, and the notation
//! inside a line (bold, italic, strikethrough, image, HTML, and the symbols that are icons, ASCII art or box drawing).
//! The form at the start of a line is applied to the line before inline code is flattened, and the rest to the line
//! after it is flattened.
//!
//! The 2 forms that need lookahead and lookbehind (that the character right after `__` of the loose bold is not
//! whitespace, and the characters before and after italic) are written by hand, because the regex crate does not have
//! them. The decision table (crates/agents-harness/tests/doc_markup.rs) holds the pairs of examples that match and
//! examples that do not.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::blank::blank_bold;
use super::{Issue, issue, re};
use crate::msg;
use crate::pytext;

static BOLD_PAIR_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\*\*([^*\n]+)\*\*|__([^_\n]+)__"));
// `[^\s>]` is a `\s` inside a set, so write it in a form that still fits inside the set after the replacement.
static HTML_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"</?[A-Za-z][^\s\x1c-\x1f>]*(?:{}[^>]*)?>", pytext::SPACE)).unwrap());
static BLOCKQUOTE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*>"));
static LIST_MARKER_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[*+]\s"));
static THEMATIC_BREAK_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:-{3,}|\*{3,}|_{3,})\s*$"));
static SYMBOL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{So}$").unwrap());

/// The ranges of forbidden symbols that `So` misses.
const SYMBOL_RANGES: &[(u32, u32)] = &[
    (0x2500, 0x257F), // box drawing
    (0x2580, 0x259F), // block elements
    (0x25A0, 0x25FF), // geometric shapes
    (0x2B00, 0x2BFF), // other arrows and symbols
    // emoji and pictograms (including new emoji that are not yet assigned)
    (0x1F000, 0x1FAFF),
];
/// Variation selector 16 (the mark that forces emoji presentation). It is `Mn`, so `So` cannot catch it.
const VARIATION_SELECTOR_16: char = '\u{fe0f}';

/// Whether the character is dropped as an icon, ASCII art, or a box-drawing character. `allowed` is the characters let
/// through by `markup_allow_symbols` of `[docs]`.
fn is_banned_symbol(ch: char, allowed: &BTreeSet<char>) -> bool {
    if allowed.contains(&ch) {
        return false;
    }
    if ch == VARIATION_SELECTOR_16 {
        return true;
    }
    let mut buffer = [0u8; 4];
    if SYMBOL_RE.is_match(ch.encode_utf8(&mut buffer)) {
        return true;
    }
    let code = ch as u32;
    SYMBOL_RANGES.iter().any(|(low, high)| *low <= code && code <= *high)
}

/// The check of the line-start form. Applied to the line before inline code is flattened.
pub(super) fn line_start_issues(line: &str, at: usize) -> Vec<Issue> {
    let mut out = Vec::new();
    if BLOCKQUOTE_RE.is_match(line) {
        out.push(issue(
            "blockquote",
            at,
            msg!("markup.blockquote", "引用（>）は使わない"),
        ));
    }
    if LIST_MARKER_RE.is_match(line) {
        out.push(issue(
            "list-marker",
            at,
            msg!("markup.list_marker", "リストの行は - で始める"),
        ));
    }
    if THEMATIC_BREAK_RE.is_match(line) {
        out.push(issue(
            "thematic-break",
            at,
            msg!("markup.thematic_break", "水平線は使わず、見出しで区切る"),
        ));
    }
    out
}

/// The check for tables (applied to the line after code is flattened).
pub(super) fn table_issues(line: &str, at: usize) -> Vec<Issue> {
    if line.contains('|') {
        vec![issue("table", at, msg!("markup.table", "表は使わず、リストで書く"))]
    } else {
        Vec::new()
    }
}

/// The number of matches of the regular expression `\*\*|__(?=\S)`. Scanning from the start, counts `**`, or `__`
/// followed by a non-whitespace character, without overlap.
fn loose_bold_count(line: &str) -> usize {
    let chars: Vec<char> = line.chars().collect();
    let mut count = 0;
    let mut at = 0;
    while at < chars.len() {
        let pair = |mark: char| chars[at] == mark && chars.get(at + 1) == Some(&mark);
        if pair('*') || (pair('_') && chars.get(at + 2).is_some_and(|next| !pytext::is_space(*next))) {
            count += 1;
            at += 2;
        } else {
            at += 1;
        }
    }
    count
}

/// Characters that must not come before or after italic.
fn word_or_star(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '*'
}

/// The parts that match the following regular expression for italic.
///
/// `(?<![0-9A-Za-z_*])\*(?![\s*])([^*\n]+?)(?<![\s*])\*(?![0-9A-Za-z_*])`. The content does not contain `*`, so the
/// closing `*` is always the `*` right after the opening `*`. For each opening `*`, looks at the previous character,
/// the next character, and the characters before and after the closing `*`; if they match, continues from after the
/// closing `*`. If they do not match, searches again from the next character (the previous character is the character
/// of the body even if it was included in the previous match).
fn italic_matches(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if chars[at] != '*' || (at > 0 && word_or_star(chars[at - 1])) {
            at += 1;
            continue;
        }
        let opens = chars
            .get(at + 1)
            .is_some_and(|next| !pytext::is_space(*next) && *next != '*');
        let close = (at + 1..chars.len()).find(|index| chars[*index] == '*');
        let matched = opens
            && close.is_some_and(|end| {
                !chars[at + 1..end].contains(&'\n')
                    && !pytext::is_space(chars[end - 1])
                    && !chars.get(end + 1).is_some_and(|after| word_or_star(*after))
            });
        match close {
            Some(end) if matched => {
                out.push(chars[at..=end].iter().collect());
                at = end + 1;
            }
            _ => at += 1,
        }
    }
    out
}

/// The check of notation inside a line (applied to the line after code is flattened).
pub(super) fn inline_issues(line: &str, at: usize, allowed: &BTreeSet<char>) -> Vec<Issue> {
    let mut out = Vec::new();
    for found in BOLD_PAIR_RE.find_iter(line) {
        out.push(issue(
            "bold",
            at,
            msg!(
                "markup.bold",
                "太字は使わない。強調したい内容は、見出し・リスト・コードで書く: {found}",
                found = found.as_str()
            ),
        ));
    }
    let no_bold = blank_bold(line);
    // A bold that spans lines cannot be caught by the pair above, so after the pairs are flattened, flags each
    // remaining `**` on its own.
    for _ in 0..loose_bold_count(&no_bold) {
        out.push(issue(
            "bold",
            at,
            msg!(
                "markup.loose_bold",
                "対になっていない強調の記号がある（複数行にまたがる太字も使えない）"
            ),
        ));
    }
    for found in italic_matches(&no_bold) {
        out.push(issue(
            "italic",
            at,
            msg!("markup.italic", "斜体は使わない: {found}", found = found),
        ));
    }
    if no_bold.contains("~~") {
        out.push(issue(
            "strikethrough",
            at,
            msg!("markup.strikethrough", "打ち消し線は使わない"),
        ));
    }
    if no_bold.contains("![") {
        out.push(issue(
            "image",
            at,
            msg!("markup.image", "画像は埋め込まず、リンクにする"),
        ));
    }
    for found in HTML_RE.find_iter(&no_bold) {
        out.push(issue(
            "html",
            at,
            msg!("markup.html", "HTML は使わない: {found}", found = found.as_str()),
        ));
    }
    for ch in no_bold.chars() {
        if is_banned_symbol(ch, allowed) {
            out.push(issue(
                "symbol",
                at,
                msg!(
                    "markup.symbol",
                    "記号・アイコン・アスキーアートは使わない: {ch}",
                    ch = ch
                ),
            ));
        }
    }
    out
}

/// The decision table (a set of functions). The pairs of examples for each rule are held by the parent, which applies
/// all the rules to a document.
#[cfg(test)]
mod tests {
    use super::*;

    fn set(chars: &str) -> BTreeSet<char> {
        chars.chars().collect()
    }

    /// The set of symbols (whether `→` passes and icons, ASCII art and emoji fail).
    #[test]
    fn symbol_set() {
        let cases = [
            ('→', false, "arrow (Sm)"),
            ('✓', true, "check mark (So)"),
            ('✗', true, "cross mark (So)"),
            ('█', true, "block element (So)"),
            ('\u{1f916}', true, "emoji (So)"),
            ('\u{1fae9}', true, "new emoji; rejected by range"),
            ('◻', true, "geometric shape (Sm); rejected by range"),
            ('\u{fe0f}', true, "variation selector 16 (Mn); rejected explicitly"),
            ('¥', false, "currency symbol (Sc)"),
            ('、', false, "ideographic comma (Po)"),
        ];
        for (ch, banned, why) in cases {
            assert_eq!(
                is_banned_symbol(ch, &BTreeSet::new()),
                banned,
                "U+{:04X} {why}",
                ch as u32
            );
        }
    }

    /// The symbols let through by the config. Places the failing example and the passing example as a pair.
    #[test]
    fn allowed_symbols_only_lift_the_symbol_rule() {
        let cases = [
            ('℃', set("℃"), false, "a unit, so the config allows it"),
            ('★', set("℃"), true, "not in the config, so it fails"),
            ('℃', set(""), true, "fails as by default if the config is empty"),
            ('→', set("℃"), false, "passes regardless of the config (Sm)"),
            ('✓', set("℃°★⇄"), true, "a symbol that is not in the allowed set fails"),
        ];
        for (ch, allowed, banned, why) in cases {
            assert_eq!(is_banned_symbol(ch, &allowed), banned, "U+{:04X} {why}", ch as u32);
        }
    }

    /// A hand-written replacement of `BOLD_LOOSE_RE = r"\*\*|__(?=\S)"`. The expected values are the counts of Python's
    /// re `finditer`. `\S` is judged with the whitespace set of Python (which includes `\x1c` to `\x1f`).
    #[test]
    fn loose_bold_matches_python() {
        let cases: &[(&str, usize)] = &[
            ("**", 1),
            ("a ** b", 1),
            ("__x", 1),
            ("__ x", 0),
            ("__", 0),
            ("___x", 1),
            ("____", 1),
            ("**__a", 2),
            ("***", 1),
            ("__\u{3000}x", 0),
            ("__\u{1c}x", 0),
            ("語__語", 1),
            ("a__b__c", 2),
            ("__\u{a0}x", 0),
            ("_ _x", 0),
            ("", 0),
        ];
        for (line, count) in cases {
            assert_eq!(loose_bold_count(line), *count, "{line:?}");
        }
    }

    /// A hand-written replacement of `ITALIC_RE`. The expected values are the parts matched by Python's re `finditer`.
    #[test]
    fn italic_matches_python() {
        let cases: &[(&str, &[&str])] = &[
            ("*斜体*", &["*斜体*"]),
            ("a*b*", &[]),
            ("*a* *b*", &["*a*", "*b*"]),
            ("* a*", &[]),
            ("*a *", &[]),
            ("*a*b", &[]),
            ("**a**", &[]),
            ("語*強調*語", &["*強調*"]),
            ("_*a*", &[]),
            ("*a*_", &[]),
            ("*a**b*", &[]),
            ("x *a*b *c*", &["*c*"]),
            ("*\u{3000}a*", &[]),
            ("*a\u{1c}*", &[]),
            ("1*2*3", &[]),
            ("(*a*)", &["*a*"]),
            ("*", &[]),
            ("*ab", &[]),
            ("*a\u{a0}*", &[]),
            ("Z*a*", &[]),
            ("*a*Z", &[]),
            ("*a* と *b c* と *d*", &["*a*", "*b c*", "*d*"]),
            ("*a*。*b*", &["*a*", "*b*"]),
        ];
        for (line, want) in cases {
            assert_eq!(italic_matches(line), want.to_vec(), "{line:?}");
        }
    }
}
