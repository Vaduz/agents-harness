//! Renders a document reference in a form that can be opened in that clone (→
//! src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ, docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める).
//!
//! The text's `{ref:<path>#<Japanese slug>}` and the setup section of doctor (`ITEMS` and `refs.setup` of `--json`) go through here.
//!
//! - The language is the configured language (`[language] repository`). It is the language of the delivered documents, so it does not change with the display language.
//! - If the target document has a translation in the configured language, the slug is mapped to the translated slug by the mapping table (`super::sections`).
//! - The path is, in the harness repository, a path inside the package (the translation's location if there is a translation); in any other clone, the delivered location
//!   (`.agents/harness/docs/…`). A package file that is not delivered is written with the repository name, the version and the path from the repository root
//!   (`<owner>/<name>@v<version>:src/agents_harness/…`; `upstream`), because the clone does not have the file.
//! - References outside `src/agents_harness/` (this repository's own documents) are not mapped.

use super::{Lang, sections};
use crate::config;
use crate::data::PACKAGE_PREFIX as PREFIX;

/// Renders the reference `reference` (of the form `src/agents_harness/<path>#<Japanese slug>`) in a form that points to the document in the configured language `lang`.
/// `is_harness` tells whether the clone is the harness repository's.
pub fn render(reference: &str, lang: Lang, is_harness: bool) -> String {
    render_with(reference, lang, is_harness, sections::bundled(lang))
}

fn render_with(reference: &str, lang: Lang, is_harness: bool, table: &[sections::Section]) -> String {
    let Some(rest) = reference.strip_prefix(PREFIX) else {
        return reference.to_string();
    };
    let (rel, anchor) = rest
        .split_once('#')
        .map_or((rest, None), |(rel, anchor)| (rel, Some(anchor)));
    let translated = sections::has_translation(lang, rel);
    let mark = anchor.map_or(String::new(), |anchor| {
        let shown = if translated {
            sections::translated_slug(table, rel, anchor).unwrap_or(anchor)
        } else {
            anchor
        };
        format!("#{shown}")
    });
    if is_harness {
        return if translated {
            format!("{PREFIX}{}{mark}", sections::translated_path(lang, rel))
        } else {
            reference.to_string()
        };
    }
    let Ok(ledger) = crate::delivery::list::ledger() else {
        return reference.to_string();
    };
    if let Some(dest) = crate::delivery::rewrite::references::moved(rel, &ledger.deliver) {
        return format!("{dest}{mark}");
    }
    // Things that are not delivered (hook and tool READMEs). The clone does not have them, so they are written as a location in the harness repository.
    let at = if translated {
        sections::translated_path(lang, rel)
    } else {
        rel.to_string()
    };
    upstream(&format!("{PREFIX}{at}{mark}"))
}

/// Writes a location in the harness repository (`path` is relative to the repository root and may end with `#<slug>` or `:<line>`) in a form that identifies the
/// repository, the version and the file: `<owner>/<name>@v<version>:<path>`. The version is the one of this executable, which is the one the clone pins, and the
/// text is the one bundled in it. It has no words of a language, so it is the same in every display language (→
/// docs/decisions/i18n.md#届けないファイルを指す在り処はリポジトリの名前とバージョンを付けて書く).
pub fn upstream(path: &str) -> String {
    format!("{}@v{}:{path}", crate::data::REPOSITORY, env!("CARGO_PKG_VERSION"))
}

