//! Rewrites the mentions and the links in delivered `.md` files into a form that opens in a repository that has the
//! harness installed (→
//! docs/decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える).
//!
//! Two things are rewritten. A mention (`src/agents_harness…`) becomes the path at the destination or the path inside
//! the package (`agents_harness/…`), and the relative path of a Markdown link becomes a form that points to the same
//! file at the destination. Link forms inside inline code and fences are examples, so they are left alone. The places
//! that are not rewritten are in `keeps`. Positions are counted in bytes (the result is the same as counting in
//! characters, as long as each is consistent within itself).
//!
//! Translations of delivered documents (→
//! docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める). A translation (`locales/<language>/<path of the
//! original>`) has its links resolved in the translation's location, and its destination is decided by the original's
//! path. For a link that points to a file whose translation in the configured language is delivered, the anchor is
//! mapped to the translation's slug by the correspondence table (so that a link from a file without a translation to a
//! file whose translation was delivered lands on the heading at the destination).

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;

use super::keeps::{KEEPS, Keeps, kept_spans_with};
use super::markup::{code_spans, inside};
use crate::i18n::{Lang, sections};
use crate::pypath::{dirname, join, normpath, relpath};
use crate::{data, msg};

/// The head (`agents_harness/…`) used when a delivered document mentions a package file that is not delivered. A
/// logical name separate from the location (`data::PACKAGE_DIR`), kept separately so that moving the location does not
/// change the text in derived repositories (→
/// docs/decisions/architecture.md#届けるデータの置き場は移さず定数を-1-か所にする).
const PACKAGE_NAME: &str = "agents_harness";

/// Extensions of the delivered files to rewrite.
pub const REWRITE_SUFFIXES: &[&str] = &[".md"];

fn reference() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // Instead of the lookbehind `(?<![A-Za-z0-9_./-])`, the 1 byte before the found position is checked with
    // `preceded_by_path`.
    RE.get_or_init(|| Regex::new(&format!(r"{}(?:/[A-Za-z0-9_.\-/]*)?", regex::escape(data::PACKAGE_DIR))).unwrap())
}

fn link() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\]\(([^()\s]+)\)").unwrap())
}

/// Whether the 1 character before a mention is a path character (`[A-Za-z0-9_./-]`).
fn preceded_by_path(text: &str, start: usize) -> bool {
    text[..start]
        .bytes()
        .last()
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || b"_./-".contains(&byte))
}

/// Where the path `rel` inside the package is placed in a repository that has the harness installed. None if it is not
/// delivered.
pub fn moved(rel: &str, pairs: &[(String, String)]) -> Option<String> {
    for (source, dest) in pairs {
        if source.ends_with('/') {
            let base = source.trim_end_matches('/');
            if rel == base || rel.starts_with(source.as_str()) {
                return Some(format!("{}{}", dest.trim_end_matches('/'), &rel[base.len()..]));
            }
        } else if rel == source {
            return Some(dest.clone());
        }
    }
    None
}

/// Whether that path exists inside the package (a file or a directory). Looked up in the list of tracked files that
/// build.rs wrote.
struct Package {
    files: HashSet<&'static str>,
}

impl Package {
    fn new() -> Self {
        Package {
            files: data::package_paths().into_iter().collect(),
        }
    }

    fn is_file(&self, path: &str) -> bool {
        self.files.contains(path)
    }

    /// The empty path is the root of the package (it exists if it has even one file).
    fn exists(&self, path: &str) -> bool {
        let dir = if path.is_empty() {
            String::new()
        } else {
            format!("{path}/")
        };
        self.is_file(path) || self.files.iter().any(|file| file.starts_with(&dir))
    }
}

/// The rewrite destination of a mention (`src/agents_harness…`). None for one that is not inside the package (not
/// rewritten).
fn reference_target(reference: &str, pairs: &[(String, String)], package: &Package) -> Option<String> {
    let rel = reference[data::PACKAGE_DIR.len()..].trim_start_matches('/');
    if let Some(dest) = moved(rel, pairs) {
        return Some(dest);
    }
    // A path that exists in the package becomes the path inside the package.
    if package.exists(rel.trim_end_matches('/')) {
        return Some(format!("{PACKAGE_NAME}/{rel}"));
    }
    None
}

