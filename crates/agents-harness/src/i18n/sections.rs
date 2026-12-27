//! Translations of delivered documents, and the table mapping them to the sections of the original (→
//! src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ, docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める).
//!
//! - A translation goes under the package's `locales/<language>/`, at the same relative path as the original (the translation of the original
//!   `src/agents_harness/<path>` is `src/agents_harness/locales/<language>/<path>`).
//! - The mapping table (`locales/<language>/sections.toml`) has one table per heading of a translated file, in the order of the headings in the file.
//!   The Japanese and English headings are paired by position. The fields are `file` (the original's path relative to the repository root; written the
//!   same way as the section identifier `<path>#<slug>` in code), `ja` and `<language>` (the heading slug), and `ja_hash` and `<language>_hash` (the hash of the
//!   section body). After reading, it is handled by the path inside the package (with `src/agents_harness/` removed).
//! - A section runs from a heading line to just before the line of the next heading (any level; inside a fence is not counted). The first section starts from
//!   the head of the file. The hash is the first 12 hex digits of the sha256 of the body with trailing whitespace removed (the same form as the translation's `source`).
//! - The slug is made by the same function as the document check (`slug::heading_anchors`), so that the slug in the table does not drift from the slug
//!   that the document check compares against.
//! - A file other than `.md` that is translated (`DATA_FILES`) has no headings, so it is held as one line with the whole file as one section
//!   and an empty slug.
//! - The template seeds (`.seed` under `template/`; → docs/decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める) are also translated. A Markdown seed (`.md.seed`) is divided by headings, and
//!   other seeds make the whole file one section.
//! - Writing and checking the table is done by the development subcommand translations (`crate::devtools::translations`). This module only reads it and maps
//!   slugs when delivering and when rendering references.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::OnceLock;

use super::Lang;
use crate::data::{self, PACKAGE_PREFIX};
use crate::doc::slug;
use crate::pyjson;

/// The head comment of the mapping table (written by translations).
const HEADER: &str = "\
# The table mapping the translations of delivered documents to the sections of the original (Japanese). **Owned by the harness.** It is bundled into
# the executable and not delivered to derived repositories. It is not written by hand: the development subcommand translations writes it.
#
# One table per heading of a translated file, in the order of the headings in the file. Headings of the original and the translation are paired by position.
#   file               path of the original (relative to the repository root). The translation is at the same path relative to src/agents_harness/ under this location
#   ja / <language>    slug of the heading (the same GitHub-compatible form as the document check)
#   ja_hash / <language>_hash
#                      first 12 hex digits of the sha256 of the section body. A section runs from its heading line to just before the next heading line
# A translation other than .md (package.fragment.json, ci/harness-checks.yml, tmuxp.yaml, harness-tools.toml, the files of githooks/ and non-Markdown template seeds) treats the whole file
# as one section, held as one row with an empty slug. Markdown seeds (.md.seed under template/) are held per heading, like .md.
#
# After fixing the original, fix the translation too, run translations, and commit the diff of this table as well. If a section of the original or the translation differs from
# the table, translations --check (a step of check --harness) blocks the commit. The rules are explained at the head of
# crates/agents-harness/src/i18n/sections.rs.
";

/// The original language.
const SOURCE: Lang = Lang::Ja;
/// Delivered files other than `.md` that are translated (paths inside the package).
pub const DATA_FILES: &[&str] = &[
    "package.fragment.json",
    "ci/harness-checks.yml",
    "tmuxp.yaml",
    "harness-tools.toml",
    "githooks/pre-commit",
    "githooks/commit-msg",
    "githooks/pre-push",
    "githooks/names-list",
];

/// The files of `DATA_FILES` whose translation may differ from the original only in comments (and in lines that contain
/// Japanese, up to the key or command part), so that a version or command changed in one copy only is found.
pub const CODE_FILES: &[&str] = &[
    "ci/harness-checks.yml",
    "tmuxp.yaml",
    "harness-tools.toml",
    "githooks/pre-commit",
    "githooks/commit-msg",
    "githooks/pre-push",
    "githooks/names-list",
];

