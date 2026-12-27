//! Backlinks from referrers: whether the document that the referrer line of an ADR names references that ADR.

use std::sync::LazyLock;

use regex::Regex;

use super::{STATUS_LINE, adr_docs, adr_number, field_value, re};
use crate::config::value::Value;
use crate::doc::check_docs::{Problem, problem};
use crate::doc::{adr_rules, common};
use crate::{msg, pytext};

/// The referrer line (`参照元`, `Referenced by`).
static SOURCE_LINE: LazyLock<Regex> = LazyLock::new(|| re(r"^-\s*(?:参照元|(?i:referenced\s+by))\s*[:：]\s*(.*)$"));
/// A link picked up from the referrer line (applied after folding what is inside full-width parentheses).
static REF_TARGET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\(([^)\s\x1c-\x1f#]+)(?:#[^)]*)?\)").unwrap());
/// The words of withdrawal (`adr_rules::RETIRED_WORDS`), at the start of the status only: an ADR that says "adopted … one part
/// replaced" is still in force and is still checked.
static WITHDRAWN_RE: LazyLock<Regex> = LazyLock::new(|| re(&format!("^(?:{})", adr_rules::RETIRED_WORDS)));
static PAREN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"（[^（）]*）"));

/// Whether the document that the referrer line of an ADR names actually references that ADR (replaced ADRs are out of
/// scope).
pub fn check_adr_backlinks(values: &[(String, Value)]) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (rel, text) in adr_docs(values) {
        let status = field_value(&text, &STATUS_LINE);
        if WITHDRAWN_RE.is_match(pytext::strip(&status)) {
            continue;
        }
        let block = field_value(&text, &SOURCE_LINE);
        if pytext::strip(&block).is_empty() {
            continue;
        }
        let mut folded = block;
        for _ in 0..3 {
            folded = PAREN_RE.replace_all(&folded, "").into_owned();
        }
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        let number = adr_number(&rel);
        let mention = Regex::new(&format!("ADR{}*{}", pytext::SPACE, regex::escape(&number))).unwrap();
        for found in REF_TARGET.captures_iter(&folded) {
            let target = &found[1];
            if !target.ends_with(".md") {
                continue;
            }
            let resolved = crate::pypath::normpath(&crate::pypath::join(crate::pypath::dirname(&rel), target));
            let Some(body) = common::read_text(&common::root().join(&resolved)) else {
                continue;
            };
            if body.contains(&name) || mention.is_match(&body) || body.contains(&format!("[{number}]")) {
                continue;
            }
            problems.push(problem(
                &rel,
                0,
                &resolved,
                "adr-no-backlink",
                &msg!(
                    "docs.adr_no_backlink",
                    "参照元に挙げた {referrer} が、この ADR を参照していない",
                    referrer = resolved
                ),
            ));
        }
    }
    problems
}
