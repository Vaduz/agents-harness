//! The 4 checks (`translations --check`): the existence and structure of the pairs, the agreement with the correspondence
//! table, the staleness, and the correspondence of links (the last is in `links`). This module holds the checks of one
//! table row or one file and the order in which their mismatches are put together.

use super::{Tree, links, pairing, print_list, shown, sizes};
use crate::i18n::sections::{self, Section};

/// Runs the checks and prints the result. 0 when there is no mismatch, otherwise 1.
pub(super) fn report(tree: &Tree) -> i32 {
    let table = sections::table_path(tree.lang);
    let shown = shown(&table);
    let text = (tree.read)(&table).unwrap_or_default();
    let problems = problems(tree, &text);
    if problems.is_empty() {
        let rows = sections::parse(&text, tree.lang).unwrap_or_default();
        println!("{shown}: 訳と対応表は合っている{}", sizes(&rows));
        return 0;
    }
    print_list(
        &format!("{shown}: 訳と対応表の食い違い {} 件", problems.len()),
        &problems,
    );
    1
}

/// How a section is named in the output (a non-`.md` translation has an empty slug, and the whole file is one section).
/// After the slug, the whitespace that separates it from the following word is added.
pub(super) fn part_label(slug: &str) -> String {
    if slug.is_empty() {
        "ファイル全体".to_string()
    } else {
        format!("節 #{slug} ")
    }
}

/// The mismatches of the table's rows not being grouped by file (they are paired by position, so if another file is
/// interleaved the order cannot be read). One line for each file that appears again after another file.
pub(super) fn ungrouped_rows(rows: &[Section], name: fn(&str) -> String) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for row in rows {
        if seen.last() != Some(&row.file.as_str()) {
            if seen.contains(&row.file.as_str()) {
                out.push(format!(
                    "{}: 対応表の行がファイルごとにまとまっていない",
                    name(&row.file)
                ));
            }
            seen.push(&row.file);
        }
    }
    out
}

/// Check 1a. The mismatches of the translations in the translation location: each must be of a target to translate (.md,
/// DATA_FILES or a seed), have an original, and be listed in the table.
fn stray_translations(tree: &Tree, groups: &[(String, Vec<&Section>)]) -> Vec<String> {
    let mut out = Vec::new();
    for path in tree.translated {
        let Some((_, original)) = sections::strip_locale(path) else {
            continue;
        };
        if !original.ends_with(".md") && !sections::DATA_FILES.contains(&original) && !sections::is_seed(original) {
            out.push(format!(
                "{}: 訳す対象でない（訳すのは届ける .md と {} と、テンプレートの seed）",
                shown(path),
                sections::DATA_FILES.join("・")
            ));
        } else if (tree.read)(original).is_none() {
            out.push(format!(
                "{}: 原文 {} が無い（訳だけのファイル）",
                shown(path),
                shown(original)
            ));
        } else if !groups.iter().any(|(file, _)| file == original) {
            out.push(format!(
                "{}: 対応表に載っていない（translations {} で足す）",
                shown(path),
                shown(original)
            ));
        }
    }
    out
}

/// Check 1b. The mismatches of the originals that must have a translation but have none (one that is in the table but
/// has no translation is caught by the existence of the pair in `file_problems`).
fn missing_translations(tree: &Tree, groups: &[(String, Vec<&Section>)]) -> Vec<String> {
    let mut out = Vec::new();
    for original in tree.required {
        let target = sections::translated_path(tree.lang, original);
        if !tree.translated.contains(&target) && !groups.iter().any(|(file, _)| file == original) {
            out.push(format!(
                "{}: 訳が無い（{} に訳を置き、translations {} で足す）",
                shown(original),
                shown(&target),
                shown(original)
            ));
        }
    }
    out
}

/// Check 2. The mismatch when a table row's slugs differ from the slugs of the headings at the same position.
pub(super) fn slug_mismatch(
    name: &str,
    row: &Section,
    original: &sections::Part,
    translation: &sections::Part,
) -> Option<String> {
    (row.ja != original.slug || row.translated != translation.slug).then(|| {
        format!(
            "{name}: 対応表の行（{} / {}）が、同じ位置の見出しの slug（{} / {}）と違う（translations を打って書き直す）",
            row.ja, row.translated, original.slug, translation.slug
        )
    })
}