/// One row of the mapping table (one heading).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// The original's path inside the package (written in the table with `PACKAGE_PREFIX`, relative to the repository root, prepended).
    pub file: String,
    /// The slug of the original's heading.
    pub ja: String,
    /// The slug of the translation's heading.
    pub translated: String,
    pub ja_hash: String,
    pub translated_hash: String,
}

/// The mapping table (paths inside the package).
pub fn table_path(lang: Lang) -> String {
    format!("locales/{}/sections.toml", lang.code())
}

/// The location of the translation (a path inside the package) of the original `rel` (a path inside the package).
pub fn translated_path(lang: Lang, rel: &str) -> String {
    format!("locales/{}/{rel}", lang.code())
}

/// If the path is a translation location (a path inside the package), (language, the original's path).
pub fn strip_locale(path: &str) -> Option<(Lang, &str)> {
    let rest = path.strip_prefix("locales/")?;
    let (code, rel) = rest.split_once('/')?;
    let lang = Lang::from_code(code).filter(|lang| *lang != SOURCE)?;
    Some((lang, rel))
}

/// The hash of a section body (first 12 hex digits of the sha256).
pub fn hash(body: &str) -> String {
    crate::sha256::hex(body.as_bytes())[..12].to_string()
}

/// One section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// The heading depth (the number of `#`).
    pub level: usize,
    pub slug: String,
    /// From the heading line to just before the next heading line (the first section starts from the head of the file). Trailing whitespace is removed.
    pub body: String,
}

/// Divides a document into sections. How headings are recognized and how fences are handled are the same as the document check (`slug::heading_lines`).
pub fn parts(markdown: &str) -> Vec<Part> {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut fence = None;
    for (index, line) in lines.iter().enumerate() {
        if slug::fence_step(line, &mut fence) {
            continue;
        }
        if fence.is_none()
            && let Some(found) = slug::HEADING_RE.captures(line)
        {
            starts.push((index, found[1].len()));
        }
    }
    let slugs = slug::heading_anchors(markdown);
    starts
        .iter()
        .zip(slugs)
        .enumerate()
        .map(|(position, ((line, level), slug))| {
            let from = if position == 0 { 0 } else { *line };
            let to = starts.get(position + 1).map_or(lines.len(), |(next, _)| *next);
            Part {
                level: *level,
                slug,
                body: lines[from..to].join("\n").trim_end().to_string(),
            }
        })
        .collect()
}

/// Whether this is a template seed (a `.seed` whose path inside the package is under `template/`).
pub fn is_seed(rel: &str) -> bool {
    crate::delivery::template_ledger::derived_path(rel).is_some()
}

/// Whether this is a file divided into sections as Markdown (`.md`, and the Markdown seed `.md.seed`).
pub fn is_markdown(rel: &str) -> bool {
    rel.ends_with(".md") || (is_seed(rel) && rel.ends_with(".md.seed"))
}

/// Divides the file `rel` to be translated (a path inside the package) into sections. `.md` (and Markdown seeds) are divided by headings, and anything else
/// becomes one section with no slug for the whole file (trailing whitespace is removed).
pub fn parts_of(rel: &str, text: &str) -> Vec<Part> {
    if is_markdown(rel) {
        return parts(text);
    }
    vec![Part {
        level: 0,
        slug: String::new(),
        body: text.trim_end().to_string(),
    }]
}

/// Reads the mapping table. If it cannot be read, the reason.
pub fn parse(text: &str, lang: Lang) -> Result<Vec<Section>, String> {
    parse_under(text, lang, PACKAGE_PREFIX)
}

/// `parse` for a table whose `file` values start with `prefix`, which is removed. The empty prefix is the table of the
/// documents that people read, whose `file` is the path from the repository root.
pub fn parse_under(text: &str, lang: Lang, prefix: &str) -> Result<Vec<Section>, String> {
    let table: toml::Table = text.parse().map_err(|err| crate::reasons::toml_error(&err, text))?;
    let rows = match table.get("section") {
        None => return Ok(Vec::new()),
        Some(toml::Value::Array(rows)) => rows,
        Some(_) => return Err("section が表の配列（[[section]]）でない".to_string()),
    };
    let code = lang.code();
    let hash_key = format!("{code}_hash");
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let field = |key: &str| {
                row.get(key)
                    .and_then(toml::Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| format!("{} 番目の [[section]] に文字列の {key} が無い", index + 1))
            };
            let section = Section {
                file: field("file")?,
                ja: field("ja")?,
                translated: field(code)?,
                ja_hash: field("ja_hash")?,
                translated_hash: field(&hash_key)?,
            };
            let file = section.file.strip_prefix(prefix).map(str::to_string).ok_or_else(|| {
                format!(
                    "{} 番目の [[section]] の file が {prefix} で始まらない（リポジトリルート相対で書く）",
                    index + 1
                )
            })?;
            Ok(Section { file, ..section })
        })
        .collect()
}

