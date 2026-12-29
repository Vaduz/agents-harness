//! Whether the file and the heading a link points at exist, and the anchors of a document (the finding for a heading
//! that does not exist is shared with the references from code).

use crate::doc::check_docs::reason;
use std::path::Path;

use super::labels::check_labels;
use super::markdown::{MarkdownLink, extract_links, link_destination};
use crate::config;
use crate::config::value::Value;
use crate::doc::check_docs::{Caches, Problem, problem};
use crate::doc::common;
use crate::doc::slug::heading_anchors;
use crate::{languages, msg};

/// Candidates for what a typo or a rename should be corrected to (up to 3).
pub fn suggest_anchors(wanted: &str, anchors: &[String]) -> Vec<String> {
    let key = wanted.replace('-', "");
    anchors
        .iter()
        .filter(|anchor| {
            let bare = anchor.replace('-', "");
            !key.is_empty() && (bare.contains(&key) || key.contains(&bare))
        })
        .take(3)
        .cloned()
        .collect()
}

/// Where a reference was written and how: the file, the line, and the reference as written.
#[derive(Clone, Copy)]
pub struct Site<'a> {
    pub from: &'a str,
    pub line: usize,
    pub raw: &'a str,
}

/// The finding for a document that exists but has no such heading, with the headings close to it as suggestions. `shown`
/// is the name of the document in the message.
pub fn missing_anchor_problem(site: Site, shown: &str, anchor: &str, anchors: &[String]) -> Problem {
    let mut row = problem(
        site.from,
        site.line,
        site.raw,
        reason::MISSING_ANCHOR,
        &msg!(
            "docs.missing_anchor",
            "{doc} に見出し `#{anchor}` が無い",
            doc = shown,
            anchor = anchor
        ),
    );
    row.suggestions = Some(suggest_anchors(anchor, anchors));
    row
}

/// The finding for a reference to a document without naming a heading with `#`. `shown` is the name of the document in
/// the message.
pub fn no_anchor_problem(site: Site, shown: &str) -> Problem {
    problem(
        site.from,
        site.line,
        site.raw,
        reason::NO_ANCHOR,
        &msg!(
            "docs.no_anchor",
            "{doc} へのリンクに見出しが無い。`#` の後に見出しを指定する",
            doc = shown
        ),
    )
}

/// The anchors of a document (read only once by the path of the real file).
pub fn anchors_of<'a>(caches: &'a mut Caches, path: &Path) -> &'a [String] {
    let key = common::resolve(path).to_string_lossy().into_owned();
    caches
        .anchors
        .entry(key)
        .or_insert_with(|| common::read_text(path).map_or_default(|body| heading_anchors(&body)))
}

/// Looks at the links of one .md. Returns (the failures, the number excluded from the check).
pub fn check_file(rel: &str, values: &[(String, Value)], caches: &mut Caches, gone: &[&str]) -> (Vec<Problem>, usize) {
    let Some(body) = common::read_text(&common::root().join(rel)) else {
        return (
            vec![problem(
                rel,
                0,
                "",
                "unreadable",
                &msg!("docs.unreadable", "ファイルを読み取れない"),
            )],
            0,
        );
    };
    let require_anchor = config::typed::truthy(values, "REQUIRE_ANCHOR");
    let mut problems = Vec::new();
    let mut skipped = 0;
    for MarkdownLink {
        line,
        raw,
        target,
        anchor,
    } in extract_links(&body)
    {
        let site = Site {
            from: rel,
            line,
            raw: &raw,
        };
        let resolved = link_destination(rel, &target);
        let shown = common::shown(&resolved).unwrap_or_else(|| common::pure(&resolved).to_string_lossy().into_owned());
        if !resolved.exists() {
            if languages::node::is_under(gone, &shown) {
                skipped += 1;
                continue;
            }
            problems.push(problem(rel, line, &raw, reason::MISSING_FILE, &shown));
            continue;
        }
        let is_markdown = resolved.is_file() && common::is_markdown_name(&resolved);
        let Some(anchor) = anchor else {
            if require_anchor && is_markdown {
                problems.push(no_anchor_problem(site, &shown));
            }
            continue;
        };
        if !is_markdown {
            problems.push(problem(
                rel,
                line,
                &raw,
                "anchor-on-non-markdown",
                &msg!(
                    "docs.anchor_on_non_markdown",
                    "{doc} には見出しが無いので、`#` を付けない",
                    doc = shown
                ),
            ));
            continue;
        }
        let anchors = anchors_of(caches, &resolved);
        if !anchors.contains(&anchor) {
            problems.push(missing_anchor_problem(site, &shown, &anchor, anchors));
        }
    }
    problems.extend(check_labels(rel, &body, caches));
    (problems, skipped)
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_anchors_for_a_typo() {
        assert_eq!(
            suggest_anchors("git操作", &["git-操作".to_string(), "別の節".to_string()]),
            vec!["git-操作"]
        );
    }
}
