//! The name of a working directory: `claude-<the first 8 hex characters of the session id>-<work name>`.

use std::sync::LazyLock;

use regex::Regex;

static AGENT_DIR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^claude-([0-9a-f]{8})-(.+)$").unwrap());

/// The owner's prefix and the work name of `name`; None for a name of any other form (a date, a person's material, anything that has no one owner).
pub fn parse(name: &str) -> Option<(String, String)> {
    let found = AGENT_DIR_RE.captures(name)?;
    Some((found[1].to_string(), found[2].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_agent_form_has_an_owner() {
        // Passing: the form with 8 hex characters and a work name. Failing: a date, a form with a short or non-hex id, no work name, and a prefix that is not `claude-`.
        assert_eq!(parse("claude-0123abcd-684"), Some(("0123abcd".into(), "684".into())));
        assert_eq!(parse("claude-0123abcd-a-b"), Some(("0123abcd".into(), "a-b".into())));
        for name in [
            "2026-11-13-notes",
            "claude-0123abc-x",
            "claude-0123abcg-x",
            "claude-0123abcd-",
            "claude-0123abcd",
            "codex-0123abcd-x",
            "Claude-0123abcd-x",
        ] {
            assert_eq!(parse(name), None, "{name}");
        }
    }
}
