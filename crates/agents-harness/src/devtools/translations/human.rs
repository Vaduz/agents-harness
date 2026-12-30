//! The documents that people read, which have a Japanese original and an English translation outside the package (→
//! docs/development.md#人向けの文書は日本語が原文で英語の訳を持つ). They are not delivered and not bundled, so their table
//! (`docs/en/sections.toml`) is separate from the table of the delivered documents and its `file` values are paths from the
//! repository root.
//!
//! `PAIRS` declares which documents have a translation. A pair is checked when its original or its translation exists, or
//! the table lists it, so deleting one of the two is found, and a temporary clone that has none of them is left alone.
//!
//! The checks are the 4 of the delivered documents (pair and structure, agreement with the table, staleness, links) and two
//! more: each document of a pair links to the other language in its first section, and the lines of the code blocks that
//! the reader types or pastes are the same in both languages.
//!
//! This file holds the declaration, the reading, the checks in order and the writing of the table. `links` holds the
//! checks of the links, and `commands` the check of the code blocks.

mod commands;
mod generated;
mod links;

use super::pairing::levels;
use super::{check, print_list, rebuild};
use crate::i18n::Lang;
use crate::i18n::sections::{self, Part, Section};
use commands::command_mismatch;
pub(super) use generated::Generated;
use links::switch_links;

/// The language of the translations of these documents (the originals are Japanese).
const LANG: Lang = Lang::En;

/// The table, from the repository root.
pub(super) const TABLE: &str = "docs/en/sections.toml";

/// The directory whose `.md` files must all be a translation that `PAIRS` declares.
pub(super) const TRANSLATION_DIR: &str = "docs/en";

/// One document and its translation, as paths from the repository root.
#[derive(Clone, Copy)]
pub(super) struct Pair<'a> {
    pub original: &'a str,
    pub translation: &'a str,
    pub generated: Generated,
}

const fn pair(original: &'static str, translation: &'static str, generated: Generated) -> Pair<'static> {
    Pair {
        original,
        translation,
        generated,
    }
}

/// The documents that have a translation. To add a document, add a line here, write the translation and run
/// `translations`.
pub(super) const PAIRS: &[Pair<'static>] = &[
    pair("README.ja.md", "README.md", Generated::Nothing),
    pair("docs/install.md", "docs/en/install.md", Generated::Nothing),
    pair("docs/dashboard.md", "docs/en/dashboard.md", Generated::Nothing),
    pair("docs/upgrade.md", "docs/en/upgrade.md", Generated::Nothing),
    pair("docs/commands.md", "docs/en/commands.md", Generated::CommandReference),
    pair("docs/doctor.md", "docs/en/doctor.md", Generated::ConditionLines),
];

/// The `.md` files under `docs/en/`, as paths from the repository root.
pub(super) fn translations(root: &std::path::Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join(TRANSLATION_DIR)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| format!("{TRANSLATION_DIR}/{}", entry.file_name().to_string_lossy()))
        .filter(|path| path.ends_with(".md"))
        .collect();
    out.sort();
    out
}

const HEADER: &str = "\
# The table mapping the sections of the documents that people read: the Japanese original and the English translation.
# It is not bundled into the executable and not distributed. It is not written by hand: the development subcommand
# translations writes it (→ docs/development.md#人向けの文書は日本語が原文で英語の訳を持つ).
#
# One table per heading of an original, in the order of the headings in the file. Headings are paired by position.
#   file               path of the original (from the repository root). The translation is declared in
#                      crates/agents-harness/src/devtools/translations/human.rs
#   ja / en            slug of the heading
#   ja_hash / en_hash  first 12 hex digits of the sha256 of the section body, without the parts that a generator writes
#                      (→ docs/development.md#人向けの文書は日本語が原文で英語の訳を持つ)
";

/// What one run reads. `read` reads a file by its path from the repository root. `translations` is the `.md` files under
/// `docs/en/`, and `package_rows` is the table of the delivered documents, for links that go to them.
pub(super) struct Human<'a> {
    pub read: &'a dyn Fn(&str) -> Option<String>,
    pub pairs: &'a [Pair<'a>],
    pub translations: &'a [String],
    pub package_rows: &'a [Section],
}

