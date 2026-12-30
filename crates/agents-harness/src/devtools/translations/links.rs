//! The correspondence of links (check 4): the link targets of a section of the original, mapped to the form the translation
//! should have, and compared with the translation's.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::{Tree, shown};
use crate::delivery::template_ledger;
use crate::doc::check_docs::links::markdown;
use crate::doc::slug;
use crate::i18n::Lang;
use crate::i18n::sections::{self, Section};
use crate::pypath::{dirname, join, normpath};

/// Links to external URLs (in the form `](https://…)`). The document check does not read these, so they are picked up
/// here.
static URL_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\]\(\s*<?([A-Za-z][A-Za-z0-9+.-]*:[^)\s>]+)>?\s*\)").unwrap());

/// The set of link targets inside a section. `at` is the path of the file that holds the section (a path inside the
/// package, or for a seed a derived-repository path). The links inside are resolved from `at`'s location and put in the
/// form `<path>#<anchor>`. External URLs are left as they are.
pub(super) fn link_targets(body: &str, at: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for link in markdown::extract_links(body) {
        let path = if link.target.is_empty() {
            at.to_string()
        } else {
            normpath(&join(dirname(at), &link.target))
        };
        out.insert(link.anchor.map_or(path.clone(), |anchor| format!("{path}#{anchor}")));
    }
    let mut fence = None;
    for line in body.split('\n') {
        if slug::fence_step(line, &mut fence) || fence.is_some() {
            continue;
        }
        let line = markdown::INLINE_CODE_RE.replace_all(line, "");
        out.extend(URL_LINK_RE.captures_iter(&line).map(|found| found[1].to_string()));
    }
    out
}

/// From a derived-repository path, the source of its contents (a path inside the package). If it matches the delivery
/// list (`deliver`'s (from, to)), the delivery source; otherwise the seed's bundled name.
fn package_of(derived: &str, deliver: &[(String, String)]) -> String {
    for (from, to) in deliver {
        if to.ends_with('/') {
            if let Some(rest) = derived.strip_prefix(to.as_str()) {
                return format!("{from}{rest}");
            }
        } else if derived == to {
            return from.clone();
        }
    }
    template_ledger::stored_path(derived)
}

/// The URL under which a seed links to a document for people of the harness repository, which is not delivered
/// (→ docs/decisions/template.md#seed-の説明の文書は-agents-harness-の文書へ-main-の-url-でリンクする).
const HUMAN_DOCS_URL: &str = "https://github.com/Vaduz/agents-harness/blob/main/docs/";

/// The URL of the translation of the document for people that `target` links to (`docs/<name>` →
/// `docs/<language>/<name>`). None if `target` is not such a link.
fn translated_url(lang: Lang, target: &str) -> Option<String> {
    let name = target.strip_prefix(HUMAN_DOCS_URL).filter(|name| !name.contains('/'))?;
    Some(format!("{HUMAN_DOCS_URL}{}/{name}", lang.code()))
}

/// Maps the link targets of a seed's original (derived-repository paths) to the form expected as the translation's link
/// targets. If the destination (a delivered document or a seed) has a translation, the anchor becomes the translation's
/// slug. The path is not changed (because in the derived repository's clone it is placed at the same path in every
/// language). A URL of a document for people becomes the URL of its translation.
fn seed_expected(
    lang: Lang,
    targets: &BTreeSet<String>,
    rows: &[Section],
    deliver: &[(String, String)],
) -> BTreeSet<String> {
    targets
        .iter()
        .map(|target| {
            if let Some(url) = translated_url(lang, target) {
                return url;
            }
            let Some((path, anchor)) = target.split_once('#').filter(|_| !target.contains("://")) else {
                return target.clone();
            };
            match sections::translated_slug(rows, &package_of(path, deliver), anchor) {
                Some(slug) => format!("{path}#{slug}"),
                None => target.clone(),
            }
        })
        .collect()
}

/// Maps the original's link targets to the form expected as the translation's link targets. If the destination has a
/// translation, it becomes the path in the translation location and the translation's slug.
fn expected_targets(lang: Lang, targets: &BTreeSet<String>, rows: &[Section]) -> BTreeSet<String> {
    let translated: BTreeSet<&str> = rows.iter().map(|row| row.file.as_str()).collect();
    targets
        .iter()
        .map(|target| {
            let (path, anchor) = target
                .split_once('#')
                .map_or((target.as_str(), None), |(path, anchor)| (path, Some(anchor)));
            if !translated.contains(path) {
                return target.clone();
            }
            let moved = sections::translated_path(lang, path);
            match anchor {
                Some(anchor) => {
                    let slug = sections::translated_slug(rows, path, anchor).unwrap_or(anchor);
                    format!("{moved}#{slug}")
                }
                None => moved,
            }
        })
        .collect()
}