/// Check 3. The mismatch when the original has changed since the table (stale), or when only the translation differs
/// from the table.
pub(super) fn staleness(
    name: &str,
    row: &Section,
    original: &sections::Part,
    translation: &sections::Part,
) -> Option<String> {
    if row.ja_hash != sections::hash(&original.body) {
        Some(format!(
            "{name}: 訳の{}が古い（原文の{}が対応表の後に変わった。訳を直してから translations を打つ）",
            part_label(&translation.slug),
            part_label(&original.slug)
        ))
    } else if row.translated_hash != sections::hash(&translation.body) {
        Some(format!(
            "{name}: 訳の{}が対応表と違う（訳を直したら translations を打って表を書き直す）",
            part_label(&translation.slug)
        ))
    } else {
        None
    }
}

/// Checks 1c to 4 for one file: the existence and structure of the pair, the agreement with the table, the staleness
/// and the correspondence of links. If the pair does not exist or the number of rows differs, only that mismatch is
/// returned; if a row's slugs differ, the later checks of that row are skipped.
fn file_problems(tree: &Tree, rows: &[Section], file: &str, rows_of_file: &[&Section]) -> Vec<String> {
    let name = shown(file);
    // 1. Existence and structure of the pair.
    let (ja, other) = match pairing::paired(tree, file) {
        Ok(found) => found,
        Err(why) => return vec![why],
    };
    // 2. Agreement with the correspondence table.
    if rows_of_file.len() != ja.len() {
        return vec![format!(
            "{name}: 対応表の行が {} 件で、見出しの {} 件と違う（translations を打って書き直す）",
            rows_of_file.len(),
            ja.len()
        )];
    }
    let mut out = Vec::new();
    for ((row, original), translation) in rows_of_file.iter().zip(&ja).zip(&other) {
        if let Some(why) = slug_mismatch(&name, row, original, translation) {
            out.push(why);
            continue;
        }
        // 3. Staleness.
        out.extend(staleness(&name, row, original, translation));
        // 4. Correspondence of links.
        out.extend(links::mismatch(tree, rows, file, original, translation));
    }
    out
}

