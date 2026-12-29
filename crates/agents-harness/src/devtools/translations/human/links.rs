//! The links of a pair: each document links to the other language at its head, and the other links of the translation go
//! to the translation of the target where there is one.

use std::collections::BTreeSet;

use super::{Generated, Human, LANG};
use crate::data::PACKAGE_PREFIX;
use crate::devtools::translations::links;
use crate::i18n::sections::{self, Part, Section};
use crate::pypath::{dirname, relpath};

impl Human<'_> {
    /// The link targets that the translation of a section of `original` should have: a link to a document that has a
    /// translation (here or among the delivered documents) goes to the translation and its slug, and any other link stays.
    fn expected(&self, rows: &[Section], targets: &BTreeSet<String>) -> BTreeSet<String> {
        targets
            .iter()
            .map(|target| {
                let (path, anchor) = target
                    .split_once('#')
                    .map_or((target.as_str(), None), |(path, anchor)| (path, Some(anchor)));
                let (moved, slug) = if let Some(pair) = self.pairs.iter().find(|pair| pair.original == path) {
                    let slug = anchor.map(|anchor| sections::translated_slug(rows, pair.original, anchor));
                    // A section that the translation leaves out has no translated slug: the link stays on the original.
                    if slug == Some(None) && pair.generated == Generated::CommandReference {
                        return target.clone();
                    }
                    (
                        pair.translation.to_string(),
                        slug.map(|slug| slug.unwrap_or_else(|| anchor.unwrap_or_default())),
                    )
                } else if let Some(rel) = path
                    .strip_prefix(PACKAGE_PREFIX)
                    .filter(|rel| self.package_rows.iter().any(|row| row.file == *rel))
                {
                    (
                        format!("{PACKAGE_PREFIX}{}", sections::translated_path(LANG, rel)),
                        anchor
                            .map(|anchor| sections::translated_slug(self.package_rows, rel, anchor).unwrap_or(anchor)),
                    )
                } else {
                    return target.clone();
                };
                slug.map_or_else(|| moved.clone(), |slug| format!("{moved}#{slug}"))
            })
            .collect()
    }

    pub(super) fn link_mismatch(
        &self,
        rows: &[Section],
        (original, translation): (&str, &str),
        index: usize,
        ja: &Part,
        en: &Part,
    ) -> Option<String> {
        let mut from_ja = links::link_targets(&ja.body, original);
        let mut have = links::link_targets(&en.body, translation);
        // The link to the other language at the head is checked by `switch_links`, and it goes the opposite way.
        if index == 0 {
            from_ja.retain(|target| !goes_to(target, translation));
            have.retain(|target| !goes_to(target, original));
        }
        let want = self.expected(rows, &from_ja);
        if want == have {
            return None;
        }
        let only = |one: &BTreeSet<String>, other: &BTreeSet<String>| {
            let items: Vec<&str> = one.difference(other).map(String::as_str).collect();
            if items.is_empty() {
                "無し".to_string()
            } else {
                items.join("・")
            }
        };
        Some(format!(
            "{original}: 節 #{} のリンクが原文と合わない（訳 {translation} に必要: {}／訳にだけある: {}）",
            en.slug,
            only(&want, &have),
            only(&have, &want)
        ))
    }
}

/// Whether the link target `<path>` or `<path>#<anchor>` is the document `path`.
fn goes_to(target: &str, path: &str) -> bool {
    target.split('#').next() == Some(path)
}

/// The mismatches of a document of a pair not linking to the other language in its first section.
pub(super) fn switch_links(original: &str, translation: &str, ja: &[Part], en: &[Part]) -> Vec<String> {
    [(original, translation, ja), (translation, original, en)]
        .into_iter()
        .filter(|(at, other, parts)| {
            !parts.first().is_some_and(|head| {
                links::link_targets(&head.body, at)
                    .iter()
                    .any(|target| goes_to(target, other))
            })
        })
        .map(|(at, other, _)| {
            let label = if at == original { "English" } else { "日本語" };
            let target = relpath(other, dirname(at));
            let head = if at == original { en } else { ja };
            let slug = head.first().map_or("", |part| part.slug.as_str());
            format!("{at}: 最初の節に、反対の言語の {other} へのリンクが無い（見出しの下に [{label}]({target}#{slug}) の行を追加する）")
        })
        .collect()
}
