//! References to documents that do not exist (⑤): tokens that look like `.md` that neither exist nor are declared.

use crate::doc::check_docs::reason;
use crate::doc::exemptions;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::config;
use crate::config::value::Value;
use crate::delivery;
use crate::doc::check_docs::paths::{EXTENSION_ONLY, NOT_A_PATH, escapes_root, resolved_token};
use crate::doc::check_docs::{Problem, problem};
use crate::doc::common;
use crate::{languages, msg, pytext};

/// A token that looks like `.md`. Takes up to the path separator and the extension as one.
static MD_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9A-Za-z_.\-/]+\.md").unwrap());
/// If the token is immediately preceded by one of these, it is only a piece cut out of a format and not a reference.
const FORMAT_BEFORE: &[char] = &['{', '}', '[', ']', '…', '*', '<', '>', '@', '~', ':'];

/// Whether, after a token that looks like `.md` (byte position `end`), a character that makes up a word follows. If so,
/// it is not a document name but part of another word (the field access of Rust such as `tm.mday`). A form where a
/// character that makes up a word follows after a `.` (a name with a further extension such as `README.md.seed`)
/// is also not the name of a `.md` document. A `.` at the end of a sentence is not followed by a
/// character that makes up a word, so it is picked up.
fn continues_word(line: &str, end: usize) -> bool {
    let word = |ch: char| pytext::is_alnum(ch) || ch == '_';
    let mut rest = line[end..].chars();
    match rest.next() {
        Some('.') => rest.next().is_some_and(word),
        Some(after) => word(after),
        None => false,
    }
}

/// Drops, among the tokens that look like `.md`, those that neither exist nor are declared (⑤). Returns (the failures,
/// the number out of scope).
pub(super) fn check_unknown_docs(
    rel: &str,
    source: &str,
    values: &[(String, Value)],
    gone: &[&str],
    tracked: &[String],
) -> (Vec<Problem>, usize) {
    if !config::typed::texts(values, "PATH_EXTENSIONS")
        .iter()
        .any(|extension| extension == "md")
    {
        return (Vec::new(), 0);
    }
    let placeholders: BTreeSet<String> = exemptions::keys(values, "PATH_PLACEHOLDERS").into_iter().collect();
    let allow_suffix = config::typed::truthy(values, "ALLOW_SUFFIX_MATCH");
    let mut problems = Vec::new();
    let mut skipped = 0;
    let mut seen: BTreeSet<(usize, String)> = BTreeSet::new();
    for (index, line) in source.split('\n').enumerate() {
        let number = index + 1;
        for found in MD_TOKEN_RE.find_iter(line) {
            let token = found.as_str();
            if line[..found.start()]
                .chars()
                .next_back()
                .is_some_and(|before| FORMAT_BEFORE.contains(&before))
            {
                continue;
            }
            if continues_word(line, found.end()) {
                continue;
            }
            if NOT_A_PATH.is_match(token) || EXTENSION_ONLY.is_match(token) || placeholders.contains(token) {
                continue;
            }
            let key = resolved_token(rel, token);
            if !escapes_root(&key) {
                if common::root().join(&key).is_file() {
                    continue;
                }
                if allow_suffix && tracked.iter().any(|path| path.ends_with(&format!("/{key}"))) {
                    continue;
                }
            }
            if languages::node::is_under(gone, token)
                || (allow_suffix && !escapes_root(&key) && delivery::tree::retired_by_name(&key))
            {
                skipped += 1;
                continue;
            }
            if !seen.insert((number, token.to_string())) {
                continue;
            }
            problems.push(problem(
                rel,
                number,
                token,
                reason::UNKNOWN_DOC,
                &msg!(
                    "docs.unknown_doc",
                    "{token} が存在しない。外部の文書の名前なら、理由を添えて [docs.path_placeholders] に追加する",
                    token = token
                ),
            ));
        }
    }
    (problems, skipped)
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    /// A form where a character that makes up a word follows `.md` (field access) is not picked up as a document name.
    /// A form followed by a delimiter is picked up.
    #[test]
    fn md_token_must_end_the_word() {
        let line = "tm.mday + link.md_count; see docs/a.md, (b.md) c.md";
        let kept: Vec<&str> = MD_TOKEN_RE
            .find_iter(line)
            .filter(|found| !continues_word(line, found.end()))
            .map(|found| found.as_str())
            .collect();
        assert_eq!(kept, vec!["docs/a.md", "b.md", "c.md"]);
        // A name with a further extension (`.md.seed` of a template seed) is not picked up, and a
        // `.` at the end of a sentence is picked up.
        let line = "template/README.md.seed と d.md. と e.md.";
        let kept: Vec<&str> = MD_TOKEN_RE
            .find_iter(line)
            .filter(|found| !continues_word(line, found.end()))
            .map(|found| found.as_str())
            .collect();
        assert_eq!(kept, vec!["d.md", "e.md"]);
    }
}
