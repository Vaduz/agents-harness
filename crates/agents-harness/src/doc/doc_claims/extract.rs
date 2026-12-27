//! What is picked up from the documents and the sources: the identifiers inside backticks that can be matched, the
//! identifiers that appear in the whole source, the identifiers declared with a reason, and the claims that come with a
//! number and a unit. Nothing here reads the settings except what it is handed.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::read;
use crate::config::value::Value;
use crate::doc::common;
use crate::pytext;

/// The form of identifiers picked up from the source (matched to JavaScript identifiers. The character set is explicit
/// in ASCII).
static IDENTIFIER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_$][0-9A-Za-z_$]*").unwrap());
/// A token inside backticks that contains no whitespace.
static TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\s\x1c-\x1f]+)`").unwrap());
/// A trailing `()` and punctuation are dropped (so that `cfg()` and `cfg` are not treated as different things).
static CALL_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\)$").unwrap());
static PUNCT_SUFFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[?!,.]+$").unwrap());
/// Anything with an extension is a path. Whether a path exists is looked at by the check of the existence of
/// references.
static FILE_SUFFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.(ts|tsx|mjs|cjs|js|json|sql|sh|md|ya?ml|py|toml)$").unwrap());
/// The form that can be matched as an identifier.
static IDENTIFIER_ONLY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z_$][0-9A-Za-z_$]*$").unwrap());
/// Anything that contains neither an uppercase letter nor `_` is a plain English word, that is prose, so it is out of
/// scope.
static CASED_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Z_]").unwrap());
/// Forms that cannot be matched (paths, npm scripts, command-line flags).
const NOT_IDENTIFIER_CHARS: &[char] = &['/', ':', '='];
/// A token shorter than this is discarded (so that fragments of prose such as `ok` and `id` are not picked up).
const MIN_TOKEN_CHARS: usize = 4;

/// The identifiers that appear in the whole source.
pub(super) fn known_identifiers(extensions: &[String]) -> BTreeSet<String> {
    let suffixes: Vec<String> = extensions
        .iter()
        .map(|extension| format!(".{}", extension.trim_start_matches('.')))
        .collect();
    let mut found = BTreeSet::new();
    for rel in common::tracked(&["*"]) {
        if suffixes.iter().any(|suffix| rel.ends_with(suffix.as_str())) {
            for name in IDENTIFIER_RE.find_iter(&read(&rel)) {
                found.insert(name.as_str().to_string());
            }
        }
    }
    found
}

/// Of the tokens inside backticks, picks up only those in a form that can be matched as an identifier (line number,
/// token).
pub(super) fn identifier_tokens(markdown: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (index, line) in markdown.split('\n').enumerate() {
        for found in TOKEN_RE.captures_iter(line) {
            let token = CALL_SUFFIX_RE.replace(&found[1], "").into_owned();
            let token = PUNCT_SUFFIX_RE.replace(&token, "").into_owned();
            if token.contains(NOT_IDENTIFIER_CHARS) || FILE_SUFFIX_RE.is_match(&token) {
                continue;
            }
            // `Foo.bar` is matched by its tail (`Foo` may be defined in another context).
            let token = token.rsplit('.').next().unwrap_or("").to_string();
            if common::char_len(&token) < MIN_TOKEN_CHARS || !IDENTIFIER_ONLY_RE.is_match(&token) {
                continue;
            }
            if !CASED_RE.is_match(&token) {
                continue;
            }
            out.push((index + 1, token));
        }
    }
    out
}

/// "A number of 2 or more + a structural unit". Numbers in prose such as 1 or 0 are not picked up. None if there is no
/// unit.
pub(super) fn count_claim_re(units: &[String]) -> Option<Regex> {
    let body: Vec<String> = units
        .iter()
        .filter(|unit| !unit.is_empty())
        .map(|unit| regex::escape(unit))
        .collect();
    if body.is_empty() {
        return None;
    }
    Regex::new(&format!(r"(?:\d{{2,}}|[2-9]){}*(?:{})", pytext::SPACE, body.join("|"))).ok()
}

/// The identifiers declared with a reason (`[docs.identifier_placeholders]`). One with an empty reason is not regarded
/// as declared.
pub(super) fn declared_identifiers(values: &[(String, Value)]) -> BTreeSet<String> {
    common::table(values, "IDENTIFIER_PLACEHOLDERS")
        .into_iter()
        .filter(|(_, why)| !pytext::strip(&common::value_text(why)).is_empty())
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 6 conditions for narrowing down.
    #[test]
    fn identifier_tokens_filter() {
        let cases: &[(&str, &str, &[&str])] = &[
            (
                "picks up identifiers with uppercase letters",
                "`CONFIG_DEFAULTS` を読む。",
                &["CONFIG_DEFAULTS"],
            ),
            ("picks up camelCase too", "`readPayload` を呼ぶ。", &["readPayload"]),
            (
                "removes a trailing `()`",
                "`harnessConfig()` を呼ぶ。",
                &["harnessConfig"],
            ),
            (
                "removes trailing punctuation",
                "`readPayload`, `emitOnce`.",
                &["readPayload", "emitOnce"],
            ),
            ("drops paths", "`guard/common.py` を読む。", &[]),
            ("drops npm scripts", "`check:docs` を回す。", &[]),
            ("drops flags", "`agent=codex` で呼ぶ。", &[]),
            (
                "drops a path even if its end is an identifier",
                "`lib/shared.CommandCatalog` を読む。",
                &[],
            ),
            (
                "drops an npm script even if its end is an identifier",
                "`check:docs.ConfigKey` を読む。",
                &[],
            ),
            (
                "drops a flag even if its end is an identifier",
                "`agent=codex.SomeName` を読む。",
                &[],
            ),
            (
                "drops anything with a file extension",
                "`hookutil.py` と `repoScan.ts` を読む。",
                &[],
            ),
            (
                "`Foo.bar` is matched by its last part",
                "`harnessConfig.readValues` を呼ぶ。",
                &["readValues"],
            ),
            ("drops fewer than 4 characters", "`cfg` と `ABC` を読む。", &[]),
            (
                "drops lowercase-only English words",
                "`payload` と `session` を読む。",
                &[],
            ),
            (
                "picks up even a lowercase-only word if it contains `_`",
                "`read_payload` を読む。",
                &["read_payload"],
            ),
            (
                "does not pick up anything with a space",
                "`git add -A` は使わない。",
                &[],
            ),
        ];
        for (label, body, want) in cases {
            let got: Vec<String> = identifier_tokens(body).into_iter().map(|(_, token)| token).collect();
            assert_eq!(got, want.to_vec(), "{label}: {body:?}");
        }
    }

    /// Countable claims (a number of 2 or more + a unit). If the units are empty, the pattern for matching is not
    /// built.
    #[test]
    fn count_claims() {
        let units: Vec<String> = ["つ", "本", "種"].map(String::from).to_vec();
        let pattern = count_claim_re(&units).expect("cannot build the match pattern although units were given");
        let cases = [
            ("2 or more + a counting unit is picked up", "見るのは 4 つ。", true),
            ("2 digits are picked up too", "止めるのは 14 種。", true),
            (
                "the space between the number and the counting unit is optional",
                "ADR は 9本ある。",
                true,
            ),
            (
                "1 is not picked up (a number in prose)",
                "設定は 1 ファイル、表は 1 つ。",
                false,
            ),
            ("0 is not picked up", "fail は 0 件。", false),
            ("not picked up without a counting unit", "実測は 67 件だった。", false),
        ];
        for (label, body, want) in cases {
            assert_eq!(pattern.is_match(body), want, "{label}: {body:?}");
        }
        assert!(
            count_claim_re(&[]).is_none(),
            "builds the match pattern although the units are empty"
        );
    }
}
