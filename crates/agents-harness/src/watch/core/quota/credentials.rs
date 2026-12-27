//! Reading the OAuth credentials of a subscription CLI. Pure.
//!
//! Actually reading a source (a file, the macOS keychain) is passed in, so this holds only "which to try first" and "what to take out of the JSON".
//!
//! **The token must never reach a log, an event, a file, or a screen.** This layer assembles the value and prints nothing; `ClaudeCredentials` has no `Debug`
//! that shows the token, and no error here contains it.

use serde_json::Value;

use super::value::as_record;

/// What a quota request needs. `plan` is the plan's display name, or None when unknown.
#[derive(Clone, PartialEq, Eq)]
pub struct ClaudeCredentials {
    pub token: String,
    pub plan: Option<String>,
}

impl std::fmt::Debug for ClaudeCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClaudeCredentials")
            .field("token", &"<hidden>")
            .field("plan", &self.plan)
            .finish()
    }
}

/// The token and the plan name out of a source's raw text. None when it is not JSON or the token is empty, which means this source cannot be used.
fn parse_claude_credentials(raw: &str) -> Option<ClaudeCredentials> {
    let parsed: Value = serde_json::from_str(raw).ok()?;
    // `null` and a bare string are valid JSON too, so look for an object first.
    let oauth = as_record(as_record(Some(&parsed))?.get("claudeAiOauth"))?;
    let token = oauth.get("accessToken").and_then(Value::as_str).unwrap_or("");
    if token.is_empty() {
        return None;
    }
    Some(ClaudeCredentials {
        token: token.to_string(),
        plan: plan_label(oauth),
    })
}

/// The plan name: the subscription type with a capital first letter, plus the multiplier at the end of the rate-limit tier (`default_claude_max_5x` gives `5x`).
fn plan_label(oauth: &serde_json::Map<String, Value>) -> Option<String> {
    let subscription = oauth.get("subscriptionType").and_then(Value::as_str).unwrap_or("");
    if subscription.is_empty() {
        return None;
    }
    let tier = oauth.get("rateLimitTier").and_then(Value::as_str).unwrap_or("");
    let multiplier = tier.rsplit_once('_').map(|(_, last)| last).filter(|last| {
        last.len() > 1 && last.ends_with('x') && last[..last.len() - 1].bytes().all(|byte| byte.is_ascii_digit())
    });
    let mut chars = subscription.chars();
    let head = chars.next()?.to_uppercase().collect::<String>();
    let label = format!("{head}{}", chars.as_str());
    Some(match multiplier {
        Some(multiplier) => format!("{label} {multiplier}"),
        None => label,
    })
}

/// Where credentials can come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialSource {
    /// The credentials file of the CLI, in the `.claude` directory of the home directory.
    File,
    /// The macOS login keychain.
    Keychain,
}

impl CredentialSource {
    /// The name shown when nothing worked, so a person can see where it looked.
    pub fn name(self) -> &'static str {
        match self {
            CredentialSource::File => "~/.claude/.credentials.json",
            CredentialSource::Keychain => "Keychain",
        }
    }
}

/// The sources in the order to try them: the file first, then the login keychain on macOS.
///
/// **The file stays first on every platform.** The keychain was added because the macOS CLI moved its credentials there; Linux and Windows have nothing but the
/// file. Getting that backwards loses the quota entirely there, and since a backend that cannot be read is quietly left out, the screen would never say so.
pub fn credential_sources(macos: bool) -> Vec<CredentialSource> {
    let mut sources = vec![CredentialSource::File];
    if macos {
        sources.push(CredentialSource::Keychain);
    }
    sources
}

/// What `pick_claude_credentials` found.
#[derive(Debug, PartialEq, Eq)]
pub enum Picked {
    Found {
        credentials: ClaudeCredentials,
        from: CredentialSource,
    },
    /// Nothing usable; `tried` is where it looked, in order.
    NotFound { tried: Vec<CredentialSource> },
}

/// Tries each source in turn and returns the first usable credentials. **A source that could be read but holds no token counts as unusable**, so a leftover
/// empty credentials file does not stop the keychain from being tried.
pub fn pick_claude_credentials(
    sources: &[CredentialSource],
    mut read: impl FnMut(CredentialSource) -> Option<String>,
) -> Picked {
    let mut tried = Vec::new();
    for source in sources {
        tried.push(*source);
        if let Some(credentials) = read(*source).as_deref().and_then(parse_claude_credentials) {
            return Picked::Found {
                credentials,
                from: *source,
            };
        }
    }
    Picked::NotFound { tried }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAKE: &str = "not-a-real-token";

    fn raw(subscription: &str, tier: &str) -> String {
        format!(
            r#"{{"claudeAiOauth":{{"accessToken":"{FAKE}","subscriptionType":"{subscription}","rateLimitTier":"{tier}"}}}}"#
        )
    }

    #[test]
    fn the_plan_is_the_subscription_with_the_multiplier_of_the_tier() {
        let cases = [
            ("max", "default_claude_max_5x", Some("Max 5x")),
            ("max", "default_claude_max_20x", Some("Max 20x")),
            ("pro", "default_claude_pro", Some("Pro")),
            ("pro", "", Some("Pro")),
            ("", "default_claude_max_5x", None),
        ];
        for (subscription, tier, want) in cases {
            let credentials = parse_claude_credentials(&raw(subscription, tier)).unwrap();
            assert_eq!(credentials.plan.as_deref(), want, "{subscription} {tier}");
            assert_eq!(credentials.token, FAKE);
        }
    }

    #[test]
    fn a_source_without_a_usable_token_is_refused() {
        // Failing examples: not JSON, JSON that is not an object, no claudeAiOauth, an empty token, a token that is not a string.
        for text in [
            "not json",
            "null",
            "\"a string\"",
            "{}",
            r#"{"claudeAiOauth":{}}"#,
            r#"{"claudeAiOauth":{"accessToken":""}}"#,
            r#"{"claudeAiOauth":{"accessToken":7}}"#,
        ] {
            assert_eq!(parse_claude_credentials(text), None, "{text}");
        }
    }

    #[test]
    fn the_token_does_not_show_in_debug_output() {
        let credentials = parse_claude_credentials(&raw("max", "default_claude_max_5x")).unwrap();
        assert!(!format!("{credentials:?}").contains(FAKE));
    }

    #[test]
    fn the_file_comes_first_everywhere_and_the_keychain_only_on_macos() {
        assert_eq!(credential_sources(false), [CredentialSource::File]);
        assert_eq!(
            credential_sources(true),
            [CredentialSource::File, CredentialSource::Keychain]
        );
    }

    #[test]
    fn an_empty_file_does_not_stop_the_keychain_from_being_tried() {
        let sources = credential_sources(true);
        let picked = pick_claude_credentials(&sources, |source| match source {
            CredentialSource::File => Some(r#"{"claudeAiOauth":{"accessToken":""}}"#.to_string()),
            CredentialSource::Keychain => Some(raw("max", "default_claude_max_5x")),
        });
        assert!(matches!(
            picked,
            Picked::Found {
                from: CredentialSource::Keychain,
                ..
            }
        ));
        // Failing example: nothing readable anywhere says where it looked.
        assert_eq!(
            pick_claude_credentials(&sources, |_| None),
            Picked::NotFound { tried: sources }
        );
    }
}
