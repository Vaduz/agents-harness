//! The places that the rewrite leaves alone, and the check that they are still in the documents (→
//! docs/decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える).
//!
//! The places are listed in `KEEP_SECTIONS` and `KEEP_SPOTS`. For the places that are not rewritten, the translation side
//! has its own lists (`KEEP_SECTIONS_TRANSLATED`, `KEEP_SPOTS_TRANSLATED`), and `stale_keeps` checks that they have the
//! same count as the original's exceptions.

use super::markup::headings;
use crate::i18n::{Lang, sections};
use crate::{data, msg};

/// (document, heading) — the whole section is not rewritten.
pub const KEEP_SECTIONS: &[(&str, &str)] = &[(
    "src/agents_harness/docs/layout.md",
    "ハーネスが管理するファイルと派生リポジトリが管理するファイル",
)];

/// (document, part of a line that contains a mention) — mentions inside that string are not rewritten.
pub const KEEP_SPOTS: &[(&str, &str)] = &[
    (
        "src/agents_harness/docs/layout.md",
        "ハーネスのリポジトリ（agents-harness）の `src/agents_harness/` の下にある",
    ),
    (
        "src/agents_harness/docs/layout.md",
        "src/agents_harness/bin/bootstrap <下位コマンド>",
    ),
    ("src/agents_harness/docs/layout.md", "`git ls-files src/agents_harness`"),
    (
        "src/agents_harness/docs/layout.md",
        "`src/agents_harness/` に在るのでこの clone では当たらない",
    ),
    (
        "src/agents_harness/docs/layout.md",
        "skill の実体は `src/agents_harness/skills/` に置き",
    ),
    (
        "src/agents_harness/docs/layout.md",
        "ハーネスのリポジトリでは `src/agents_harness/skills/`、派生リポジトリでは",
    ),
    (
        "src/agents_harness/docs/documentation.md",
        "`src/agents_harness/skills/doc-maintenance/SKILL.md`（派生リポジトリでは",
    ),
];

/// (language, document of the original, heading in the translation) — not rewritten as a whole section when the
/// translation is delivered. For a document that has a translation, it has the same count as the rows of
/// `KEEP_SECTIONS` for the same document (`stale_keeps` checks this).
const KEEP_SECTIONS_TRANSLATED: &[(&str, &str, &str)] = &[(
    "en",
    "src/agents_harness/docs/layout.md",
    "Files the harness manages and files you manage",
)];

/// (language, document of the original, part of a line in the translation that contains a mention) — not rewritten when
/// the translation is delivered. The rule on the count is the same as above.
const KEEP_SPOTS_TRANSLATED: &[(&str, &str, &str)] = &[
    (
        "en",
        "src/agents_harness/docs/documentation.md",
        "`src/agents_harness/skills/doc-maintenance/SKILL.md` (in a derived repository",
    ),
    (
        "en",
        "src/agents_harness/docs/layout.md",
        "under `src/agents_harness/` in the harness repository (agents-harness)",
    ),
    (
        "en",
        "src/agents_harness/docs/layout.md",
        "src/agents_harness/bin/bootstrap <subcommand>",
    ),
    (
        "en",
        "src/agents_harness/docs/layout.md",
        "`git ls-files src/agents_harness`",
    ),
    (
        "en",
        "src/agents_harness/docs/layout.md",
        "in `src/agents_harness/`, so this does not apply in this clone",
    ),
    (
        "en",
        "src/agents_harness/docs/layout.md",
        "the skill bodies are placed in `src/agents_harness/skills/`",
    ),
    (
        "en",
        "src/agents_harness/docs/layout.md",
        "`src/agents_harness/skills/` in the harness repository and in",
    ),
];

fn section_spans(text: &str, titles: &[&str]) -> Vec<(usize, usize)> {
    let rows = headings(text);
    let mut spans = Vec::new();
    for (index, (start, level, title)) in rows.iter().enumerate() {
        if titles.contains(&title.as_str()) {
            let end = rows[index + 1..]
                .iter()
                .find(|(_, lv, _)| lv <= level)
                .map_or(text.len(), |(pos, _, _)| *pos);
            spans.push((*start, end));
        }
    }
    spans
}

