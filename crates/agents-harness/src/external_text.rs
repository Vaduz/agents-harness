//! Text that comes from outside (a commit's subject and author, a version an API names) as it may be shown: one line with nothing in it that a terminal would act on
//! (→ docs/decisions/events.md#外から来る文字列は端末の制御文字を除いてから出す).

use std::sync::OnceLock;

use regex::Regex;

/// An escape sequence with what it carries: OSC up to its terminator (a title, a link), CSI (colour, cursor, screen), and the two-character forms.
fn escapes() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b[@-Z\\-_]").unwrap()
    })
}

/// `text` without escape sequences and control characters (C0, DEL and C1). A tab or a newline becomes a space. Everything printable stays, whatever its script.
pub fn one_line(text: &str) -> String {
    escapes()
        .replace_all(text, "")
        .chars()
        .filter_map(|ch| match ch {
            '\t' | '\n' => Some(' '),
            _ if ch.is_control() => None,
            _ => Some(ch),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_a_terminal_would_act_on_stays() {
        // Failing examples (something is removed): CSI, OSC with BEL and with ST, a lone ESC, BEL, backspace, a carriage return, DEL, and the C1 forms.
        for (text, want) in [
            ("a\u{1b}[31mb\u{1b}[0m", "ab"),
            ("a\u{1b}[2J\u{1b}[Hb", "ab"),
            ("a\u{1b}]0;title\u{7}b", "ab"),
            ("a\u{1b}]8;;http://x\u{1b}\\b", "ab"),
            ("a\u{1b}]0;no end", "a0;no end"),
            ("a\u{1b}", "a"),
            ("a\u{7}\u{8}\rb\u{7f}", "ab"),
            ("a\u{9b}2Jb\u{9d}0;x\u{9c}", "a2Jb0;x"),
            ("a\tb\nc", "a b c"),
        ] {
            assert_eq!(one_line(text), want, "{text:?}");
        }
        // Passing examples: Japanese, emoji (with a joiner) and punctuation stay.
        for text in ["fix: 件名の確認（括弧つき）", "👩\u{200d}💻 [x] ~ `y`", ""] {
            assert_eq!(one_line(text), text);
        }
    }
}
