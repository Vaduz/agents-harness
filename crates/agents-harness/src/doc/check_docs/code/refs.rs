//! The references from code to documents (`<document>#<heading>`), and whether the document and the heading exist.

use crate::doc::check_docs::reason;
use std::collections::BTreeMap;

use crate::config;
use crate::config::value::Value;
use crate::doc::check_docs::links::target::{Site, anchors_of, missing_anchor_problem, no_anchor_problem};
use crate::doc::check_docs::{Caches, Problem, problem};
use crate::doc::common;
use crate::doc::slug::letter_number_mark;
use crate::{languages, msg, pytext};

/// Whether a character can be used in a slug (the set that slugs keep + `%` of URL encoding).
fn is_slug_char(ch: char) -> bool {
    letter_number_mark(ch) || matches!(ch, '-' | '_' | '%')
}

/// A reference from a file to a document (`anchor` is None when the reference has no `#`, and `in_comment` tells whether
/// it is inside a comment).
pub(super) struct DocRef {
    pub(super) line: usize,
    pub(super) doc: String,
    pub(super) anchor: Option<String>,
    pub(super) in_comment: bool,
}

/// References from a source to a document. Matches in order of length, and discards a match whose preceding character
/// is `/` or a character that makes up a word. The anchor is cut at the characters usable in a slug only.
pub(super) fn extract_code_doc_refs(source: &str, docs: &[String], starts: &BTreeMap<usize, usize>) -> Vec<DocRef> {
    let mut ordered: Vec<&String> = docs.iter().collect();
    ordered.sort_by_key(|doc| std::cmp::Reverse(common::char_len(doc)));
    let mut out = Vec::new();
    for (index, line) in source.split('\n').enumerate() {
        let number = index + 1;
        let candidates: Vec<(&String, Vec<char>)> = ordered
            .iter()
            .filter(|doc| line.contains(doc.as_str()))
            .map(|doc| (*doc, doc.chars().collect()))
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let start = starts.get(&number).copied();
        let mut at = 0;
        while at < chars.len() {
            let Some((hit, hit_chars)) = candidates.iter().find(|(_, doc)| chars[at..].starts_with(doc)) else {
                at += 1;
                continue;
            };
            if at > 0 {
                let before = chars[at - 1];
                if before == '/' || pytext::is_alnum(before) || matches!(before, '_' | '.' | '-') {
                    at += 1;
                    continue;
                }
            }
            let mut cursor = at + hit_chars.len();
            let mut anchor = None;
            if chars.get(cursor) == Some(&'#') {
                cursor += 1;
                let from = cursor;
                while cursor < chars.len() && is_slug_char(chars[cursor]) {
                    cursor += 1;
                }
                anchor = Some(chars[from..cursor].iter().collect());
            }
            out.push(DocRef {
                line: number,
                doc: (*hit).clone(),
                anchor,
                in_comment: start.is_some_and(|start| at >= start),
            });
            at = cursor;
        }
    }
    out
}

/// The entry files that may be named without an anchor (the table of contents, and README.md and CLAUDE.md at the
/// root).
pub(super) fn entry_points(values: &[(String, Value)]) -> Vec<String> {
    [
        config::typed::text(values, "INDEX"),
        "README.md".to_string(),
        "CLAUDE.md".to_string(),
    ]
    .into_iter()
    .filter(|name| !name.is_empty())
    .collect()
}

/// What the check of one reference found.
pub(super) enum RefVerdict {
    Fine,
    /// The document is under a location that was deleted, so the reference is left out of the check.
    Skipped,
    Failed(Problem),
}

/// Whether the document of a reference in code or in a config file exists, and whether its heading exists. A reference in a
/// comment must name the heading when `anchor_required` is `Some` (the entry files that need no heading); a reference
/// without a `#` is otherwise not checked for the heading.
pub(super) fn check_doc_ref(
    from: &str,
    reference: &DocRef,
    anchor_required: Option<&[String]>,
    gone: &[&str],
    caches: &mut Caches,
) -> RefVerdict {
    let DocRef {
        line,
        doc,
        anchor,
        in_comment,
    } = reference;
    if !common::root().join(doc).is_file() {
        if languages::node::is_under(gone, doc) {
            return RefVerdict::Skipped;
        }
        return RefVerdict::Failed(problem(
            from,
            *line,
            doc,
            reason::MISSING_FILE,
            &msg!("docs.missing_file", "{doc} が存在しない", doc = doc),
        ));
    }
    match anchor.as_deref() {
        None | Some("") => match anchor_required {
            Some(entries) if *in_comment && !entries.iter().any(|entry| entry == doc) => {
                RefVerdict::Failed(no_anchor_problem(
                    Site {
                        from,
                        line: *line,
                        raw: doc,
                    },
                    doc,
                ))
            }
            _ => RefVerdict::Fine,
        },
        Some(anchor) => {
            let anchors = anchors_of(caches, &common::root().join(doc));
            if anchors.iter().any(|known| known == anchor) {
                return RefVerdict::Fine;
            }
            let raw = format!("{doc}#{anchor}");
            let site = Site {
                from,
                line: *line,
                raw: &raw,
            };
            RefVerdict::Failed(missing_anchor_problem(site, doc, anchor, anchors))
        }
    }
}
