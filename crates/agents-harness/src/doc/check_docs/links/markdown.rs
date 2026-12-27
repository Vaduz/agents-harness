//! Reading the links out of Markdown (`[text](target#anchor)`) and where a link points.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::doc::common;
use crate::doc::slug::fence_step;
use crate::pytext;

pub static INLINE_CODE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`[^`]*`").unwrap());
static LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"\]\({s}*<?([^)\s\x1c-\x1f>]+)>?{s}*\)", s = pytext::SPACE)).unwrap());
static SCHEME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z0-9+.-]*:").unwrap());

/// Splits a link target into (target, anchor). An external URL or `mailto:` gives None (not checked).
pub(super) fn split_link_target(url: &str) -> Option<(String, Option<String>)> {
    if SCHEME_RE.is_match(url) {
        return None;
    }
    let (target, anchor) = match url.find('#') {
        Some(at) => (&url[..at], Some(url[at + 1..].to_string())),
        None => (url, None),
    };
    let target = target.strip_prefix("./").unwrap_or(target).to_string();
    if target.is_empty() && anchor.is_none() {
        return None;
    }
    Some((target, anchor))
}

/// A link `[text](target#anchor)` written in Markdown (`raw` is the target as written, `anchor` is None when it has no
/// `#`).
pub struct MarkdownLink {
    pub line: usize,
    pub raw: String,
    pub target: String,
    pub anchor: Option<String>,
}

/// Extracts `[text](target#anchor)`. Inside fences and inline code is not looked at.
pub fn extract_links(markdown: &str) -> Vec<MarkdownLink> {
    let mut out = Vec::new();
    let mut fence = None;
    for (index, raw) in markdown.split('\n').enumerate() {
        if fence_step(raw, &mut fence) || fence.is_some() {
            continue;
        }
        let line = INLINE_CODE_RE.replace_all(raw, "");
        for found in LINK_RE.captures_iter(&line) {
            if let Some((target, anchor)) = split_link_target(&found[1]) {
                out.push(MarkdownLink {
                    line: index + 1,
                    raw: found[1].to_string(),
                    target,
                    anchor,
                });
            }
        }
    }
    out
}

/// The target of a link (relative to the directory of the referrer. If target is empty, the referrer itself).
pub(super) fn link_destination(rel: &str, target: &str) -> std::path::PathBuf {
    let source = common::root().join(rel);
    if target.is_empty() {
        source
    } else {
        source
            .parent()
            .map_or_else(|| source.clone(), Path::to_path_buf)
            .join(target)
    }
}

/// The decision table (a set of functions).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_skip_external_inline_code_and_fences() {
        let doc = "# 見出し\n\n普通のリンク [a](./a.md#節) と [b](../b.md)。\n\
                   外部は飛ばす [c](https://example.invalid/x) と [d](mailto:x@example.invalid)。\n\
                   インラインコードの中は見ない: `[e](./missing.md#x)`\n\n```\n[f](./fenced.md#x)\n```\n\n~~~\n[g](./tilde.md#x)\n~~~\n";
        let found: Vec<(String, Option<String>)> = extract_links(doc)
            .into_iter()
            .map(|link| (link.target, link.anchor))
            .collect();
        assert_eq!(
            found,
            vec![
                ("a.md".to_string(), Some("節".to_string())),
                ("../b.md".to_string(), None)
            ]
        );
    }
}
