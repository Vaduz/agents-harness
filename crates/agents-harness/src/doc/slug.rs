//! The rule for the slug of a heading, and how headings and fences are read in Markdown.
//!
//! The document check (`check_docs::links`), the sweep of the ledger (`link_sweep`), the table of sections of the
//! translations (`i18n::sections`), and the developer subcommands that check the links of the bundled documents all use
//! this one rule, so that the slug in a table does not drift from the slug of the check.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::pytext;

fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace(r"\s", pytext::SPACE)).unwrap()
}

pub use crate::markdown::{HEADING_RE, fence_step};
static HASHES_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^#+\s*"));
static MD_LINK_TEXT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap());
static SLUG_CHAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}\p{M}]$").unwrap());

/// Whether a character is in the category of letters, numbers, or combining marks (`unicodedata.category(char)[0] in
/// ("L", "N", "M")`).
pub fn letter_number_mark(ch: char) -> bool {
    let mut buffer = [0u8; 4];
    SLUG_CHAR_RE.is_match(ch.encode_utf8(&mut buffer))
}

/// Makes a GitHub-compatible slug from a heading line.
pub fn slugify_heading(heading: &str) -> String {
    let text = HEADING_RE.replace(heading, "");
    let text = HASHES_RE.replace(&text, "");
    let text = MD_LINK_TEXT_RE.replace_all(&text, "${1}");
    let text = pytext::strip(&text).to_lowercase();
    let mut out = String::new();
    for ch in text.chars() {
        if pytext::is_space(ch) {
            out.push('-');
        } else if ch == '-' || ch == '_' || letter_number_mark(ch) {
            out.push(ch);
        }
    }
    out
}

/// Extracts only the heading lines. Inside fences is not looked at.
pub fn heading_lines(markdown: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut fence = None;
    for line in markdown.split('\n') {
        if fence_step(line, &mut fence) {
            continue;
        }
        if fence.is_none() && HEADING_RE.is_match(line) {
            out.push(line);
        }
    }
    out
}

/// A list of (depth, heading text, anchor). `-1`, `-2` are appended to the second and later occurrences of the same
/// slug.
pub fn heading_entries(markdown: &str, max_depth: usize) -> Vec<(usize, String, String)> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for line in heading_lines(markdown) {
        let depth = HEADING_RE.captures(line).map_or(0, |found| found[1].len());
        let base = slugify_heading(line);
        let count = seen.get(&base).copied().unwrap_or(0);
        seen.insert(base.clone(), count + 1);
        let anchor = if count == 0 { base } else { format!("{base}-{count}") };
        if depth <= max_depth {
            out.push((depth, pytext::strip(&HASHES_RE.replace(line, "")).to_string(), anchor));
        }
    }
    out
}

/// The anchors that the document provides (in order of appearance).
pub fn heading_anchors(markdown: &str) -> Vec<String> {
    heading_entries(markdown, usize::MAX)
        .into_iter()
        .map(|(_, _, anchor)| anchor)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_like_github() {
        let cases = [
            ("git-操作", "# Git 操作"),
            ("エージェント運用の原則", "# エージェント運用の原則"),
            ("パイプライン", "## パイプライン"),
            ("決定", "### 決定"),
            ("設定を埋める", "# 設定を埋める"),
            ("agentsmd-は目次だけ", "# AGENTS.md は目次だけ"),
            ("a-b-c", "# a b c"),
            ("hello-world", "# Hello, World!"),
            ("adr-0003", "# [ADR 0003](./0003-x.md)"),
            ("整形prettier", "# 整形（prettier）"),
            ("ab", "# a・b"),
            ("a-b_c", "# a-b_c"),
            ("2026-09-19-の追記", "# 2026-09-19 の追記"),
        ];
        for (want, line) in cases {
            assert_eq!(slugify_heading(line), want, "{line:?}");
        }
    }

    #[test]
    fn anchors_skip_fences_and_number_duplicates() {
        let fenced = "# 見出し\n\n```bash\n# これはコメントであって見出しではない\necho x\n```\n\n## 本当の見出し\n";
        assert_eq!(heading_anchors(fenced), vec!["見出し", "本当の見出し"]);
        assert_eq!(
            heading_anchors("# 決定\n\n本文\n\n# 決定\n\n本文\n\n# 決定\n"),
            vec!["決定", "決定-1", "決定-2"]
        );
    }
}