/// The 4 checks. `table` is the body of the correspondence table. Returns the sequence of mismatches.
///
/// The stages run in this order, and their mismatches are put in this order: the table's reading (if it cannot be read,
/// only that is returned), `ungrouped_rows`, `stray_translations`, `missing_translations`, and then for each file in the
/// table `file_problems` (which runs `slug_mismatch`, `staleness` and `links::mismatch` for each row). All the stages
/// are independent of each other except that they share the table's rows and the files read.
pub(super) fn problems(tree: &Tree, table: &str) -> Vec<String> {
    let rows = match sections::parse(table, tree.lang) {
        Ok(rows) => rows,
        Err(why) => return vec![format!("対応表が読めない: {why}")],
    };
    let groups = sections::by_file(&rows);
    let mut out = ungrouped_rows(&rows, shown);
    out.extend(stray_translations(tree, &groups));
    out.extend(missing_translations(tree, &groups));
    for (file, rows_of_file) in &groups {
        out.extend(file_problems(tree, &rows, file, rows_of_file));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::{
        ALL, BOTH, EN, FRAGMENT_EN, FRAGMENT_JA, SEEDS, base, check_required, check_with, part, row, run, run_rows,
        with, with_fragment, with_seeds, without,
    };
    use super::super::rebuild::rebuild;
    use super::*;
    use crate::i18n::Lang;

    // Passing example: right after building the table from the current clone.
    #[test]
    fn fresh_table_passes() {
        assert_eq!(run(&base(), BOTH, |_| {}), Vec::<String>::new());
    }

    // 1. Existence and structure of the pair.
    #[test]
    fn pairs_and_structure() {
        let rows = run_rows(&base(), BOTH);
        // No translation.
        let found = check_with(&without(base(), "locales/en/docs/hooks.md"), &rows);
        assert!(
            found
                .iter()
                .any(|line| line.contains("訳 src/agents_harness/locales/en/docs/hooks.md が無い")),
            "{found:?}"
        );
        // The heading hierarchy differs.
        let shifted = with(base(), "locales/en/docs/hooks.md", "## x en\n\nBody.\n");
        let found = check_with(&shifted, &rows);
        assert!(
            found
                .iter()
                .any(|line| line.contains("見出しの並びと階層が原文と訳で違う")),
            "{found:?}"
        );
        // A translation not listed in the table, and a translation with no original.
        let found = run(&base(), &["docs/a.md"], |_| {});
        assert!(
            found
                .iter()
                .any(|line| line
                    .contains("対応表に載っていない（translations src/agents_harness/docs/hooks.md で足す）")),
            "{found:?}"
        );
        let orphan = with(base(), "locales/en/docs/only.md", "# only\n");
        let found = check_with(&orphan, &rows);
        assert!(
            found
                .iter()
                .any(|line| line.contains("原文 src/agents_harness/docs/only.md が無い")),
            "{found:?}"
        );
    }

    // Originals that must have a translation. The passing example is a clone where all have a
    // translation and are listed in the table.
    #[test]
    fn required_files_must_have_translations() {
        let files = with_fragment();
        let rows = run_rows(&files, ALL);
        assert_eq!(check_required(&files, &rows, ALL), Vec::<String>::new());
        // A delivered .md has no translation.
        let found = check_required(&files, &rows, &["docs/a.md", "docs/other.md"]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains(
                "src/agents_harness/docs/other.md: 訳が無い（src/agents_harness/locales/en/docs/other.md に訳を置き"
            ),
            "{found:?}"
        );
        // A file that is not a target of translation is in the translation location (it would be delivered in place of
        // the original at delivery).
        let stray = with(files.clone(), "locales/en/wiring/codex-hooks.json", "{}\n");
        let found = check_required(&stray, &rows, ALL);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("src/agents_harness/locales/en/wiring/codex-hooks.json: 訳す対象でない"),
            "{found:?}"
        );
    }

    // A non-.md translation is one section for the whole file, and for JSON, everything outside _comment is the same as
    // the original.
    #[test]
    fn data_files_pair_as_a_whole() {
        let files = with_fragment();
        let rows = run_rows(&files, ALL);
        let fragment: Vec<&Section> = rows.iter().filter(|row| row.file == "package.fragment.json").collect();
        assert_eq!(fragment.len(), 1, "{rows:?}");
        assert_eq!((fragment[0].ja.as_str(), fragment[0].translated.as_str()), ("", ""));
        // A translation that differs outside _comment fails without writing the table.
        let drifted = with(
            files.clone(),
            "locales/en/package.fragment.json",
            &FRAGMENT_EN.replace("eslint .", "eslint src"),
        );
        let found = check_required(&drifted, &rows, ALL);
        assert!(
            found
                .iter()
                .any(|line| line.contains("訳の _comment の外の中身が原文と違う")),
            "{found:?}"
        );
        let read = |rel: &str| drifted.get(rel).cloned();
        let tree = Tree {
            lang: Lang::En,
            read: &read,
            translated: &[],
            required: &[],
            deliver: &[],
        };
        assert!(rebuild(&tree, &rows, None).is_err());
        // Fixing only the original's _comment makes the translation stale.
        let stale = with(
            files.clone(),
            "package.fragment.json",
            &FRAGMENT_JA.replace("手で写す断片", "手で写す断片（直した）"),
        );
        let found = check_required(&stale, &rows, ALL);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("訳のファイル全体が古い"), "{found:?}");
        // A translation that cannot be read as JSON.
        let broken = with(files, "locales/en/package.fragment.json", "{");
        let found = check_required(&broken, &rows, ALL);
        assert!(
            found.iter().any(|line| line.contains("訳が JSON として読めない")),
            "{found:?}"
        );
    }

    // 2. Agreement with the correspondence table.
    #[test]
    fn table_must_match_headings() {
        let found = run(&base(), BOTH, |rows| rows[0].translated = "other".to_string());
        assert!(
            found.iter().any(|line| line.contains("同じ位置の見出しの slug")),
            "{found:?}"
        );
        let found = run(&base(), BOTH, |rows| {
            rows.remove(1);
        });
        assert!(
            found
                .iter()
                .any(|line| line.contains("対応表の行が 1 件で、見出しの 2 件と違う")),
            "{found:?}"
        );
        // A table not grouped by file.
        let found = run(&base(), BOTH, |rows| rows.swap(1, 2));
        assert!(found.iter().any(|line| line.contains("まとまっていない")), "{found:?}");
    }

    // 3. Staleness. If the original changes, the translation is stale. If only the translation changes, it differs from
    //    the table.
    #[test]
    fn stale_sections_are_found() {
        let rows = run_rows(&base(), BOTH);
        let changed = with(base(), "docs/hooks.md", "# x\n\n本文を直した。\n");
        let found = check_with(&changed, &rows);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("訳の節 #x-en が古い（原文の節 #x が"), "{found:?}");
        let changed = with(base(), "locales/en/docs/hooks.md", "# x en\n\nBody changed.\n");
        let found = check_with(&changed, &rows);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("訳の節 #x-en が対応表と違う"), "{found:?}");
        // A difference only in trailing blank lines does not fail.
        let trailing = with(base(), "docs/hooks.md", "# x\n\n本文。\n\n\n");
        assert_eq!(check_with(&trailing, &rows), Vec::<String>::new());
    }

    // 4. Correspondence of links. A destination with a translation becomes the translation location and the
    //    translation's slug; a destination without one keeps the original's slug.
    #[test]
    fn links_must_correspond() {
        let rows = run_rows(&base(), BOTH);
        // A translation that still points to a destination with a translation as the original.
        let wrong = with(
            base(),
            "locales/en/docs/a.md",
            &EN.replace("./hooks.md#x-en", "../../../docs/hooks.md#x"),
        );
        let rows_wrong = run_rows(&wrong, BOTH);
        let found = check_with(&wrong, &rows_wrong);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("原文から期待する先だけ: src/agents_harness/locales/en/docs/hooks.md#x-en・訳だけ: src/agents_harness/docs/hooks.md#x"),
            "{found:?}"
        );
        // A translation that dropped a destination without a translation, and a translation that mixed up an external
        // URL.
        let dropped = with(
            base(),
            "locales/en/docs/a.md",
            &EN.replace("[a](../../../docs/other.md#節) ", ""),
        );
        let found = check_with(&dropped, &run_rows(&dropped, BOTH));
        assert!(
            found.iter().any(|line| line.contains("docs/other.md#節・訳だけ: 無し")),
            "{found:?}"
        );
        let url = with(
            base(),
            "locales/en/docs/a.md",
            &EN.replace("example.com/a", "example.com/b"),
        );
        let found = check_with(&url, &run_rows(&url, BOTH));
        assert!(
            found.iter().any(|line| line.contains("https://example.com/b")),
            "{found:?}"
        );
        // Passing example: in the same table, only the way the link is written (with or without ./) differs.
        let plain = with(
            base(),
            "locales/en/docs/a.md",
            &EN.replace("./hooks.md#x-en", "hooks.md#x-en"),
        );
        assert_eq!(check_with(&plain, &run_rows(&plain, BOTH)), Vec::<String>::new());
        assert_eq!(check_with(&base(), &rows), Vec::<String>::new());
    }

    #[test]
    fn seeds_pair_like_documents() {
        // Passing example: a Markdown seed is paired by headings, and other seeds by the whole file. Links are resolved
        // by derived-repository clone paths, and if the destination (a delivered document or a seed) has a translation,
        // the anchor is mapped to the translation's slug for comparison (the path is not changed).
        let files = with_seeds();
        assert_eq!(run(&files, SEEDS, |_| {}), Vec::<String>::new());
        let rows = run_rows(&files, SEEDS);
        assert_eq!(
            rows.iter()
                .filter(|row| row.file == "template/.config/a.toml.seed")
                .count(),
            1,
            "a seed that is not Markdown is 1 row for the whole file"
        );
        // Failing example: a translated seed still points to the heading of the delivered document's original (the
        // translated document is delivered to the en clone).
        let files = with(
            with_seeds(),
            "locales/en/template/AGENTS.md.seed",
            "# Contents\n\n[h](./.agents/harness/docs/hooks.md#x) [d](./docs/d.md#section)\n",
        );
        let found = run(&files, SEEDS, |_| {});
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.iter().any(|p| p.contains("のリンク先が原文の節 #目次 と合わない（原文から期待する先だけ: .agents/harness/docs/hooks.md#x-en・訳だけ: .agents/harness/docs/hooks.md#x）")),
            "{found:?}"
        );
    }

    #[test]
    fn seed_code_lines_must_match() {
        // Failing example: a line outside comments that does not contain Japanese was changed in the translation (a key
        // was changed).
        let changed = with(
            with_seeds(),
            "locales/en/template/.config/a.toml.seed",
            "# A comment\n[docs.path_placeholders]\n\"y.md\" = \"a reason\"\n\n[language]\nrepository = \"en\"\n",
        );
        let rows = run_rows(&with_seeds(), SEEDS);
        let found = check_with(&changed, &rows);
        assert!(
            found
                .iter()
                .any(|p| p.contains("a.toml.seed: 注釈の外の行が原文と違う")),
            "{found:?}"
        );
        // Failing example: a line outside comments was added.
        let added = with(
            with_seeds(),
            "locales/en/template/.config/a.toml.seed",
            "# A comment\n[docs.path_placeholders]\n\"x.md\" = \"a reason\"\n\"z.md\" = \"more\"\n\n[language]\nrepository = \"en\"\n",
        );
        let found = check_with(&added, &rows);
        assert!(
            found
                .iter()
                .any(|p| p.contains("注釈の外の行の数が原文（4）と訳（5）で違う")),
            "{found:?}"
        );
        // Pair for the passing example: only values (after the delimiter of a line containing Japanese) and comments
        // are translated, and the language line carries that language's value.
        assert_eq!(
            pairing::same_code_lines("a = \"日本語\"\n", "a = \"English\"\n"),
            Ok(())
        );
        assert_eq!(
            pairing::same_code_lines("repository = \"ja\"\n", "repository = \"en\"\n"),
            Ok(())
        );
        assert!(pairing::same_code_lines("b = \"日本語\"\n", "a = \"English\"\n").is_err());
        assert!(pairing::same_code_lines("other = \"ja\"\n", "other = \"en\"\n").is_err());
    }

    // The delivered workflow, tmux layout, tool declaration and git hook: only comments are translated. Failing examples: a
    // version, a command line, a key or the shebang changed in one copy only. Passing example: only the comments differ.
    #[test]
    fn code_files_may_differ_only_in_comments() {
        let tools = ("harness-tools.toml", "# 道具。\n[tools]\nruff = \"0.17\"\n");
        let hook = ("githooks/pre-commit", "#!/bin/sh\n# 検査。\nexec \"$0\" check hook\n");
        let pair = |(rel, original): (&str, &str), translation: &str| {
            let target = sections::translated_path(Lang::En, rel);
            let read = |path: &str| {
                if path == rel {
                    Some(original.to_string())
                } else {
                    (path == target).then(|| translation.to_string())
                }
            };
            let tree = Tree {
                lang: Lang::En,
                read: &read,
                translated: &[],
                required: &[],
                deliver: &[],
            };
            pairing::paired(&tree, rel).map(|_| ())
        };
        assert_eq!(pair(tools, "# Tools.\n# More.\n[tools]\nruff = \"0.17\"\n"), Ok(()));
        assert!(pair(tools, "# Tools.\n[tools]\nruff = \"0.16\"\n").is_err());
        assert_eq!(pair(hook, "#!/bin/sh\n# Checks.\nexec \"$0\" check hook\n"), Ok(()));
        assert!(pair(hook, "#!/bin/sh\n# Checks.\nexec \"$0\" check all\n").is_err());
        assert!(pair(hook, "#!/bin/bash\n# Checks.\nexec \"$0\" check hook\n").is_err());
        let workflow = ("ci/harness-checks.yml", "# 検査。\nruns-on: ubuntu-24.04\n");
        let layout = ("tmuxp.yaml", "# 配置。\nsession_name: harness\n");
        assert_eq!(pair(workflow, "# Checks.\nruns-on: ubuntu-24.04\n"), Ok(()));
        assert!(pair(workflow, "# Checks.\nruns-on: ubuntu-22.04\n").is_err());
        assert_eq!(pair(layout, "# Layout.\nsession_name: harness\n"), Ok(()));
        assert!(pair(layout, "# Layout.\nsession_name: other\n").is_err());
    }

    #[test]
    fn seeds_are_translation_targets() {
        // Passing example: a seed in the translation location is a target of translation (if it is not listed in the
        // table, it says so).
        let files = with_seeds();
        let found = check_with(&files, &run_rows(&files, &["docs/hooks.md"]));
        assert!(
            found
                .iter()
                .any(|p| p.contains("locales/en/template/AGENTS.md.seed: 対応表に載っていない")),
            "{found:?}"
        );
        assert!(!found.iter().any(|p| p.contains("訳す対象でない")), "{found:?}");
    }

    // The table's rows must be grouped by file. The passing example is rows where each file is contiguous.
    #[test]
    fn ungrouped_rows_are_found() {
        let a = |slug: &str| row("docs/a.md", slug, slug, "", "");
        let b = row("docs/b.md", "x", "x", "", "");
        assert!(ungrouped_rows(&[a("1"), a("2"), b.clone()], shown).is_empty());
        let found = ungrouped_rows(&[a("1"), b, a("2")], shown);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].ends_with("docs/a.md: 対応表の行がファイルごとにまとまっていない"),
            "{found:?}"
        );
    }

    // A translation in the translation location. The passing example is one with an original that is in the table.
    #[test]
    fn stray_translations_are_found() {
        let r = row("docs/a.md", "x", "x", "", "");
        let groups = sections::by_file(std::slice::from_ref(&r));
        let read = |rel: &str| (rel == "docs/a.md" || rel == "docs/b.md").then(String::new);
        let list = |paths: &[&str]| paths.iter().map(ToString::to_string).collect::<Vec<_>>();
        let strays = |paths: &[&str]| {
            let translated = list(paths);
            let tree = Tree {
                lang: Lang::En,
                read: &read,
                translated: &translated,
                required: &[],
                deliver: &[],
            };
            stray_translations(&tree, &groups)
        };
        assert!(strays(&["locales/en/docs/a.md"]).is_empty());
        let found = strays(&["locales/en/docs/b.md"]);
        assert!(found[0].contains("対応表に載っていない"), "{found:?}");
        let found = strays(&["locales/en/docs/c.md"]);
        assert!(
            found[0].contains("原文 src/agents_harness/docs/c.md が無い"),
            "{found:?}"
        );
        let found = strays(&["locales/en/docs/a.txt"]);
        assert!(found[0].contains("訳す対象でない"), "{found:?}");
    }

    // An original that must have a translation. The passing examples are one with a translation and one in the table.
    #[test]
    fn missing_translations_are_found() {
        let r = row("docs/b.md", "x", "x", "", "");
        let groups = sections::by_file(std::slice::from_ref(&r));
        let list = |paths: &[&str]| paths.iter().map(ToString::to_string).collect::<Vec<_>>();
        let translated = list(&["locales/en/docs/a.md"]);
        let read = |_: &str| None;
        let missing = |required: &[&str]| {
            let required = list(required);
            let tree = Tree {
                lang: Lang::En,
                read: &read,
                translated: &translated,
                required: &required,
                deliver: &[],
            };
            missing_translations(&tree, &groups)
        };
        assert!(missing(&["docs/a.md", "docs/b.md"]).is_empty());
        let found = missing(&["docs/c.md"]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("docs/c.md: 訳が無い"), "{found:?}");
    }

    // A row's slugs must be the slugs of the headings at the same position.
    #[test]
    fn slug_mismatch_is_found() {
        let r = row("docs/a.md", "x", "y", "", "");
        assert_eq!(slug_mismatch("a", &r, &part("x", ""), &part("y", "")), None);
        let found = slug_mismatch("a", &r, &part("x", ""), &part("z", "")).unwrap();
        assert!(
            found.contains("（x / y）が、同じ位置の見出しの slug（x / z）と違う"),
            "{found}"
        );
    }

    // Staleness: the original that changed after the table is told apart from a translation that differs from the table.
    #[test]
    fn staleness_tells_original_from_translation() {
        let r = row("docs/a.md", "x", "y", "# x\nold", "# y\nold");
        assert_eq!(staleness("a", &r, &part("x", "# x\nold"), &part("y", "# y\nold")), None);
        let found = staleness("a", &r, &part("x", "# x\nnew"), &part("y", "# y\nold")).unwrap();
        assert!(
            found.contains("訳の節 #y が古い（原文の節 #x が対応表の後に変わった"),
            "{found}"
        );
        let found = staleness("a", &r, &part("x", "# x\nold"), &part("y", "# y\nnew")).unwrap();
        assert!(found.contains("訳の節 #y が対応表と違う"), "{found}");
        // An empty slug (the whole file) is named as such.
        let whole = row("a.json", "", "", "o", "t");
        let found = staleness("a", &whole, &part("", "o2"), &part("", "t")).unwrap();
        assert!(
            found.contains("訳のファイル全体が古い（原文のファイル全体が"),
            "{found}"
        );
    }
}
