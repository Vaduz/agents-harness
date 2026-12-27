//! Whether a body is accepted: not empty, within the size limit, and free of the characters that act on a terminal.
//!
//! The body reaches the reader as the output of a tool, which is shown in a terminal and read by a model. An escape sequence could rewrite what the terminal shows, and a character that reverses the text
//! direction could make a line read differently from what it holds, so those are refused rather than stripped (a stripped body is not what the sender wrote). A newline and a tab are the only
//! control characters a body needs.

use crate::msg;

/// Whether `ch` is refused in a body.
fn refused(ch: char) -> bool {
    if ch == '\n' || ch == '\t' {
        return false;
    }
    ch.is_control()
        || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// Quotes text that someone else typed into a body `harness` writes: the first `max_chars` characters, with every character a body refuses (and the line breaks) made `?`, so the quote itself passes
/// `check_body` and cannot carry a control sequence.
pub fn quote(text: &str, max_chars: usize) -> String {
    let cut: String = text
        .chars()
        .take(max_chars)
        .map(|ch| {
            if refused(ch) || ch == '\n' || ch == '\t' {
                '?'
            } else {
                ch
            }
        })
        .collect();
    if text.chars().count() > max_chars {
        format!("{cut}…")
    } else {
        cut
    }
}

/// Err is the reason the body is not accepted.
pub fn check_body(body: &str, max_bytes: usize) -> Result<(), String> {
    if body.trim().is_empty() {
        return Err(msg!("message.body_empty", "本文が空"));
    }
    if body.len() > max_bytes {
        return Err(msg!(
            "message.body_too_large",
            "本文が大きすぎる（{size} バイト。上限は {max} バイト）。要点を絞るか、長い内容はファイルや Issue に書いてそれを指す",
            size = body.len(),
            max = max_bytes
        ));
    }
    if let Some(ch) = body.chars().find(|ch| refused(*ch)) {
        return Err(msg!(
            "message.body_control",
            "本文に受け付けない文字 U+{code} がある（制御文字と、文字の向きを変える文字は断る。改行と tab は使える）",
            code = format!("{:04X}", u32::from(ch))
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_is_cut_and_has_no_character_a_body_refuses() {
        assert_eq!(quote("worker:9", 20), "worker:9");
        assert_eq!(quote("あいうえお", 3), "あいう…");
        let q = quote("a\u{1b}[31m\nb\u{202e}c\td", 100);
        assert_eq!(q, "a?[31m?b?c?d");
        assert!(check_body(&q, 100).is_ok());
    }

    #[test]
    fn a_body_is_accepted_or_stopped_for_its_size_and_its_characters() {
        // (body, limit, accepted)
        let long = "あ".repeat(10);
        let rows: &[(&str, usize, bool)] = &[
            // Passing: plain text, newlines and tabs, text exactly at the limit.
            ("完了した。commit abc", 100, true),
            ("1 行目\n\t2 行目\n", 100, true),
            ("12345", 5, true),
            // Failing: empty or blank, over the limit (bytes, not characters), an escape, other control characters, a bidi override.
            ("", 100, false),
            (" \n\t ", 100, false),
            ("123456", 5, false),
            ("\u{1b}[31m赤", 100, false),
            ("a\rb", 100, false),
            ("a\u{7f}b", 100, false),
            ("a\u{85}b", 100, false),
            ("a\u{202e}b", 100, false),
        ];
        for (body, limit, accepted) in rows {
            let got = check_body(body, *limit);
            assert_eq!(got.is_ok(), *accepted, "{body:?} {limit}: {got:?}");
        }
        // The limit counts bytes: ten 3-byte characters do not fit in 20.
        assert!(check_body(&long, 20).is_err() && check_body(&long, 30).is_ok());
    }

    #[test]
    fn the_reason_names_the_character_and_the_limit() {
        let control = check_body("a\u{1b}b", 100).unwrap_err();
        assert!(control.contains("U+001B"), "{control}");
        let large = check_body("123456", 5).unwrap_err();
        assert!(large.contains('6') && large.contains('5'), "{large}");
    }
}
