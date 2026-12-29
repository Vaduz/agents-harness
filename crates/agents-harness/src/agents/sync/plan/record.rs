//! The record of what was delivered before (the `delivered` of the version pin file): reading it, the one to write, and
//! whether it differs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::agents::sync::errors;
use crate::i18n::Lang;
use crate::{msg, pin};

/// The list delivered before. None if there is no record (first time). If it cannot be read, the reason for stopping
/// (what to delete cannot be decided).
pub fn read_record(root: &Path) -> Result<Option<Vec<String>>, String> {
    let path = root.join(pin::PATH);
    if !path.is_file() {
        return Ok(None);
    }
    let stop = |why: String| {
        msg!(
            "sync.record_unreadable",
            "{pin_file} を読めない: {why}（削除する対象を決められないので終了する）",
            pin_file = pin::PATH,
            why = why
        )
    };
    let bytes = fs::read(&path).map_err(|err| stop(crate::reasons::os_error(&err, &path)))?;
    let text =
        String::from_utf8(bytes).map_err(|err| stop(crate::reasons::utf8_error(err.as_bytes(), err.utf8_error())))?;
    let table: toml::Table = text
        .parse()
        .map_err(|err: toml::de::Error| stop(crate::reasons::toml_error(&err, &text)))?;
    match table.get(pin::DELIVERED) {
        None => Ok(Some(Vec::new())),
        Some(toml::Value::Array(items)) => Ok(Some(items.iter().map(errors::toml_str).collect())),
        Some(_) => Err(msg!(
            "sync.record_not_array",
            "{pin_file} の {delivered} が配列でない（削除する対象を決められないので終了する）",
            pin_file = pin::PATH,
            delivered = pin::DELIVERED
        )),
    }
}

/// The record to write: every delivered file and symlink, sorted and without duplicates.
pub(super) fn record_of(files: &[(String, String)], links: &BTreeMap<String, String>) -> Vec<String> {
    let record: BTreeSet<String> = files
        .iter()
        .map(|(dest, _)| dest.clone())
        .chain(links.keys().cloned())
        .collect();
    record.into_iter().collect()
}

/// Whether the record on disk differs from the one to write (the order on disk does not matter). No record on disk
/// (first time) is a difference.
pub(super) fn record_differs(previous: Option<&[String]>, record: &[String]) -> bool {
    match previous {
        None => true,
        Some(previous) => {
            let mut sorted = previous.to_vec();
            sorted.sort();
            sorted != record
        }
    }
}

/// Whether the `language` line of the record is absent or its value differs from `language`.
pub(super) fn language_differs(root: &Path, language: Lang) -> bool {
    pin::files::read(root)
        .and_then(|record| pin::files::written_language(&record))
        .as_deref()
        != Some(language.code())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_of_is_sorted_and_without_duplicates() {
        let links: BTreeMap<String, String> =
            [("b".to_string(), "x".to_string()), ("a".to_string(), "y".to_string())].into();
        assert_eq!(
            record_of(
                &[
                    ("c".to_string(), "src/c".to_string()),
                    ("a".to_string(), "src/a".to_string())
                ],
                &links
            ),
            crate::test_support::strings(&["a", "b", "c"])
        );
        assert!(record_of(&[], &BTreeMap::new()).is_empty());
    }

    #[test]
    fn record_differs_ignores_the_order_on_disk_but_not_the_content() {
        let record = crate::test_support::strings(&["a", "b"]);
        assert!(record_differs(None, &record));
        assert!(!record_differs(
            Some(&crate::test_support::strings(&["b", "a"])),
            &record
        ));
        assert!(record_differs(Some(&crate::test_support::strings(&["a"])), &record));
        assert!(!record_differs(Some(&[]), &[]));
    }

    #[test]
    fn language_differs_when_the_line_is_absent_or_other() {
        let dir = crate::tempdir::TempDir::new("plan-language-").expect("temp dir");
        assert!(language_differs(&dir.path, Lang::Ja));
        fs::create_dir_all(dir.path.join(pin::PATH).parent().unwrap()).unwrap();
        fs::write(
            dir.path.join(pin::PATH),
            format!("{} = \"{}\"\n", pin::LANGUAGE, Lang::Ja.code()),
        )
        .unwrap();
        assert!(!language_differs(&dir.path, Lang::Ja));
        assert!(language_differs(&dir.path, Lang::En));
    }
}
