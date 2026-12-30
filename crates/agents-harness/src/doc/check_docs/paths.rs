//! The existence of file paths inside backticks (the same decision that ① of the check of the existence of references
//! and ⑥ go through).

use crate::doc::check_docs::reason;
use crate::doc::exemptions;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::{Problem, problem};
use crate::config;
use crate::config::value::Value;
use crate::delivery;
use crate::doc::common;
use crate::doc::slug::fence_step;
use crate::{languages, msg, process};

/// Notations that appear as a format rather than a path (brace expansion, abbreviated paths, glob, import syntax, URLs
/// with a scheme).
pub static NOT_A_PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[{}\[\]…*<>]|^@|^[a-z][a-z0-9+.-]*:").unwrap());
/// Mentions of an extension itself (`.md` / `.ts`).
pub static EXTENSION_ONLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\.[0-9A-Za-z]+$").unwrap());
/// The part enclosed in backticks (one that contains no whitespace).
static INLINE_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\s\x1c-\x1f]+)`").unwrap());

/// The extensions treated as paths (`[docs] path_extensions`).
pub fn path_extension_re(extensions: &[String]) -> Regex {
    let joined: Vec<String> = extensions.iter().map(|extension| regex::escape(extension)).collect();
    Regex::new(&format!(r"\.(?:{})$", joined.join("|"))).unwrap()
}

/// Extracts only path candidates from inside backticks (in order of appearance). ① (documents) and ⑥ (code comments)
/// use the same narrowing.
pub fn path_tokens(text: &str, extension_re: &Regex) -> Vec<String> {
    let mut out = Vec::new();
    for found in INLINE_TOKEN_RE.captures_iter(text) {
        let token = found[1].strip_prefix("./").unwrap_or(&found[1]);
        if !extension_re.is_match(token) || NOT_A_PATH.is_match(token) || EXTENSION_ONLY.is_match(token) {
            continue;
        }
        out.push(token.to_string());
    }
    out
}

/// The file path candidates inside backticks (in order of appearance, duplicates removed). Fences are not looked at.
fn extract_doc_paths(markdown: &str, extension_re: &Regex) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut fence = None;
    for (index, raw) in markdown.split('\n').enumerate() {
        if fence_step(raw, &mut fence) || fence.is_some() {
            continue;
        }
        for token in path_tokens(raw, extension_re) {
            if seen.insert(token.clone()) {
                out.push((index + 1, token));
            }
        }
    }
    out
}

/// Whether a candidate points outside the repository (looked at after folding `..`. An empty string also counts as
/// outside).
pub fn escapes_root(candidate: &str) -> bool {
    if candidate.is_empty() {
        return true;
    }
    let folded = crate::pypath::normpath(candidate);
    folded.starts_with('/') || folded == ".." || folded.starts_with("../")
}

/// Asks about one candidate only (the alternative route when the batch query fails).
fn ignored_one(candidate: &str) -> bool {
    process::git::git(
        &["check-ignore", "-q", "--no-index", "--", candidate],
        common::root(),
        15,
    )
    .is_some_and(|done| done.success())
}

/// The gitignore targets (generated or local-only, so they need not exist). A candidate that points outside the clone is
/// not given to git. If git exits with a status other than 0 or 1, the answer of the batch query is not trusted and
/// each candidate is asked again one at a time. The exchange is NUL-delimited.
fn ignored_paths(candidates: &[String]) -> BTreeSet<String> {
    let askable: Vec<&String> = candidates.iter().filter(|candidate| !escapes_root(candidate)).collect();
    if askable.is_empty() {
        return BTreeSet::new();
    }
    let input = askable
        .iter()
        .map(|candidate| candidate.as_str())
        .collect::<Vec<_>>()
        .join("\0");
    let Some(done) = common::git_input(&["check-ignore", "--stdin", "-z", "--no-index"], &input, 15) else {
        return BTreeSet::new();
    };
    if !matches!(done.code, Some(0 | 1)) {
        return askable
            .into_iter()
            .filter(|candidate| ignored_one(candidate))
            .cloned()
            .collect();
    }
    done.stdout
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

/// The form used for matching. Only a token that starts with `..` is folded from the directory of the file it is
/// written in.
pub fn resolved_token(rel: &str, token: &str) -> String {
    if !token.starts_with("..") {
        return token.to_string();
    }
    crate::pypath::normpath(&crate::pypath::join(crate::pypath::dirname(rel), token))
}

/// Judges the existence of (referrer, line, token). Returns (the failures, the number out of scope). ① and ⑥ go through
/// the same decision.
pub fn judge_paths(
    found: &[(String, usize, String)],
    values: &[(String, Value)],
    gone: &[&str],
    tracked: &BTreeSet<String>,
) -> (Vec<Problem>, usize) {
    let placeholders: BTreeSet<String> = exemptions::keys(values, "PATH_PLACEHOLDERS").into_iter().collect();
    let allow_suffix = config::typed::truthy(values, "ALLOW_SUFFIX_MATCH");
    let mut skipped = 0;
    let resolved: BTreeMap<(&str, &str), String> = found
        .iter()
        .map(|(rel, _, token)| ((rel.as_str(), token.as_str()), resolved_token(rel, token)))
        .collect();
    let unknown: BTreeSet<String> = resolved
        .iter()
        .filter(|((_, token), key)| !tracked.contains(*key) && !placeholders.contains(*token))
        .map(|(_, key)| key.clone())
        .collect();
    let ignored = ignored_paths(&unknown.into_iter().collect::<Vec<_>>());
    let suffixed = |key: &str| tracked.iter().any(|path| path.ends_with(&format!("/{key}")));
    let mut problems = Vec::new();
    for (rel, line, token) in found {
        let key = &resolved[&(rel.as_str(), token.as_str())];
        if tracked.contains(key) || placeholders.contains(token) || ignored.contains(key) {
            continue;
        }
        if languages::node::is_under(gone, key) {
            skipped += 1;
            continue;
        }
        if allow_suffix && suffixed(key) {
            continue;
        }
        if allow_suffix && delivery::tree::retired_by_name(key) {
            skipped += 1;
            continue;
        }
        let mut detail = msg!("docs.missing_path", "{token} が存在しない", token = token);
        if !allow_suffix && suffixed(key) {
            let matches: Vec<&str> = tracked
                .iter()
                .filter(|path| path.ends_with(&format!("/{key}")))
                .take(3)
                .map(String::as_str)
                .collect();
            detail = msg!(
                "docs.relative_path",
                "{token} はリポジトリのルートからのパスで書く: {matches}",
                token = token,
                matches = matches.join(" / ")
            );
        }
        problems.push(problem(rel, *line, token, reason::MISSING_PATH, &detail));
    }
    (problems, skipped)
}

/// What `check_paths` came to: the failures, the number of paths looked at, and the number out of scope.
pub(crate) struct PathCheck {
    pub problems: Vec<Problem>,
    pub looked: usize,
    pub skipped: usize,
}

/// Whether the paths inside backticks exist.
pub fn check_paths(targets: &[String], values: &[(String, Value)], gone: &[&str]) -> PathCheck {
    let extension_re = path_extension_re(&config::typed::texts(values, "PATH_EXTENSIONS"));
    let mut found = Vec::new();
    for rel in targets {
        let Some(body) = common::read_text(&common::root().join(rel)) else {
            continue;
        };
        for (line, token) in extract_doc_paths(&body, &extension_re) {
            found.push((rel.clone(), line, token));
        }
    }
    let tracked: BTreeSet<String> = common::tracked(&[]).into_iter().collect();
    let (problems, skipped) = judge_paths(&found, values, gone, &tracked);
    PathCheck {
        problems,
        looked: found.len(),
        skipped,
    }
}