/// Puts the sequence of link targets into output form. If `derived` is true, they are derived-repository paths (a
/// seed's link targets), so they are printed as they are.
pub(super) fn joined(items: &BTreeSet<&String>, derived: bool) -> String {
    if items.is_empty() {
        return "無し".to_string();
    }
    items
        .iter()
        .map(|item| {
            if derived || item.contains("://") {
                (*item).clone()
            } else {
                shown(item)
            }
        })
        .collect::<Vec<_>>()
        .join("・")
}

/// Check 4. The mismatch when the link targets of a section differ between the original and the translation (only
/// `.md` and Markdown seeds). Seeds are resolved by the paths of the derived repository's clone.
pub(super) fn mismatch(
    tree: &Tree,
    rows: &[Section],
    file: &str,
    original: &sections::Part,
    translation: &sections::Part,
) -> Option<String> {
    if !sections::is_markdown(file) {
        return None;
    }
    let (want, have) = match template_ledger::derived_path(file) {
        Some(derived) => (
            seed_expected(tree.lang, &link_targets(&original.body, derived), rows, tree.deliver),
            link_targets(&translation.body, derived),
        ),
        None => (
            expected_targets(tree.lang, &link_targets(&original.body, file), rows),
            link_targets(&translation.body, &sections::translated_path(tree.lang, file)),
        ),
    };
    if want == have {
        return None;
    }
    let only_original: BTreeSet<&String> = want.difference(&have).collect();
    let only_translation: BTreeSet<&String> = have.difference(&want).collect();
    Some(format!(
        "{}: 訳の節 #{} のリンク先が原文の節 #{} と合わない（原文から期待する先だけ: {}・訳だけ: {}）",
        shown(file),
        translation.slug,
        original.slug,
        joined(&only_original, sections::is_seed(file)),
        joined(&only_translation, sections::is_seed(file))
    ))
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::part;
    use super::*;

    // Link correspondence applies only to Markdown. The passing example is a non-Markdown file whose bodies differ.
    #[test]
    fn link_mismatch_applies_to_markdown_only() {
        let original = part("x", "[a](./b.md)");
        let translation = part("x", "[a](../../../docs/b.md)");
        let wrong = part("x", "[a](./zz.md)");
        let read = |_: &str| None;
        let tree = Tree {
            lang: Lang::En,
            read: &read,
            translated: &[],
            required: &[],
            deliver: &[],
        };
        assert_eq!(mismatch(&tree, &[], "package.fragment.json", &original, &wrong), None);
        let found = mismatch(&tree, &[], "docs/a.md", &original, &wrong).unwrap();
        assert!(
            found.contains("訳の節 #x のリンク先が原文の節 #x と合わない"),
            "{found}"
        );
        assert_eq!(mismatch(&tree, &[], "docs/a.md", &original, &translation), None);
    }

    // The URL of a document for people: the translation links to the translated document. Other URLs stay.
    #[test]
    fn seed_links_to_documents_for_people_go_to_the_translation() {
        let cases = [
            ("docs/install.md", "docs/en/install.md", true, "the translated document"),
            (
                "docs/install.md",
                "docs/install.md",
                false,
                "still the original document",
            ),
            (
                "docs/en/install.md",
                "docs/en/install.md",
                true,
                "a URL below docs/<name> stays as it is",
            ),
            ("releases", "releases", true, "a URL outside docs/ stays"),
        ];
        let read = |_: &str| None;
        let tree = Tree {
            lang: Lang::En,
            read: &read,
            translated: &[],
            required: &[],
            deliver: &[],
        };
        let root = HUMAN_DOCS_URL.trim_end_matches("docs/");
        for (original, translation, passes, label) in cases {
            let original = part("x", &format!("[a]({root}{original})"));
            let translation = part("x", &format!("[a]({root}{translation})"));
            let found = mismatch(
                &tree,
                &[],
                "template/docs/harness/overview.md.seed",
                &original,
                &translation,
            );
            assert_eq!(found.is_none(), passes, "{label}: {found:?}");
        }
    }
}
