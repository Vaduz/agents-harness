//! The identifier of a session and of a message.
//!
//! A session is `<agent>-<conversation id>` (`claude-a81b0311-…`, `codex-019a…`): the kind of CLI, not the model, because the model changes inside a session with `/model` and the CLI does not. A message is
//! `m-<time in hex>-<8 hex digits>`; the form is checked before an id is used as a file name, so a name given on the command line cannot point outside the store.

use crate::launch::{CLAUDE, CODEX};

/// The identifier of a session.
pub fn ident(agent: &str, session_id: &str) -> String {
    format!("{agent}-{session_id}")
}

/// `claude-<id>` or `codex-<id>` split into the agent and the id (or the start of the id). None for any other text.
pub fn split_ident(text: &str) -> Option<(&'static str, &str)> {
    [CLAUDE, CODEX].into_iter().find_map(|agent| {
        let rest = text.strip_prefix(agent)?.strip_prefix('-')?;
        (!rest.is_empty()).then_some((agent, rest))
    })
}

/// Whether `text` could be (the start of) a conversation id: hexadecimal digits and hyphens.
pub fn is_id_prefix(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-')
}

/// Whether `text` has the form of a message id. Checked before the text becomes part of a path.
pub fn is_message_id(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("m-") else {
        return false;
    };
    let mut parts = rest.split('-');
    let (Some(time), Some(salt), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let hex = |part: &str, len: Option<usize>| {
        !part.is_empty()
            && part.len() <= 16
            && len.is_none_or(|len| part.len() == len)
            && part.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    hex(time, None) && hex(salt, Some(8))
}

/// `text` with every character that is not a letter, a digit or a hyphen replaced, so that it is safe as a file name.
pub fn file_safe(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// The id of a message made at `at_ms` with 4 random bytes `salt`.
pub fn message_id(at_ms: i64, salt: u32) -> String {
    format!("m-{at_ms:x}-{salt:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_identifier_is_split_only_for_the_two_agents() {
        for (text, want) in [
            ("claude-a81b0311-dfcd", Some(("claude", "a81b0311-dfcd"))),
            ("codex-019a", Some(("codex", "019a"))),
            ("claude-", None),
            ("claude", None),
            ("gemini-1234", None),
            ("claudex-12", None),
        ] {
            assert_eq!(split_ident(text), want, "{text}");
        }
        assert_eq!(ident("codex", "019a"), "codex-019a");
    }

    #[test]
    fn a_message_id_has_a_form_that_cannot_point_outside_the_store() {
        let made = message_id(0x19a_bcde_f012, 0xdead_beef);
        assert_eq!(made, "m-19abcdef012-deadbeef");
        assert!(is_message_id(&made));
        // Failing: a path, a missing part, a salt of the wrong length, upper case, another prefix.
        for text in [
            "m-../../etc-12345678",
            "m-1",
            "m-1-123",
            "m-1-1234567890",
            "m-ABC-12345678",
            "x-1-12345678",
            "m-1-12345678-1",
            "",
        ] {
            assert!(!is_message_id(text), "{text}");
        }
    }

    #[test]
    fn a_file_safe_name_keeps_letters_digits_and_hyphens_only() {
        assert_eq!(file_safe("claude-a81b-0311"), "claude-a81b-0311");
        assert_eq!(file_safe("../x y"), "___x_y");
    }

    #[test]
    fn an_id_prefix_is_hex_and_hyphens() {
        assert!(is_id_prefix("a81b0311") && is_id_prefix("a81b0311-df"));
        for text in ["", "organizer", "a81b0311/..", "%3"] {
            assert!(!is_id_prefix(text), "{text}");
        }
    }
}