/// Rewrites the body of a delivered `.md` (path `source` inside the package) as one delivered in the language of the
/// original. Returns (the rewritten body, what could not be rewritten).
pub fn rewrite(source: &str, text: &str, pairs: &[(String, String)]) -> (String, Vec<String>) {
    rewrite_with(source, text, pairs, Lang::Ja, KEEPS)
}

/// Rewrites a delivered `.md` as one delivered in the configured language `lang`. `source` is the path inside the
/// package of the file that was read (for a translation, `locales/<language>/<path of the original>`).
pub fn rewrite_in(source: &str, text: &str, pairs: &[(String, String)], lang: Lang) -> (String, Vec<String>) {
    rewrite_with(source, text, pairs, lang, KEEPS)
}

/// Makes a link's anchor the slug of the language of the document at the destination. `target` is the path of the
/// link's original target, and `into_translation` is whether the link pointed into the translations' location (a link
/// from a translation to a translation is already written with the translation's slug).
fn delivered_anchor<'a>(anchor: &'a str, target: &str, into_translation: bool, lang: Lang) -> &'a str {
    if into_translation || !sections::has_translation(lang, target) {
        return anchor;
    }
    sections::translated_slug(sections::bundled(lang), target, anchor).unwrap_or(anchor)
}

fn rewrite_with(
    source: &str,
    text: &str,
    pairs: &[(String, String)],
    lang: Lang,
    keeps: Keeps,
) -> (String, Vec<String>) {
    let package = Package::new();
    let original = sections::strip_locale(source).map_or(source, |(_, rel)| rel);
    let dest = moved(original, pairs).unwrap_or_else(|| original.to_string());
    let kept = kept_spans_with(source, text, keeps);
    let code = code_spans(text);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut links: Vec<(usize, usize)> = Vec::new();
    let mut left: Vec<String> = Vec::new();
    for found in link().captures_iter(text) {
        let group = found.get(1).unwrap();
        let (start, end) = (group.start(), group.end());
        if inside(&code, start, end) {
            continue;
        }
        // For a link inside a place that is not rewritten, the path is kept and only the anchor is made the slug of the
        // language at the destination.
        let kept_link = inside(&kept, start, end);
        links.push((start, end));
        let target = group.as_str();
        let (path, anchor) = match target.split_once('#') {
            Some((path, anchor)) => (path, Some(anchor)),
            None => (target, None),
        };
        if path.is_empty() || path.contains("://") || path.starts_with('/') || path.starts_with("mailto:") {
            continue;
        }
        let resolved = normpath(&join(dirname(source), path));
        let (into_translation, resolved) = match sections::strip_locale(&resolved) {
            Some((_, rel)) => (true, rel.to_string()),
            None => (false, resolved),
        };
        let there = if resolved.starts_with("..") {
            None
        } else {
            moved(&resolved, pairs)
        };
        let Some(there) = there else {
            if !kept_link {
                left.push(msg!("delivery.rewrite.link", "リンク {target}", target = target));
            }
            continue;
        };
        let shown = anchor.map(|anchor| delivered_anchor(anchor, &resolved, into_translation, lang));
        let same_path = kept_link || normpath(&join(dirname(&dest), path)) == there;
        if !same_path || shown != anchor {
            let suffix = shown.map_or_default(|anchor| format!("#{anchor}"));
            let path = if same_path {
                path.to_string()
            } else {
                relpath(&there, dirname(&dest))
            };
            edits.push((start, end, format!("{path}{suffix}")));
        }
    }
    for found in reference().find_iter(text) {
        if preceded_by_path(text, found.start()) {
            continue;
        }
        let reference = found.as_str().trim_end_matches('.');
        let (start, end) = (found.start(), found.start() + reference.len());
        if inside(&kept, start, end) || links.iter().any(|(a, b)| *a < end && start < *b) {
            continue;
        }
        match reference_target(reference, pairs, &package) {
            None => left.push(reference.to_string()),
            Some(target) if target != reference => edits.push((start, end, target)),
            Some(_) => {}
        }
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut out = text.to_string();
    for (start, end, new) in edits {
        out.replace_range(start..end, &new);
    }
    (out, left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::rewrite::keeps::stale_keeps;

    fn pairs() -> Vec<(String, String)> {
        vec![
            ("docs/".to_string(), ".agents/harness/docs/".to_string()),
            ("skills/".to_string(), ".agents/skills/".to_string()),
            ("bin/bootstrap".to_string(), ".agents/harness/bin/bootstrap".to_string()),
        ]
    }

    #[test]
    fn references_are_rewritten_and_links_only_outside_code() {
        // Mentions are rewritten even inside inline code. A link form inside code is an example, so it is left alone.
        let text = "see src/agents_harness/bin/bootstrap and `src/agents_harness/bin/bootstrap`.\n\
                    [p](../skills/x.md#h) `[q](../skills/x.md)` [d](./a.md) [n](../nothing.md)\n";
        let (out, left) = rewrite("docs/b.md", text, &pairs());
        assert!(
            out.starts_with("see .agents/harness/bin/bootstrap and `.agents/harness/bin/bootstrap`."),
            "{out}"
        );
        assert!(
            out.contains("[p](../../skills/x.md#h) `[q](../skills/x.md)` [d](./a.md)"),
            "{out}"
        );
        assert_eq!(left, vec!["リンク ../nothing.md".to_string()]);
    }

    #[test]
    fn preceded_reference_is_left_alone() {
        let (out, _) = rewrite("docs/b.md", "./src/agents_harness/bin/bootstrap\n", &pairs());
        assert_eq!(out, "./src/agents_harness/bin/bootstrap\n");
    }

    fn rule_pairs() -> Vec<(String, String)> {
        vec![
            ("docs/".to_string(), ".agents/harness/docs/".to_string()),
            ("skills/x/".to_string(), ".agents/skills/x/".to_string()),
        ]
    }

    #[test]
    fn reference_rules() {
        // (description, body, string that should be present after the rewrite, what should remain unrewritten)
        let rows: &[(&str, &str, &str, &[&str])] = &[
            (
                "delivered",
                "`src/agents_harness/docs/a.md#見出し`",
                "`.agents/harness/docs/a.md#見出し`",
                &[],
            ),
            (
                "with a leading ./",
                "`bun test ./src/agents_harness/code`",
                "`bun test ./src/agents_harness/code`",
                &[],
            ),
            (
                "a . at the end of a sentence is not part of the reference",
                "src/agents_harness/harness-tools.toml.",
                "agents_harness/harness-tools.toml.",
                &[],
            ),
            (
                "a package directory that is not delivered",
                "`src/agents_harness/code/` の下",
                "`agents_harness/code/` の下",
                &[],
            ),
            (
                "package root",
                "`src/agents_harness/` の下",
                "`agents_harness/` の下",
                &[],
            ),
            (
                "data that is not delivered",
                "`src/agents_harness/harness-features.toml`",
                "`agents_harness/harness-features.toml`",
                &[],
            ),
            (
                "not in the package",
                "`src/agents_harness/no-such.txt`",
                "`src/agents_harness/no-such.txt`",
                &["src/agents_harness/no-such.txt"],
            ),
        ];
        for (label, text, want, left_want) in rows {
            let (got, left) = rewrite("docs/t.md", text, &rule_pairs());
            assert!(
                got.contains(want) && left == *left_want,
                "reference rewrite ({label}): {got:?} left {left:?}"
            );
        }
    }

    #[test]
    fn link_rules() {
        // Only those whose location order changes at the destination are rewritten. A form inside inline code is an
        // example, so it is left alone.
        let rows: &[(&str, &str, &str, &str, &[&str])] = &[
            (
                "a link across locations",
                "skills/x/SKILL.md",
                "[a](../../docs/b.md#c)",
                "[a](../../harness/docs/b.md#c)",
                &[],
            ),
            (
                "a link within the same location",
                "docs/t.md",
                "[a](./b.md#c)",
                "[a](./b.md#c)",
                &[],
            ),
            (
                "the form inside inline code",
                "docs/t.md",
                "`[a](../../../docs/README.md)`",
                "`[a](../../../docs/README.md)`",
                &[],
            ),
            (
                "a link to something not delivered",
                "docs/t.md",
                "[a](../../../docs/README.md)",
                "[a](../../../docs/README.md)",
                &["リンク ../../../docs/README.md"],
            ),
        ];
        for (label, source, text, want, left_want) in rows {
            let (got, left) = rewrite(source, text, &rule_pairs());
            assert!(
                got == *want && left == *left_want,
                "link rewrite ({label}): {got:?} left {left:?}"
            );
        }
    }

    /// A list that has only the original side's exceptions.
    fn keeps<'a>(sections: &'a [(&'a str, &'a str)], spots: &'a [(&'a str, &'a str)]) -> Keeps<'a> {
        Keeps {
            sections,
            spots,
            translated_sections: &[],
            translated_spots: &[],
        }
    }

    #[test]
    fn kept_section_ends_at_same_or_upper_heading_outside_fences() {
        let body = "# 残す節\n\n```bash\n# ハーネスのリポジトリ\nsrc/agents_harness/bin/bootstrap\n```\n\n\
                    `src/agents_harness/docs/a.md`\n\n# 次の節\n\n`src/agents_harness/docs/a.md`\n";
        let sections = [("src/agents_harness/docs/t.md", "残す節")];
        let (got, _) = rewrite_with("docs/t.md", body, &rule_pairs(), Lang::Ja, keeps(&sections, &[]));
        let (kept, rest) = got.split_once("# 次の節").expect("next section");
        assert!(
            kept.contains("src/agents_harness/bin/bootstrap") && kept.contains("`src/agents_harness/docs/a.md`"),
            "rewrote inside the excepted section (a # inside a fence ended the section): {kept:?}"
        );
        assert!(
            rest.contains("`.agents/harness/docs/a.md`"),
            "did not rewrite after the excepted section: {rest:?}"
        );
    }

    #[test]
    fn kept_spot_covers_only_its_fragment() {
        let text = "例外は `src/agents_harness/docs/a.md` の話。ほかは `src/agents_harness/docs/a.md`。";
        let spots = [(
            "src/agents_harness/docs/t.md",
            "例外は `src/agents_harness/docs/a.md` の話",
        )];
        let (got, _) = rewrite_with("docs/t.md", text, &rule_pairs(), Lang::Ja, keeps(&[], &spots));
        assert_eq!(
            got,
            "例外は `src/agents_harness/docs/a.md` の話。ほかは `.agents/harness/docs/a.md`。"
        );
    }

    // A translation's exceptions are matched with the translation-side list, and the original-side list is not applied
    // to a translation.
    #[test]
    fn translated_keeps_apply_only_to_translations() {
        let text = "Kept `src/agents_harness/docs/a.md` here. Other `src/agents_harness/docs/a.md`.";
        let ja_spots = [("src/agents_harness/docs/t.md", "Other `src/agents_harness/docs/a.md`")];
        let en_spots = [(
            "en",
            "src/agents_harness/docs/t.md",
            "Kept `src/agents_harness/docs/a.md` here",
        )];
        let both = Keeps {
            sections: &[],
            spots: &ja_spots,
            translated_sections: &[],
            translated_spots: &en_spots,
        };
        let (got, _) = rewrite_with("locales/en/docs/t.md", text, &rule_pairs(), Lang::En, both);
        assert_eq!(
            got,
            "Kept `src/agents_harness/docs/a.md` here. Other `.agents/harness/docs/a.md`."
        );
        let en_sections = [("en", "src/agents_harness/docs/t.md", "Kept section")];
        let body = "# Kept section\n\n`src/agents_harness/docs/a.md`\n\n# Next\n\n`src/agents_harness/docs/a.md`\n";
        let sectioned = Keeps {
            sections: &[("src/agents_harness/docs/t.md", "Kept section")],
            spots: &[],
            translated_sections: &en_sections,
            translated_spots: &[],
        };
        let (got, _) = rewrite_with("locales/en/docs/t.md", body, &rule_pairs(), Lang::En, sectioned);
        let (kept, rest) = got.split_once("# Next").expect("next section");
        assert!(kept.contains("`src/agents_harness/docs/a.md`"), "{kept:?}");
        assert!(rest.contains("`.agents/harness/docs/a.md`"), "{rest:?}");
        // The original-side list alone does not keep the translation's section.
        let (got, _) = rewrite_with(
            "locales/en/docs/t.md",
            body,
            &rule_pairs(),
            Lang::En,
            keeps(&[("src/agents_harness/docs/t.md", "Kept section")], &[]),
        );
        assert!(!got.contains("src/agents_harness"), "{got:?}");
    }

    // A link that points to a file whose translation is delivered maps the anchor to the translation's slug (the real
    // bundled correspondence table). A link from a translation to a file without a translation points to the original
    // at the destination. The file without a translation is the fictional docs/x.md (all delivered documents have
    // translations).
    #[test]
    fn links_follow_the_delivered_language() {
        let text = "[a](./hooks.md#agent_guard_ok1-で外せる規則) [b](./x.md#節) [c](./hooks.md)";
        let (got, left) = rewrite_in("docs/t.md", text, &rule_pairs(), Lang::En);
        assert_eq!(
            got,
            "[a](./hooks.md#rules-that-agent_guard_ok1-lifts) [b](./x.md#節) [c](./hooks.md)"
        );
        assert!(left.is_empty(), "{left:?}");
        let (got, _) = rewrite_in("docs/t.md", text, &rule_pairs(), Lang::Ja);
        assert_eq!(got, text, "mapped the anchor when delivering in the original language");
        let translated = "[a](../../../docs/x.md#節) [b](./checks.md#x) [c](#the-only-bypass)";
        let (got, left) = rewrite_in("locales/en/docs/hooks.md", translated, &rule_pairs(), Lang::En);
        assert_eq!(got, "[a](x.md#節) [b](./checks.md#x) [c](#the-only-bypass)");
        assert!(left.is_empty(), "{left:?}");
        // A link inside a section that is not rewritten also gets only its anchor made the slug of the language at the
        // destination (the path and the mention are kept).
        let body = "# 残す節\n\n[a](./hooks.md#agent_guard_ok1-で外せる規則) `src/agents_harness/docs/a.md`\n";
        let sections = [("src/agents_harness/docs/t.md", "残す節")];
        let (got, _) = rewrite_with("docs/t.md", body, &rule_pairs(), Lang::En, keeps(&sections, &[]));
        assert_eq!(
            got,
            "# 残す節\n\n[a](./hooks.md#rules-that-agent_guard_ok1-lifts) `src/agents_harness/docs/a.md`\n"
        );
    }

    #[test]
    fn bundled_docs_rewrite_cleanly() {
        let ledger = crate::delivery::list::ledger().expect("bundled list");
        let pairs = crate::delivery::list::moves(&ledger);
        let package = Package::new();
        assert!(
            stale_keeps().is_empty(),
            "the exception is no longer in the document: {:?}",
            stale_keeps()
        );
        let docs_all = crate::delivery::list::delivered_files(&ledger);
        let docs: Vec<(String, String)> = docs_all
            .iter()
            .filter(|(_, source)| source.ends_with(".md"))
            .cloned()
            .collect();
        assert!(!docs.is_empty(), "there is no .md to deliver");
        // Look at the form delivered in the language of the original and in each language that has translations.
        for lang in Lang::ALL {
            let delivered = |dest: &str| {
                docs.iter()
                    .find(|(other, _)| other == dest)
                    .and_then(|(_, source)| crate::delivery::list::content(&ledger, source, lang))
                    .and_then(|bytes| String::from_utf8(bytes).ok())
            };
            for (dest, source) in &docs {
                let from = if sections::has_translation(lang, source) {
                    sections::translated_path(lang, source)
                } else {
                    source.clone()
                };
                let raw = data::text(&from).expect("bundled .md");
                let (text, left) = rewrite_in(&from, raw, &pairs, lang);
                assert!(
                    left.is_empty(),
                    "{dest} ({}) still has something that cannot be rewritten: {left:?}",
                    lang.code()
                );
                let untouched_when = if lang == Lang::Ja { "](../" } else { "](" };
                if !raw.contains(data::PACKAGE_DIR) && !raw.contains(untouched_when) {
                    assert_eq!(
                        text, raw,
                        "the content changed although there is no reference or link: {dest}"
                    );
                }
                for found in reference().find_iter(raw) {
                    if preceded_by_path(raw, found.start()) {
                        continue;
                    }
                    let target =
                        reference_target(found.as_str().trim_end_matches('.'), &pairs, &package).unwrap_or_default();
                    if let Some(rel) = target.strip_prefix(&format!("{PACKAGE_NAME}/")) {
                        assert!(
                            package.exists(rel.trim_end_matches('/')),
                            "the data that the rewrite points to is not in the package: {target}"
                        );
                    }
                }
                // What mentions remain after the rewrite are only inside exceptions.
                let kept = kept_spans_with(&from, &text, KEEPS);
                for (at, _) in text.match_indices(data::PACKAGE_DIR) {
                    assert!(
                        inside(&kept, at, at + data::PACKAGE_DIR.len()),
                        "{dest} ({}) still has a reference outside the exceptions ({at})",
                        lang.code()
                    );
                }
                // Links resolve at the destination (likewise the second half. They point to a delivered file, or to a
                // directory that holds delivered files). An anchor that points to a .md lands on a heading of that
                // document at the destination (the one delivered in the same language).
                let code = code_spans(&text);
                for found in link().captures_iter(&text) {
                    let group = found.get(1).unwrap();
                    let (path, anchor) = group
                        .as_str()
                        .split_once('#')
                        .map_or((group.as_str(), None), |(path, anchor)| (path, Some(anchor)));
                    if inside(&code, group.start(), group.end()) || path.contains("://") {
                        continue;
                    }
                    let there = if path.is_empty() {
                        dest.clone()
                    } else {
                        normpath(&join(dirname(dest), path))
                    };
                    let under = format!("{there}/");
                    let reached = docs_all
                        .iter()
                        .any(|(other, _)| *other == there || other.starts_with(&under));
                    assert!(
                        reached,
                        "the link does not resolve at the delivered location: {} ({dest})",
                        group.as_str()
                    );
                    if let (Some(anchor), true) = (anchor, there.ends_with(".md")) {
                        let body = if path.is_empty() {
                            text.clone()
                        } else {
                            delivered(&there).expect("delivered .md")
                        };
                        let anchors = crate::doc::slug::heading_anchors(&body);
                        assert!(
                            anchors.iter().any(|found| found == anchor),
                            "the link anchor is not among the headings of the delivered target: {} ({dest}, {})",
                            group.as_str(),
                            lang.code()
                        );
                    }
                }
            }
        }
    }

    /// The skills that the repository has for its own use and also ships as a seed. The seed is what the delivery's
    /// rewrite makes of the repository's copy, once the skill's own place counts as delivered. To tie another pair, add
    /// its name.
    const TIED_SKILLS: &[&str] = &["doc-maintenance", "fix-issue"];

    /// The tied skills whose code blocks start a command with the bootstrap of this repository (which starts the
    /// development build) where the seed says `harness`. In these skills the two forms are also the only ones allowed:
    /// a code block of the repository's copy does not say `harness`.
    const BOOTSTRAP_IN_BLOCKS: &[&str] = &["doc-maintenance"];

    /// `own` with the commands in its code blocks in the seed's form, or the first line (from 1) of a code block that
    /// already has the seed's form.
    fn with_installed_commands(own: &str) -> Result<String, usize> {
        let mut in_block = false;
        let mut lines = Vec::new();
        for (index, line) in own.split('\n').enumerate() {
            if line.starts_with("```") {
                in_block = !in_block;
            } else if in_block && line.starts_with("harness ") {
                return Err(index + 1);
            } else if in_block && let Some(rest) = line.strip_prefix("src/agents_harness/bin/bootstrap ") {
                lines.push(format!("harness {rest}"));
                continue;
            }
            lines.push(line.to_string());
        }
        Ok(lines.join("\n"))
    }

    /// The first line (from 1) in which `seed` differs from the rewritten `own`, with the two lines. None when they agree.
    fn seed_difference(skill: &str, own: &str, seed: &str, moves: &[(String, String)]) -> Option<String> {
        let mut pairs = vec![(format!("skills/{skill}/"), format!(".agents/skills/{skill}/"))];
        pairs.extend_from_slice(moves);
        let own = if BOOTSTRAP_IN_BLOCKS.contains(&skill) {
            match with_installed_commands(own) {
                Ok(text) => text,
                Err(number) => {
                    return Some(format!(
                        "line {number}: the repository's copy starts a command with `harness`"
                    ));
                }
            }
        } else {
            own.to_string()
        };
        let (expected, _) = rewrite(&format!("skills/{skill}/SKILL.md"), &own, &pairs);
        // The copy lies one directory deeper than its seed (`src/agents_harness/skills/<name>/` against
        // `.agents/skills/<name>/`), and the rewrite moves only the harness's own files. So a link to a file of the
        // repository's root climbs one directory more in the copy.
        let expected = expected.replace("](../../../../", "](../../../");
        if expected == seed {
            return None;
        }
        let (mut wanted, mut found) = (expected.split('\n'), seed.split('\n'));
        (1..).find_map(|number| {
            let (a, b) = (wanted.next(), found.next());
            (a != b).then(|| format!("line {number}: from the repository's copy {a:?}, in the seed {b:?}"))
        })
    }

    #[test]
    fn repository_skills_match_their_seeds() {
        let ledger = crate::delivery::list::ledger().expect("bundled list");
        let moves = crate::delivery::list::moves(&ledger);
        for skill in TIED_SKILLS {
            let read = |path: String| crate::data::text(&path).unwrap_or_else(|| panic!("not bundled: {path}"));
            let own = read(format!("skills/{skill}/SKILL.md"));
            let seed = read(format!("template/.agents/skills/{skill}/SKILL.md.seed"));
            assert_eq!(
                seed_difference(skill, own, seed, &moves),
                None,
                "the copies of the skill {skill} differ in more than the paths; change both"
            );
        }
    }

    #[test]
    fn a_seed_may_differ_from_the_copy_only_in_paths() {
        let own = "[a](../../docs/a.md) `src/agents_harness/docs/a.md`\nStop.\n";
        let seed = "[a](../../harness/docs/a.md) `.agents/harness/docs/a.md`\nStop.\n";
        // Passing example: the paths are those of the destination. Failing examples: one word, and one more line.
        assert_eq!(seed_difference("x", own, seed, &rule_pairs()), None);
        for changed in [seed.replace("Stop.", "Wait."), format!("{seed}More.\n")] {
            let found = seed_difference("x", own, &changed, &rule_pairs()).expect("differs");
            assert!(found.starts_with("line "), "{found}");
        }
    }

    #[test]
    fn a_link_to_the_repository_root_climbs_one_more_in_the_copy() {
        let own = "[a](../../../../docs/adr/README.md#x)\n";
        let seed = "[a](../../../docs/adr/README.md#x)\n";
        // Passing example: the same file of the repository's root from both places. Failing example: another file.
        assert_eq!(seed_difference("x", own, seed, &rule_pairs()), None);
        let other = seed.replace("adr/README.md", "README.md");
        assert!(seed_difference("x", own, &other, &rule_pairs()).is_some());
    }

    #[test]
    fn a_seed_may_name_the_installed_command_only_in_code_blocks() {
        let own = "```bash\nsrc/agents_harness/bin/bootstrap docs\n```\n";
        let seed = "```bash\nharness docs\n```\n";
        let skill = BOOTSTRAP_IN_BLOCKS[0];
        // Passing example: the command of a code block is in the form of each place.
        assert_eq!(seed_difference(skill, own, seed, &rule_pairs()), None);
        // Failing examples: the same difference in prose, the seed's form in a code block of the repository's copy, and a
        // skill that does not have this difference.
        let prose = |text: &str| text.replace("```bash\n", "").replace("\n```", "");
        assert!(seed_difference(skill, &prose(own), &prose(seed), &rule_pairs()).is_some());
        assert!(seed_difference(skill, seed, seed, &rule_pairs()).is_some());
        assert!(seed_difference("x", own, seed, &rule_pairs()).is_some());
    }
}
