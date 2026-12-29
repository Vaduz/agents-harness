//! The forms of the values a command takes: an Issue label and a line of text.

use crate::msg;

/// The longest an Issue label is. A number for a repository on GitHub; any short label for one that is not.
pub const ISSUE_MAX: usize = 40;

/// The Issue as the log keeps it: without a leading `#`, of letters, digits, `.`, `_` and `-`.
pub fn parse_issue(text: &str) -> Result<String, String> {
    let label = text.strip_prefix('#').unwrap_or(text);
    let fine = !label.is_empty()
        && label.chars().count() <= ISSUE_MAX
        && label
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'));
    if fine {
        Ok(label.to_string())
    } else {
        Err(msg!(
            "tasks.issue_form",
            "Issue は番号か短い名前（英数字と . _ - を {max} 文字まで。先頭の # は付けてもよい）で書く: {text}",
            max = ISSUE_MAX,
            text = text
        ))
    }
}

/// The longest a one-line text (a reason, a note, a summary) is.
pub const LINE_MAX: usize = 300;

/// A one-line text: not empty, no line break or control character, at most `LINE_MAX` characters.
pub fn one_line(flag: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_control) || text.chars().count() > LINE_MAX {
        return Err(msg!(
            "tasks.line_form",
            "{flag} は、空でない 1 行（改行・制御文字なし、{max} 文字まで）で書く。長い文は --body-file に書く",
            flag = flag,
            max = LINE_MAX
        ));
    }
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_label_and_a_line_of_text_have_a_form() {
        let hashed = format!("{}656", '#');
        for (text, want) in [
            ("656", Some("656")),
            (hashed.as_str(), Some("656")),
            ("FOO-12", Some("FOO-12")),
        ] {
            assert_eq!(parse_issue(text).ok().as_deref(), want, "{text}");
        }
        for text in ["", "#", "6 5", "65/6", "a\nb", &"1".repeat(ISSUE_MAX + 1)] {
            assert!(parse_issue(text).is_err(), "{text:?}");
        }
        assert_eq!(one_line("--reason", " 足りない ").as_deref(), Ok("足りない"));
        for text in ["", "  ", "a\nb", "a\tb", &"あ".repeat(LINE_MAX + 1)] {
            assert!(one_line("--reason", text).is_err(), "{text:?}");
        }
    }
}