impl Human<'_> {
    fn rows(&self) -> Result<Vec<Section>, String> {
        let text = (self.read)(TABLE).unwrap_or_default();
        sections::parse_under(&text, LANG, "").map_err(|why| format!("{TABLE} が読めない: {why}"))
    }

    fn present(&self, rows: &[Section], pair: &Pair) -> bool {
        let original = pair.original;
        (self.read)(original).is_some()
            || (self.read)(pair.translation).is_some()
            || rows.iter().any(|row| row.file == original)
    }

    /// Whether there is anything to check or write.
    pub(super) fn applies(&self) -> bool {
        let rows = self.rows().unwrap_or_default();
        !self.translations.is_empty()
            || (self.read)(TABLE).is_some()
            || self.pairs.iter().any(|pair| self.present(&rows, pair))
    }

    /// The sections of a pair, or why they cannot be paired.
    fn paired(&self, pair: &Pair) -> Result<(Vec<Part>, Vec<Part>), String> {
        let (original, translation) = (pair.original, pair.translation);
        let ja = (self.read)(original).ok_or_else(|| format!("{original}: 原文が無い（訳は {translation}）"))?;
        let en = (self.read)(translation).ok_or_else(|| format!("{original}: 訳 {translation} が無い"))?;
        let (mut ja, en) = (sections::parts(&ja), sections::parts(&en));
        pair.generated.cut(&mut ja);
        if levels(&ja) != levels(&en) {
            return Err(format!(
                "{original}: 見出しの並びと階層が原文と訳で違う（原文 {}・訳 {translation} {}）",
                levels(&ja),
                levels(&en)
            ));
        }
        Ok((ja, en))
    }

    /// Runs the checks and prints the result. 0 when there is no mismatch.
    pub(super) fn report(&self) -> i32 {
        let problems = self.problems();
        if problems.is_empty() {
            println!(
                "{TABLE}: 人向けの文書の訳と対応表は合っている{}",
                super::sizes(&self.rows().unwrap_or_default())
            );
            return 0;
        }
        print_list(
            &format!("{TABLE}: 人向けの文書の訳の食い違い {} 件", problems.len()),
            &problems,
        );
        1
    }

    /// The 6 checks. Returns the mismatches.
    pub(super) fn problems(&self) -> Vec<String> {
        let rows = match self.rows() {
            Ok(rows) => rows,
            Err(why) => return vec![why],
        };
        let mut out = check::ungrouped_rows(&rows, str::to_string);
        for path in self.translations {
            if !self.pairs.iter().any(|pair| pair.translation == path) {
                out.push(format!(
                    "{path}: 対の宣言に無い訳（devtools/translations/human.rs の PAIRS に原文と一緒に追加する）"
                ));
            }
        }
        let groups = sections::by_file(&rows);
        for (file, _) in &groups {
            if !self.pairs.iter().any(|pair| pair.original == file) {
                out.push(format!(
                    "{file}: 対応表の行が、対の宣言に無いファイルを指す（translations を実行して書き直す）"
                ));
            }
        }
        for pair in self.pairs {
            let (original, translation) = (pair.original, pair.translation);
            if !self.present(&rows, pair) {
                continue;
            }
            let (ja, en) = match self.paired(pair) {
                Ok(found) => found,
                Err(why) => {
                    out.push(why);
                    continue;
                }
            };
            out.extend(switch_links(original, translation, &ja, &en));
            let rows_of_file: Vec<&Section> = rows.iter().filter(|row| row.file == original).collect();
            if rows_of_file.len() != ja.len() {
                out.push(format!(
                    "{original}: 対応表の行（{}）と見出し（{}）の数が違う（translations を実行して書き直す）",
                    rows_of_file.len(),
                    ja.len()
                ));
                continue;
            }
            for (index, ((row, ja_part), en_part)) in rows_of_file.iter().zip(&ja).zip(&en).enumerate() {
                if let Some(found) = check::slug_mismatch(original, row, ja_part, en_part) {
                    out.push(found);
                    continue;
                }
                let ja_hand = pair.generated.hand_written(Lang::Ja, ja_part);
                let en_hand = pair.generated.hand_written(LANG, en_part);
                out.extend(check::staleness(original, row, &ja_hand, &en_hand));
                out.extend(self.link_mismatch(&rows, (original, translation), index, ja_part, en_part));
                out.extend(command_mismatch((original, translation), ja_part, en_part));
            }
        }
        out
    }

    /// Rebuilds the table and writes it with `write` when it changed. 0 when no mismatch remains.
    pub(super) fn update(&self, write: &dyn Fn(&str) -> Result<(), String>) -> i32 {
        let before = (self.read)(TABLE);
        let old = match self.rows() {
            Ok(rows) => rows,
            Err(why) => {
                eprintln!("{why}");
                return 1;
            }
        };
        rebuild::write_table(
            TABLE,
            before.as_deref(),
            self.rebuild(&old),
            |rows| sections::render_under(rows, LANG, HEADER, ""),
            write,
            |text| {
                let written = |rel: &str| {
                    if rel == TABLE {
                        Some(text.to_string())
                    } else {
                        (self.read)(rel)
                    }
                };
                Human {
                    read: &written,
                    ..*self
                }
                .problems()
            },
        )
    }

    /// The rows of all the pairs that are present, and the sections where only the original changed.
    fn rebuild(&self, old: &[Section]) -> rebuild::Rebuilt {
        let (mut out, mut notes, mut problems) = (Vec::new(), Vec::new(), Vec::new());
        for pair in self.pairs {
            let original = pair.original;
            if !self.present(old, pair) {
                continue;
            }
            let (ja, en) = match self.paired(pair) {
                Ok(found) => found,
                Err(why) => {
                    problems.push(why);
                    continue;
                }
            };
            let hashed = |lang, parts: &[Part]| {
                parts
                    .iter()
                    .map(|part| pair.generated.hand_written(lang, part))
                    .collect::<Vec<_>>()
            };
            let before: Vec<&Section> = old.iter().filter(|row| row.file == original).collect();
            let (ja, en) = (hashed(Lang::Ja, &ja), hashed(LANG, &en));
            rebuild::pair_rows(original, original, &before, (&ja, &en), &mut out, &mut notes);
        }
        if problems.is_empty() {
            Ok((out, notes))
        } else {
            Err(problems)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const PAIR: &[Pair] = &[pair("A.ja.md", "A.md", Generated::Nothing)];
    const JA: &str = "# 頭\n\n[English](./A.md#head)\n\n# 次\n\n[節](#頭) [他](./docs/b.md#b) \
        [届](./src/agents_harness/docs/hooks.md#x)\n\n```bash\nrun --a   # 注釈\n# 行の注釈\n```\n";
    const EN: &str = "# Head\n\n[日本語](./A.ja.md#頭)\n\n# Next\n\n[s](#head) [o](./docs/b.md#b) \
        [d](./src/agents_harness/locales/en/docs/hooks.md#x-en)\n\n```bash\nrun --a   # comment\n```\n";

    fn files() -> BTreeMap<String, String> {
        [("A.ja.md", JA), ("A.md", EN)]
            .into_iter()
            .map(|(path, text)| (path.to_string(), text.to_string()))
            .collect()
    }

    fn package_rows() -> Vec<Section> {
        vec![Section {
            file: "docs/hooks.md".to_string(),
            ja: "x".to_string(),
            translated: "x-en".to_string(),
            ja_hash: String::new(),
            translated_hash: String::new(),
        }]
    }

    /// Writes the table from `files`, then applies `edit` to the clone and checks.
    fn after(edit: impl FnOnce(&mut BTreeMap<String, String>)) -> Vec<String> {
        let mut clone = files();
        let package_rows = package_rows();
        let table = {
            let read = |rel: &str| clone.get(rel).cloned();
            let human = Human {
                read: &read,
                pairs: PAIR,
                translations: &[],
                package_rows: &package_rows,
            };
            let (rows, _) = human.rebuild(&[]).expect("the table can be built");
            sections::render_under(&rows, LANG, HEADER, "")
        };
        clone.insert(TABLE.to_string(), table);
        edit(&mut clone);
        let read = |rel: &str| clone.get(rel).cloned();
        Human {
            read: &read,
            pairs: PAIR,
            translations: &[],
            package_rows: &package_rows,
        }
        .problems()
    }

    fn change(path: &'static str, from: &'static str, to: &'static str) -> Vec<String> {
        after(|clone| {
            let text = clone[path].replacen(from, to, 1);
            assert_ne!(text, clone[path], "{from}");
            clone.insert(path.to_string(), text);
        })
    }

    fn assert_one(found: &[String], words: &[&str]) {
        assert_eq!(found.len(), 1, "{found:?}");
        for word in words {
            assert!(found[0].contains(word), "{word}: {found:?}");
        }
    }

    #[test]
    fn a_fresh_table_passes() {
        assert_eq!(after(|_| {}), Vec::<String>::new());
    }

    #[test]
    fn a_section_changed_in_one_language_is_named() {
        assert_one(
            &change("A.ja.md", "# 次\n", "# 次\n\n足した。\n"),
            &["A.ja.md", "#次", "古い"],
        );
        assert_one(
            &change("A.md", "# Next\n", "# Next\n\nAdded.\n"),
            &["A.ja.md", "#next", "対応表と違う"],
        );
    }

    #[test]
    fn a_missing_file_of_a_pair_and_an_undeclared_translation_are_found() {
        assert_one(
            &after(|clone| {
                clone.remove("A.md");
            }),
            &["訳 A.md が無い"],
        );
        assert_one(
            &after(|clone| {
                clone.remove("A.ja.md");
            }),
            &["原文が無い"],
        );
        // Passing example: a clone that has neither document nor table has nothing to check.
        let read = |_: &str| None;
        let none = Human {
            read: &read,
            pairs: PAIR,
            translations: &[],
            package_rows: &[],
        };
        assert!(!none.applies());
        assert_eq!(none.problems(), Vec::<String>::new());
        let stray = vec!["docs/en/c.md".to_string()];
        let found = Human {
            translations: &stray,
            ..none
        };
        assert!(found.applies());
        assert_one(&found.problems(), &["docs/en/c.md", "宣言に無い"]);
    }

    #[test]
    fn a_link_must_go_to_the_translation_where_there_is_one() {
        // Failing examples: the Japanese slug of its own heading, and the Japanese copy of a delivered document.
        for (from, to) in [
            ("(#head)", "(#頭)"),
            ("locales/en/docs/hooks.md#x-en", "docs/hooks.md#x"),
            ("(./docs/b.md#b)", "(./docs/c.md#b)"),
        ] {
            let found = change("A.md", from, to);
            assert!(
                found.iter().any(|line| line.contains("リンクが原文と合わない")),
                "{from}: {found:?}"
            );
        }
    }

    #[test]
    fn each_document_links_to_the_other_language_at_its_head() {
        let found = change("A.md", "[日本語](./A.ja.md#頭)", "日本語");
        assert!(found.iter().any(|line| line.starts_with("A.md: 最初の節")), "{found:?}");
        let found = change("A.ja.md", "[English](./A.md#head)", "English");
        assert!(
            found
                .iter()
                .any(|line| line.starts_with("A.ja.md: 最初の節")
                    && line.contains("[English](A.md#head) の行を追加する")),
            "{found:?}"
        );
    }

    #[test]
    fn commands_are_the_same_and_comments_may_differ() {
        let found = change("A.md", "run --a   # comment", "run --b   # comment");
        assert!(
            found.iter().any(|line| line.contains("コマンドが原文と違う")),
            "{found:?}"
        );
    }

    // A pair with generated lines: the case of `doctor.md`. Passing example: only the condition lines changed in both
    // languages (what `doctor-doc --write` does), so nothing is reported. Failing example: the condition lines changed in both
    // and the prose only in the original, which is reported as stale.
    #[test]
    fn generated_lines_are_not_covered_by_the_hashes() {
        const GENERATED: &[Pair] = &[pair("A.ja.md", "A.md", Generated::ConditionLines)];
        let ja = "# 頭\n\n[English](./A.md#head)\n\n内容: x\n- 設定:\n  - 条件 a\n";
        let en = "# Head\n\n[日本語](./A.ja.md#頭)\n\nContent: x\n- configured:\n  - condition a\n";
        let problems = |table: &str, ja: &str, en: &str| {
            let read = |rel: &str| match rel {
                "A.ja.md" => Some(ja.to_string()),
                "A.md" => Some(en.to_string()),
                TABLE => Some(table.to_string()),
                _ => None,
            };
            Human {
                read: &read,
                pairs: GENERATED,
                translations: &[],
                package_rows: &[],
            }
            .problems()
        };
        let read = |rel: &str| match rel {
            "A.ja.md" => Some(ja.to_string()),
            "A.md" => Some(en.to_string()),
            _ => None,
        };
        let (rows, _) = Human {
            read: &read,
            pairs: GENERATED,
            translations: &[],
            package_rows: &[],
        }
        .rebuild(&[])
        .expect("the table can be built");
        let table = sections::render_under(&rows, LANG, HEADER, "");
        let (ja_new, en_new) = (ja.replace("条件 a", "条件 b"), en.replace("condition a", "condition b"));
        assert_eq!(problems(&table, &ja_new, &en_new), Vec::<String>::new());
        assert_one(
            &problems(&table, &ja_new.replace("内容: x", "内容: y"), &en_new),
            &["A.ja.md", "古い"],
        );
    }

    // The developer group is the last one, so the sections that the English command reference leaves out are a tail of the
    // Japanese one. Passing example: that tail only in the original. Failing example: another section only in the original.
    #[test]
    fn only_the_developer_sections_may_be_missing_from_the_command_reference() {
        const REFERENCE: &[Pair] = &[pair("A.ja.md", "A.md", Generated::CommandReference)];
        assert_eq!(crate::cli::Group::ALL.last(), Some(&crate::cli::Group::Develop));
        let found = |ja: &str| {
            let read = |rel: &str| match rel {
                "A.ja.md" => Some(ja.to_string()),
                "A.md" => Some("# Head\n\n## g\n".to_string()),
                _ => None,
            };
            Human {
                read: &read,
                pairs: REFERENCE,
                translations: &[],
                package_rows: &[],
            }
            .paired(&REFERENCE[0])
            .is_ok()
        };
        assert!(found("# 頭\n\n## g\n\n## ハーネスの開発\n\n### a\n"));
        assert!(!found("# 頭\n\n## g\n\n## h\n\n## ハーネスの開発\n"));
    }

    // The settings keep their own lists of these documents, so they are tied to `PAIRS`: `harness doc-search` leaves out
    // every translation and keeps every original (so the same section is not listed in both languages), and both
    // documents of a pair are exempt from the markup check.
    #[test]
    fn this_repository_keeps_its_settings_in_step_with_the_pairs() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/agent-harness.toml");
        let config: toml::Table = std::fs::read_to_string(file).expect("settings").parse().expect("TOML");
        let excluded: Vec<&str> = config["docs"]["search_exclude"]
            .as_array()
            .expect("search_exclude")
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        let is_excluded = |path: &str| excluded.iter().any(|prefix| path.starts_with(prefix));
        for Pair {
            original, translation, ..
        } in PAIRS
        {
            assert!(is_excluded(translation), "{translation} is searched");
            assert!(!is_excluded(original), "{original} is not searched");
            for document in [original, translation] {
                assert!(
                    config["docs"]["markup_exempt"].get(*document).is_some(),
                    "{document} is not in markup_exempt"
                );
            }
        }
    }
}