/// Renders in this process's target clone (reads the configured language and whether the clone is the harness repository from that clone).
pub fn current(reference: &str) -> String {
    if !reference.starts_with(PREFIX) {
        return reference.to_string();
    }
    render(
        reference,
        super::language::repository(),
        config::repo_root::declares_harness(config::repo_root::root()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Decision table for the mapping rules. For a document that has a translation, uses the bundled real one (docs/hooks.md) and swaps only the slug mapping. For a document
    // without a translation, uses a fictitious docs/x.md (all delivered documents have translations).
    #[test]
    fn references_follow_language_and_tree() {
        let table = vec![sections::Section {
            file: "docs/hooks.md".to_string(),
            ja: "唯一の抜け道".to_string(),
            translated: "the-only-bypass".to_string(),
            ja_hash: String::new(),
            translated_hash: String::new(),
        }];
        let draw = |reference: &str, lang: Lang, is_harness: bool| render_with(reference, lang, is_harness, &table);
        let hooks = "src/agents_harness/docs/hooks.md#唯一の抜け道";
        let rules = "src/agents_harness/docs/x.md#節";
        // (description, reference, language, whether harness repository, expected)
        //
        // The expected form of a file that is not delivered: `<owner>/<name>@v<version of this executable>:<path from the repository root>`.
        let upstream_of = |path: &str| format!("Vaduz/agents-harness@v{}:{path}", env!("CARGO_PKG_VERSION"));
        let rows: &[(&str, &str, Lang, bool, &str)] = &[
            ("ja in the harness repository stays as is", hooks, Lang::Ja, true, hooks),
            (
                "en in the harness repository uses the translation location and the translated slug",
                hooks,
                Lang::En,
                true,
                "src/agents_harness/locales/en/docs/hooks.md#the-only-bypass",
            ),
            (
                "a document without a translation stays as is even with en in the harness repository",
                rules,
                Lang::En,
                true,
                rules,
            ),
            (
                "ja in a derived clone uses the delivered location and the Japanese slug",
                hooks,
                Lang::Ja,
                false,
                ".agents/harness/docs/hooks.md#唯一の抜け道",
            ),
            (
                "en in a derived clone uses the delivered location and the translated slug",
                hooks,
                Lang::En,
                false,
                ".agents/harness/docs/hooks.md#the-only-bypass",
            ),
            (
                "a document without a translation uses the Japanese slug even with en in a derived clone",
                rules,
                Lang::En,
                false,
                ".agents/harness/docs/x.md#節",
            ),
            (
                "a slug that is not in the table is not mapped",
                "src/agents_harness/docs/hooks.md#無い見出し",
                Lang::En,
                false,
                ".agents/harness/docs/hooks.md#無い見出し",
            ),
            (
                "a package file that is not delivered: repository name, version and path from the repository root (en)",
                "src/agents_harness/hooks/README.md#配線",
                Lang::En,
                false,
                &upstream_of("src/agents_harness/hooks/README.md#配線"),
            ),
            (
                "a package file that is not delivered has the same form even when the language is ja",
                "src/agents_harness/hooks/README.md#配線",
                Lang::Ja,
                false,
                &upstream_of("src/agents_harness/hooks/README.md#配線"),
            ),
            (
                "a package file that is not delivered keeps the package prefix even directly under the package",
                "src/agents_harness/README.md#検査器と-doctor-の項目",
                Lang::En,
                false,
                &upstream_of("src/agents_harness/README.md#検査器と-doctor-の項目"),
            ),
            (
                "a package file that is not delivered is only the path if there is no heading",
                "src/agents_harness/hooks/README.md",
                Lang::En,
                false,
                &upstream_of("src/agents_harness/hooks/README.md"),
            ),
            (
                "even for a package file that is not delivered, the harness repository keeps the path inside the package",
                "src/agents_harness/hooks/README.md#配線",
                Lang::En,
                true,
                "src/agents_harness/hooks/README.md#配線",
            ),
            (
                "a document outside the package is not mapped",
                "docs/watch-design.md#範囲と構成",
                Lang::En,
                false,
                "docs/watch-design.md#範囲と構成",
            ),
        ];
        for (label, reference, lang, is_harness, want) in rows {
            assert_eq!(draw(reference, *lang, *is_harness), *want, "{label}");
        }
    }

    // The form for a file that is not delivered has the repository, the version and the path, and no word of a language, and the old form (the path in the package with the
    // bundled mark) does not remain. A location with a line (the Rust source shown as "What is checked" by doctor) gets the same prefix, and the line stays at the end.
    #[test]
    fn upstream_names_the_repository_and_the_version() {
        let got = render("src/agents_harness/hooks/README.md#配線", Lang::En, false);
        assert!(got.starts_with("Vaduz/agents-harness@v"), "{got}");
        assert!(got.ends_with(":src/agents_harness/hooks/README.md#配線"), "{got}");
        assert!(!got.contains("に同梱"), "{got}");
        assert_eq!(
            upstream("crates/agents-harness/src/agents/doctor/node.rs:124"),
            format!(
                "Vaduz/agents-harness@v{}:crates/agents-harness/src/agents/doctor/node.rs:124",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    // With the bundled mapping table, the section of hooks.md that doctor points to maps to the English slug.
    #[test]
    fn bundled_table_maps_doctor_references() {
        let got = render("src/agents_harness/docs/hooks.md#guard-の判定表を回す", Lang::En, false);
        assert_eq!(got, ".agents/harness/docs/hooks.md#running-the-guard-decision-tables");
    }
}