/// Makes the form in which the mapping table is written (the head comment, and a [[section]] per row).
pub fn render(sections: &[Section], lang: Lang) -> String {
    render_under(sections, lang, HEADER, PACKAGE_PREFIX)
}

/// `render` with another head comment and another prefix of the `file` values (→ `parse_under`).
pub fn render_under(sections: &[Section], lang: Lang, header: &str, prefix: &str) -> String {
    let code = lang.code();
    let mut out = header.to_string();
    for section in sections {
        let _ = write!(
            out,
            "\n[[section]]\nfile = {}\nja = {}\n{code} = {}\nja_hash = {}\n{code}_hash = {}\n",
            pyjson::dump::quoted(&format!("{prefix}{}", section.file)),
            pyjson::dump::quoted(&section.ja),
            pyjson::dump::quoted(&section.translated),
            pyjson::dump::quoted(&section.ja_hash),
            pyjson::dump::quoted(&section.translated_hash),
        );
    }
    out
}

/// The bundled mapping table (read only once per language). Empty if missing or unreadable.
pub fn bundled(lang: Lang) -> &'static [Section] {
    static EN: OnceLock<Vec<Section>> = OnceLock::new();
    let load = || {
        data::text(&table_path(lang))
            .and_then(|text| parse(text, lang).ok())
            .unwrap_or_default()
    };
    match lang {
        Lang::Ja => &[],
        Lang::En => EN.get_or_init(load),
    }
}

/// Whether a translation of the original `rel` is in the bundle.
pub fn has_translation(lang: Lang, rel: &str) -> bool {
    lang != SOURCE && data::get(&translated_path(lang, rel)).is_some()
}

/// Maps, in the mapping table, the slug `ja` of a heading of the original `rel` to the translation's slug. None if it is not in the table.
pub fn translated_slug<'a>(sections: &'a [Section], rel: &str, ja: &str) -> Option<&'a str> {
    sections
        .iter()
        .find(|section| section.file == rel && section.ja == ja)
        .map(|section| section.translated.as_str())
}