/// The list of places that are not rewritten. The list is passed as an argument so that the decision table can swap it
/// in and look at the rule.
#[derive(Clone, Copy)]
pub(super) struct Keeps<'a> {
    /// (document, heading).
    pub(super) sections: &'a [(&'a str, &'a str)],
    /// (document, part of a line that contains a mention).
    pub(super) spots: &'a [(&'a str, &'a str)],
    /// (language, document of the original, heading in the translation).
    pub(super) translated_sections: &'a [(&'a str, &'a str, &'a str)],
    /// (language, document of the original, part of a line in the translation that contains a mention).
    pub(super) translated_spots: &'a [(&'a str, &'a str, &'a str)],
}

pub(super) const KEEPS: Keeps<'static> = Keeps {
    sections: KEEP_SECTIONS,
    spots: KEEP_SPOTS,
    translated_sections: KEEP_SECTIONS_TRANSLATED,
    translated_spots: KEEP_SPOTS_TRANSLATED,
};

/// From the translation-side list, extracts the (document, string) pairs of language `lang`.
fn translated_keeps<'a>(rows: &[(&'a str, &'a str, &'a str)], lang: Lang) -> Vec<(&'a str, &'a str)> {
    rows.iter()
        .filter(|(code, _, _)| *code == lang.code())
        .map(|(_, doc, text)| (*doc, *text))
        .collect()
}

/// The range not rewritten in `source` (a path inside the package; for a translation, `locales/<language>/…`).
pub(super) fn kept_spans_with(source: &str, text: &str, keeps: Keeps) -> Vec<(usize, usize)> {
    let (sections, spots, original) = match sections::strip_locale(source) {
        Some((lang, original)) => (
            translated_keeps(keeps.translated_sections, lang),
            translated_keeps(keeps.translated_spots, lang),
            original,
        ),
        None => (keeps.sections.to_vec(), keeps.spots.to_vec(), source),
    };
    let here = format!("{}{original}", data::PACKAGE_PREFIX);
    let mut spans = Vec::new();
    for (doc, fragment) in &spots {
        if *doc == here {
            spans.extend(text.match_indices(fragment).map(|(at, found)| (at, at + found.len())));
        }
    }
    let titles: Vec<&str> = sections
        .iter()
        .filter(|(doc, _)| *doc == here)
        .map(|(_, title)| *title)
        .collect();
    if !titles.is_empty() {
        spans.extend(section_spans(text, &titles));
    }
    spans
}

/// Of the exceptions, those that are no longer in the package's documents (stale exceptions).
pub fn stale_keeps() -> Vec<String> {
    stale_keeps_with(KEEPS)
}

