//! The pair of an original and its translation: the sections of both, and what must be the same outside the part that is
//! translated.

use super::{Tree, has_japanese, shown};
use crate::i18n::Lang;
use crate::i18n::sections;

/// Makes the sequence of heading depths readable (e.g. `1・1・2`).
pub(super) fn levels(parts: &[sections::Part]) -> String {
    parts
        .iter()
        .map(|part| part.level.to_string())
        .collect::<Vec<_>>()
        .join("・")
}

/// Whether the JSON original and translation are the same, excluding the top-level `_comment`. If they differ, the
/// reason.
fn same_outside_comment(original: &str, translation: &str) -> Result<(), String> {
    let strip = |text: &str, which: &str| -> Result<serde_json::Value, String> {
        let mut value: serde_json::Value =
            serde_json::from_str(text).map_err(|err| format!("{which}が JSON として読めない（{err}）"))?;
        if let Some(object) = value.as_object_mut() {
            object.remove("_comment");
        }
        Ok(value)
    };
    if strip(original, "原文")? == strip(translation, "訳")? {
        Ok(())
    } else {
        Err("訳の _comment の外の中身が原文と違う（scripts と devDependencies は言語で変えない）".to_string())
    }
}

/// The `repository` line of `[language]` in the settings (a seed's settings carry that language's value).
fn is_language_line(line: &str) -> bool {
    Lang::ALL
        .iter()
        .any(|lang| line.trim() == format!("repository = \"{}\"", lang.code()))
}

/// Whether the original and translation of a non-Markdown seed, or of a file of `CODE_FILES`, are the same outside comments.
/// Excluding comment lines (a line whose first non-whitespace is `#`, `//`, `/*`, or `*`; a shebang on the first line is
/// code) and blank lines, the number
/// of lines is the same, and a line of the original that does not contain Japanese is also the same in the translation.
/// For a line containing Japanese, the part before the first Japanese character up to the last delimiter (`"`, `'`,
/// `=`, `:`, `#`) (the key or command part) is also the same in the translation. The exception is the `repository` line
/// of `[language]` (it carries that language's value). If they differ, the reason.
pub(super) fn same_code_lines(original: &str, translation: &str) -> Result<(), String> {
    let code = |text: &str| -> Vec<String> {
        text.lines()
            .enumerate()
            .filter(|(at, line)| {
                let trimmed = line.trim_start();
                (*at == 0 && line.starts_with("#!"))
                    || !trimmed.is_empty() && !["#", "//", "/*", "*"].iter().any(|mark| trimmed.starts_with(mark))
            })
            .map(|(_, line)| line.to_string())
            .collect()
    };
    let (ja, other) = (code(original), code(translation));
    if ja.len() != other.len() {
        return Err(format!(
            "コメントの外の行の数が原文（{}）と訳（{}）で違う（訳すのはコメントと、日本語を含む行だけ）",
            ja.len(),
            other.len()
        ));
    }
    for (line, translated) in ja.iter().zip(&other) {
        let head = line
            .char_indices()
            .find(|(_, ch)| has_japanese(&ch.to_string()))
            .map(|(at, _)| {
                let before = &line[..at];
                before
                    .rfind(['"', '\'', '=', ':', '#'])
                    .map_or("", |cut| &before[..=cut])
            });
        let same = match head {
            Some(head) => translated.starts_with(head),
            None => line == translated,
        };
        if same || (is_language_line(line) && is_language_line(translated)) {
            continue;
        }
        return Err(format!(
            "コメントの外の行が原文と違う（原文 {line:?}・訳 {translated:?}。訳すのはコメントと、日本語を含む行の値の部分だけ）"
        ));
    }
    Ok(())
}

/// The sections of the original and the translation (if the sequence or hierarchy of headings differs, the reason). For
/// non-`.md`, the whole file is one section, and for JSON it also checks that everything outside `_comment` is the same
/// as the original. For a non-Markdown seed and a file of `CODE_FILES`, it checks that the lines outside comments are the same as the
/// original.
pub(super) fn paired(tree: &Tree, file: &str) -> Result<(Vec<sections::Part>, Vec<sections::Part>), String> {
    let target = sections::translated_path(tree.lang, file);
    let original = (tree.read)(file).ok_or_else(|| format!("{}: 原文が無い", shown(file)))?;
    let translation = (tree.read)(&target).ok_or_else(|| format!("{}: 訳 {} が無い", shown(file), shown(&target)))?;
    if file.ends_with(".json") {
        same_outside_comment(&original, &translation).map_err(|why| format!("{}: {why}", shown(file)))?;
    }
    if (sections::is_seed(file) && !sections::is_markdown(file)) || sections::CODE_FILES.contains(&file) {
        same_code_lines(&original, &translation).map_err(|why| format!("{}: {why}", shown(file)))?;
    }
    let (ja, other) = (
        sections::parts_of(file, &original),
        sections::parts_of(file, &translation),
    );
    if levels(&ja) != levels(&other) {
        return Err(format!(
            "{}: 見出しの並びと階層が原文と訳で違う（原文 {}・訳 {}）",
            shown(file),
            levels(&ja),
            levels(&other)
        ));
    }
    Ok((ja, other))
}