/// Groups the rows of the mapping table by file in heading order (files are in the order they first appear in the table).
pub fn by_file(sections: &[Section]) -> Vec<(String, Vec<&Section>)> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: BTreeMap<String, Vec<&Section>> = BTreeMap::new();
    for section in sections {
        if !groups.contains_key(&section.file) {
            order.push(section.file.clone());
        }
        groups.entry(section.file.clone()).or_default().push(section);
    }
    order
        .into_iter()
        .map(|file| {
            let rows = groups.remove(&file).unwrap_or_default();
            (file, rows)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_follow_headings_outside_fences() {
        let text = "# 頭\n\n前置き\n\n# 次\n\n```bash\n# フェンスの中\n```\n\n## 下の節\n本文\n\n# 次\n";
        let found = parts(text);
        let slugs: Vec<&str> = found.iter().map(|part| part.slug.as_str()).collect();
        // The second and later of the same slug are numbered (same as the document check). A # inside a fence is not a heading.
        assert_eq!(slugs, ["頭", "次", "下の節", "次-1"]);
        assert_eq!(found.iter().map(|part| part.level).collect::<Vec<_>>(), [1, 1, 2, 1]);
        assert_eq!(found[0].body, "# 頭\n\n前置き");
        assert_eq!(found[1].body, "# 次\n\n```bash\n# フェンスの中\n```");
        assert_eq!(found[3].body, "# 次");
    }

    #[test]
    fn first_part_starts_at_the_head_of_the_file() {
        let found = parts("前置き\n# 頭\n本文\n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].body, "前置き\n# 頭\n本文");
    }

    // A translation other than .md makes the whole file one section with no slug.
    #[test]
    fn data_files_are_one_section_without_slug() {
        let found = parts_of("package.fragment.json", "{\n  \"a\": \"# 見出しではない\"\n}\n\n");
        assert_eq!(
            found,
            vec![Part {
                level: 0,
                slug: String::new(),
                body: "{\n  \"a\": \"# 見出しではない\"\n}".to_string(),
            }]
        );
        assert_eq!(parts_of("docs/a.md", "# 頭\n本文\n"), parts("# 頭\n本文\n"));
    }

    #[test]
    fn hash_ignores_trailing_blank_lines_only() {
        let one = parts("# a\n本文\n");
        let two = parts("# a\n本文\n\n\n");
        let other = parts("# a\n本文。\n");
        assert_eq!(hash(&one[0].body), hash(&two[0].body));
        assert_ne!(hash(&one[0].body), hash(&other[0].body));
        assert_eq!(hash("x").len(), 12);
    }

    #[test]
    fn table_round_trips() {
        let rows = vec![Section {
            file: "docs/a.md".to_string(),
            ja: "見出し".to_string(),
            translated: "heading".to_string(),
            ja_hash: "0123456789ab".to_string(),
            translated_hash: "ba9876543210".to_string(),
        }];
        let text = render(&rows, Lang::En);
        assert!(text.starts_with(HEADER));
        assert!(
            text.contains(
                "\n[[section]]\nfile = \"src/agents_harness/docs/a.md\"\nja = \"見出し\"\nen = \"heading\"\n"
            )
        );
        assert_eq!(parse(&text, Lang::En).unwrap(), rows);
        assert_eq!(parse(HEADER, Lang::En).unwrap(), Vec::new());
        // Failing examples: a row with a missing field, and a section that is not an array of tables.
        assert!(
            parse("[[section]]\nfile = \"a\"\n", Lang::En)
                .unwrap_err()
                .contains("ja")
        );
        assert!(parse("section = 1\n", Lang::En).is_err());
        let bare = "[[section]]\nfile = \"docs/a.md\"\nja = \"a\"\nen = \"a\"\nja_hash = \"\"\nen_hash = \"\"\n";
        assert!(parse(bare, Lang::En).unwrap_err().contains("リポジトリルート相対"));
    }

    #[test]
    fn locale_paths() {
        assert_eq!(translated_path(Lang::En, "docs/a.md"), "locales/en/docs/a.md");
        assert_eq!(strip_locale("locales/en/docs/a.md"), Some((Lang::En, "docs/a.md")));
        // The locations of the original language and of an unknown language are not translation locations.
        assert_eq!(strip_locale("locales/ja/docs/a.md"), None);
        assert_eq!(strip_locale("locales/fr/docs/a.md"), None);
        assert_eq!(strip_locale("docs/a.md"), None);
    }

    #[test]
    fn slugs_are_mapped_by_file_and_heading() {
        let rows = vec![Section {
            file: "docs/a.md".to_string(),
            ja: "見出し".to_string(),
            translated: "heading".to_string(),
            ja_hash: String::new(),
            translated_hash: String::new(),
        }];
        assert_eq!(translated_slug(&rows, "docs/a.md", "見出し"), Some("heading"));
        assert_eq!(translated_slug(&rows, "docs/b.md", "見出し"), None);
        assert_eq!(translated_slug(&rows, "docs/a.md", "無い"), None);
    }

    // The bundled mapping table can be read, and the translation of each file in the table is in the bundle.
    #[test]
    fn bundled_table_reads_and_names_bundled_translations() {
        let text = data::text(&table_path(Lang::En)).expect("bundled mapping table");
        let rows = parse(text, Lang::En).expect("the mapping table can be read");
        assert!(!rows.is_empty(), "the mapping table is empty");
        assert_eq!(bundled(Lang::En), rows.as_slice());
        for (file, _) in by_file(&rows) {
            assert!(data::get(&file).is_some(), "the original is not bundled: {file}");
            assert!(
                has_translation(Lang::En, &file),
                "the translation is not bundled: {file}"
            );
        }
        assert!(!has_translation(Lang::Ja, "docs/hooks.md"));
    }
}