fn stale_keeps_with(keeps: Keeps) -> Vec<String> {
    let read = |doc: &str| doc.strip_prefix(data::PACKAGE_PREFIX).and_then(data::text);
    let has_title = |text: &str, title: &str| headings(text).iter().any(|(_, _, found)| found == title);
    let mut out = Vec::new();
    for (doc, fragment) in keeps.spots {
        if !read(doc).is_some_and(|text| text.contains(fragment)) {
            out.push(format!("{doc}: {fragment}"));
        }
    }
    for (doc, title) in keeps.sections {
        if !read(doc).is_some_and(|text| has_title(text, title)) {
            out.push(format!("{doc}: # {title}"));
        }
    }
    // The translation side. That they are present in the translation, and that a document with a
    // translation has the same count as the original's exceptions.
    for lang in Lang::TRANSLATED {
        let read_translated = |doc: &str| {
            doc.strip_prefix(data::PACKAGE_PREFIX)
                .and_then(|rel| data::text(&sections::translated_path(lang, rel)))
        };
        let spots = translated_keeps(keeps.translated_spots, lang);
        let titles = translated_keeps(keeps.translated_sections, lang);
        for (doc, fragment) in &spots {
            if !read_translated(doc).is_some_and(|text| text.contains(fragment)) {
                out.push(msg!(
                    "delivery.rewrite.translated_spot",
                    "{doc}（{lang} の訳）: {fragment}",
                    doc = doc,
                    lang = lang.code(),
                    fragment = fragment
                ));
            }
        }
        for (doc, title) in &titles {
            if !read_translated(doc).is_some_and(|text| has_title(text, title)) {
                out.push(msg!(
                    "delivery.rewrite.translated_section",
                    "{doc}（{lang} の訳）: # {title}",
                    doc = doc,
                    lang = lang.code(),
                    title = title
                ));
            }
        }
        let mut docs: Vec<&str> = keeps
            .spots
            .iter()
            .chain(keeps.sections)
            .map(|(doc, _)| *doc)
            .chain(spots.iter().chain(&titles).map(|(doc, _)| *doc))
            .collect();
        docs.sort_unstable();
        docs.dedup();
        for doc in docs {
            if read_translated(doc).is_none() {
                continue;
            }
            let count = |rows: &[(&str, &str)]| rows.iter().filter(|(found, _)| *found == doc).count();
            let (ja, translated) = (
                count(keeps.spots) + count(keeps.sections),
                count(&spots) + count(&titles),
            );
            if ja != translated {
                out.push(msg!(
                    "delivery.rewrite.count_mismatch",
                    "{doc}: 原文の例外が {ja} 件、{lang} の訳の例外が {translated} 件で、数が合わない",
                    doc = doc,
                    ja = ja,
                    lang = lang.code(),
                    translated = translated
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_keeps_are_reported() {
        // A failing example. The paired side (every exception of this clone is present in the document) is checked by
        // bundled_docs_rewrite_cleanly. layout.md has a translation, so the translation side has the same count as the
        // original side and holds what is in the translation (the failing example of the translation side is checked by
        // translated_keeps_must_pair_with_the_original).
        let layout = "src/agents_harness/docs/layout.md";
        let sections = [(layout, "無い見出し")];
        let spots = [(layout, "無い文字列")];
        let en_sections = [("en", layout, "Files the harness manages and files you manage")];
        let en_spots = [("en", layout, "`git ls-files src/agents_harness`")];
        let found = stale_keeps_with(Keeps {
            sections: &sections,
            spots: &spots,
            translated_sections: &en_sections,
            translated_spots: &en_spots,
        });
        assert_eq!(found.len(), 2, "{found:?}");
    }

    // A document that has a translation has the same count of translation exceptions as the original's exceptions. The
    // translation uses the real bundled one (docs/hooks.md).
    #[test]
    fn translated_keeps_must_pair_with_the_original() {
        let hooks = "src/agents_harness/docs/hooks.md";
        let ja_spots = [(hooks, "AGENT_GUARD_OK=1 で外せる規則")];
        let ja_sections = [(hooks, "AGENT_GUARD_OK=1 で外せる規則")];
        let lacking = Keeps {
            sections: &ja_sections,
            spots: &ja_spots,
            translated_sections: &[],
            translated_spots: &[],
        };
        let found = stale_keeps_with(lacking);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("数が合わない"), "{found:?}");
        let en_spots = [("en", hooks, "Rules that `AGENT_GUARD_OK=1` lifts")];
        let en_sections = [("en", hooks, "Rules that `AGENT_GUARD_OK=1` lifts")];
        let paired = Keeps {
            sections: &ja_sections,
            spots: &ja_spots,
            translated_sections: &en_sections,
            translated_spots: &en_spots,
        };
        assert_eq!(stale_keeps_with(paired), Vec::<String>::new());
        // A string and a heading that are not in the translation are stale exceptions.
        let gone_spots = [("en", hooks, "no such text")];
        let gone_sections = [("en", hooks, "No such heading")];
        let gone = Keeps {
            sections: &ja_sections,
            spots: &ja_spots,
            translated_sections: &gone_sections,
            translated_spots: &gone_spots,
        };
        assert_eq!(stale_keeps_with(gone).len(), 2);
    }
}
