//! Whether this process runs in CI. The one rule, read by `install`, `doctor --with-ai` and `check`.
//!
//! "Is this GitHub Actions" is a different question: `agents::doctor::gh` asks it to decide whether to ask GitHub at all.

/// The variables that say the process runs in CI, in the order they are reported.
const VARIABLES: [&str; 2] = ["CI", "GITHUB_ACTIONS"];

/// The first variable, with its trimmed value, that says this is CI: one that `get` answers with something other than empty,
/// `false` (in any case), and `0`. None outside CI.
pub fn variable(get: impl Fn(&str) -> Option<String>) -> Option<(&'static str, String)> {
    VARIABLES.into_iter().find_map(|name| {
        let value = get(name)?.trim().to_string();
        let says_ci = !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false");
        says_ci.then_some((name, value))
    })
}

/// `variable` over the environment of this process.
pub fn in_environment() -> Option<(&'static str, String)> {
    variable(|name| std::env::var(name).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ci_is_one_of_the_two_variables_set_to_something_other_than_empty_false_and_zero() {
        let read = |pairs: &[(&str, &str)]| {
            variable(|name| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_string())
            })
        };
        // Failing: neither is set, or each one that is set is empty, blank, false (in any case), or 0.
        assert_eq!(read(&[]), None);
        for off in ["", "  ", "0", "false", "FALSE"] {
            assert_eq!(read(&[("CI", off)]), None, "CI={off:?}");
            assert_eq!(read(&[("GITHUB_ACTIONS", off)]), None, "GITHUB_ACTIONS={off:?}");
            assert_eq!(read(&[("CI", off), ("GITHUB_ACTIONS", off)]), None, "{off:?}");
        }
        // Passing: either one alone, and one that says CI beside one that does not.
        for on in ["true", "1", "yes"] {
            assert_eq!(read(&[("CI", on)]), Some(("CI", on.to_string())));
            assert_eq!(
                read(&[("GITHUB_ACTIONS", on)]),
                Some(("GITHUB_ACTIONS", on.to_string()))
            );
        }
        assert_eq!(
            read(&[("CI", "false"), ("GITHUB_ACTIONS", "true")]),
            Some(("GITHUB_ACTIONS", "true".to_string()))
        );
        assert_eq!(read(&[("CI", " true ")]), Some(("CI", "true".to_string())));
    }
}
