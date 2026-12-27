//! The user's own `settings.json` of Claude Code, compared before and after `harness workers set`: the typed `/model <name>` and `/effort <level>` write it and the picker's `s` does not (measured with Claude Code 2.1.325, 2026-11-15),
//! so a change is a sign that a value was saved as the user's default (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).

/// The user's `settings.json` of Claude Code (in the Claude home that `host_homes` answers), None when the home cannot be named.
pub(super) fn path() -> Option<std::path::PathBuf> {
    path_in(&crate::host_homes::from_env())
}

fn path_in(homes: &crate::host_homes::HostHomes) -> Option<std::path::PathBuf> {
    Some(homes.claude.as_ref()?.join("settings.json"))
}

/// Whether a file read before and the same file read after differ (a file that appeared or went away counts as different; two that could not be read in the same way do not).
pub(super) fn changed(before: Option<&std::io::Result<Vec<u8>>>, after: Option<&std::io::Result<Vec<u8>>>) -> bool {
    match (before, after) {
        (Some(Ok(was)), Some(Ok(now))) => was != now,
        (Some(Err(was)), Some(Err(now))) => was.kind() != now.kind(),
        (Some(_), Some(_)) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn a_change_of_the_users_settings_is_told_from_a_file_that_stayed() {
        let file = |text: &str| Ok(text.as_bytes().to_vec());
        let missing = || Err(Error::from(ErrorKind::NotFound));
        // Passing examples: the same text, and a file that was absent both times.
        assert!(!changed(Some(&file("{}")), Some(&file("{}"))));
        assert!(!changed(Some(&missing()), Some(&missing())));
        assert!(!changed(None, None));
        // Failing examples: a written key (what `/model haiku` does), a file that appeared, one that went away.
        assert!(changed(Some(&file("{}")), Some(&file("{\"model\":\"haiku\"}"))));
        assert!(changed(Some(&missing()), Some(&file("{}"))));
        assert!(changed(Some(&file("{}")), Some(&missing())));
    }

    #[test]
    fn the_settings_are_read_in_the_claude_home_that_is_answered() {
        use crate::host_homes::{HostHomes, homes_in};
        // Passing example: nothing moved reads `$HOME/.claude/settings.json`. Failing example (before): `CLAUDE_CONFIG_DIR` moved the home and the settings stayed under `$HOME/.claude`.
        let at = |vars: &[(&str, &str)]| {
            path_in(&homes_in(|name| {
                vars.iter().find(|(key, _)| *key == name).map(|(_, value)| value.into())
            }))
        };
        assert_eq!(
            at(&[("HOME", "/h")]),
            Some(std::path::PathBuf::from("/h/.claude/settings.json"))
        );
        assert_eq!(
            at(&[("HOME", "/h"), ("CLAUDE_CONFIG_DIR", "/c")]),
            Some(std::path::PathBuf::from("/c/settings.json"))
        );
        assert_eq!(path_in(&HostHomes::default()), None);
    }
}
