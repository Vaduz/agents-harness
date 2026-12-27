//! Writing the correspondence table: the rows rebuilt from the current originals and translations, and the writing of the
//! table with its report. The table of the documents that people read (`human`) is written through `pair_rows` and
//! `write_table` here as well.

use std::fs;
use std::path::Path;

use super::{Tree, check, pairing, print_list, shown, sizes};
use crate::data;
use crate::i18n::sections::{self, Part, Section};

/// Rebuilds the table from the current originals and translations, writes it if it changed, and reports. `add` is the
/// file to add. 0 when the table is written (or unchanged) and no mismatch remains, otherwise 1.
pub(super) fn update(base: &Path, tree: &Tree, add: Option<&str>) -> i32 {
    let table = sections::table_path(tree.lang);
    let shown = shown(&table);
    let before = (tree.read)(&table);
    let rows = match sections::parse(before.as_deref().unwrap_or_default(), tree.lang) {
        Ok(rows) => rows,
        Err(why) => {
            eprintln!("{shown} が読めない: {why}");
            return 1;
        }
    };
    write_table(
        &shown,
        before.as_deref(),
        rebuild(tree, &rows, add),
        |rows| sections::render(rows, tree.lang),
        |text| {
            fs::write(base.join(&table), text).map_err(|err| err.to_string())?;
            // If the written time looks earlier than the build, the bundled correspondence table stays stale even after a
            // rebuild (→ docs/decisions/devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める).
            data::stamp_after_build(&base.join(&table));
            Ok(())
        },
        |text| check::problems(tree, text),
    )
}

/// The new rows, and the sections where only the original changed; or why some files could not be paired.
pub(super) type Rebuilt = Result<(Vec<Section>, Vec<String>), Vec<String>>;

/// The end of a rewrite of either table: writes the text that `render` makes of the rows with `write` when it differs from
/// `before`, lists the sections where only the original changed, and reports what `problems` still finds in the written
/// text. Nothing is written when `rebuilt` is a list of problems. 0 when no mismatch remains, otherwise 1.
pub(super) fn write_table(
    table: &str,
    before: Option<&str>,
    rebuilt: Rebuilt,
    render: impl FnOnce(&[Section]) -> String,
    write: impl FnOnce(&str) -> Result<(), String>,
    problems: impl FnOnce(&str) -> Vec<String>,
) -> i32 {
    let (rows, notes) = match rebuilt {
        Ok(found) => found,
        Err(refused) => {
            print_list(&format!("{table} を書かなかった（{} 件）", refused.len()), &refused);
            return 1;
        }
    };
    let text = render(&rows);
    if before == Some(text.as_str()) {
        println!("{table} は変わらない{}", sizes(&rows));
    } else {
        if let Err(why) = write(&text) {
            eprintln!("{table} を書けない: {why}");
            return 1;
        }
        println!("{table} を書いた{}", sizes(&rows));
    }
    if !notes.is_empty() {
        print_list("原文だけが変わった節（訳を直さなくてよいかを確認する）:", &notes);
    }
    let problems = problems(&text);
    if problems.is_empty() {
        return 0;
    }
    print_list(&format!("書いた後も残る食い違い {} 件", problems.len()), &problems);
    1
}

/// Appends the rows of one pair of documents to `out`, one per heading in order, and to `notes` the name of each section
/// whose original changed since `before` (the rows the table held for this file) while its translation did not.
pub(super) fn pair_rows(
    file: &str,
    name: &str,
    before: &[&Section],
    (ja, translated): (&[Part], &[Part]),
    out: &mut Vec<Section>,
    notes: &mut Vec<String>,
) {
    for (index, (original, translation)) in ja.iter().zip(translated).enumerate() {
        let row = Section {
            file: file.to_string(),
            ja: original.slug.clone(),
            translated: translation.slug.clone(),
            ja_hash: sections::hash(&original.body),
            translated_hash: sections::hash(&translation.body),
        };
        if before
            .get(index)
            .is_some_and(|before| before.ja_hash != row.ja_hash && before.translated_hash == row.translated_hash)
        {
            notes.push(format!("{name}#{}", row.ja));
        }
        out.push(row);
    }
}

/// Rebuilds the correspondence table rows from the current originals and translations. `add` is the files to add.
/// Returns (new rows, sections where only the original changed). If there are files whose structure does not match, the
/// sequence of their reasons.
pub(super) fn rebuild(tree: &Tree, rows: &[Section], add: Option<&str>) -> Rebuilt {
    let mut files: Vec<String> = sections::by_file(rows).into_iter().map(|(file, _)| file).collect();
    if let Some(add) = add
        && !files.iter().any(|file| file == add)
    {
        files.push(add.to_string());
    }
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let mut problems = Vec::new();
    for file in &files {
        let (ja, other) = match pairing::paired(tree, file) {
            Ok(found) => found,
            Err(why) => {
                problems.push(why);
                continue;
            }
        };
        let old: Vec<&Section> = rows.iter().filter(|row| row.file == *file).collect();
        pair_rows(file, &shown(file), &old, (&ja, &other), &mut out, &mut notes);
    }
    if problems.is_empty() {
        Ok((out, notes))
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::{BOTH, base, run_rows, with};
    use super::*;
    use crate::i18n::Lang;

    // A rewrite lists the sections where only the original changed. If the structure does not match, nothing is
    // written.
    #[test]
    fn rebuild_notes_and_refusals() {
        let rows = run_rows(&base(), BOTH);
        let rebuilt = |files: &std::collections::BTreeMap<String, String>| {
            let read = |rel: &str| files.get(rel).cloned();
            let tree = Tree {
                lang: Lang::En,
                read: &read,
                translated: &[],
                required: &[],
                deliver: &[],
            };
            rebuild(&tree, &rows, None)
        };
        let changed = with(base(), "docs/hooks.md", "# x\n\n本文を直した。\n");
        let (_, notes) = rebuilt(&changed).unwrap();
        assert_eq!(notes, ["src/agents_harness/docs/hooks.md#x"]);
        let both = with(changed.clone(), "locales/en/docs/hooks.md", "# x en\n\nBody fixed.\n");
        let (_, notes) = rebuilt(&both).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let shifted = with(base(), "locales/en/docs/hooks.md", "## x en\n");
        let refused = rebuilt(&shifted).unwrap_err();
        assert!(refused[0].contains("見出しの並びと階層"), "{refused:?}");
    }
}
