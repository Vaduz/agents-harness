//! English names of the features of the registry (→ docs/decisions/i18n.md#出力の文面は-msg-に移し機械が読む値は言語で変えない).
//!
//! The registry holds a Japanese `name` per feature. The names in another language are in `locales/<language>/features.toml`,
//! one table per feature id in the form of the message translations (`source` and `text`). Only the text for people uses them;
//! what a program reads keeps the Japanese name. The test below fails on a feature without a name, on a name whose Japanese
//! original changed, and on a table for an id that the registry does not have.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::Lang;
use super::messages::{Entry, parse_messages};
use crate::data;

/// The name of the file under `locales/<language>/`.
pub const FILE: &str = "features.toml";

/// The bundled names in English (read once). Empty if the file is missing or unreadable.
fn english() -> &'static BTreeMap<String, Entry> {
    static EN: OnceLock<BTreeMap<String, Entry>> = OnceLock::new();
    EN.get_or_init(|| {
        data::text(&format!("locales/{}/{FILE}", Lang::En.code()))
            .and_then(|text| parse_messages(text).ok())
            .unwrap_or_default()
    })
}

/// The name of the feature `id` in `lang`. `ja` is the name in the registry, used for Japanese and when there is no translation.
pub fn name<'a>(lang: Lang, id: &str, ja: &'a str) -> &'a str {
    match lang {
        Lang::Ja => ja,
        Lang::En => english().get(id).and_then(|entry| entry.text.as_deref()).unwrap_or(ja),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::audit::source_hash;

    /// The mismatches between the (id, name) pairs of the registry and the text of a translation file.
    fn problems(features: &[(&str, &str)], translation: &str) -> Vec<String> {
        let entries = match parse_messages(translation) {
            Ok(entries) => entries,
            Err(why) => return vec![why],
        };
        let mut out = Vec::new();
        for (id, ja) in features {
            let current = source_hash(ja);
            match entries.get(*id) {
                None => out.push(format!("{id}: no English name (source = \"{current}\")")),
                Some(entry) if entry.source != current => {
                    out.push(format!(
                        "{id}: the Japanese name changed (source = \"{current}\", name: {ja})"
                    ));
                }
                Some(entry) => {
                    let text = entry.text.as_deref().unwrap_or("");
                    if text.is_empty() || !text.is_ascii() {
                        out.push(format!("{id}: `text` has to be an English name, not {text:?}"));
                    }
                }
            }
        }
        for id in entries.keys() {
            if !features.iter().any(|(known, _)| known == id) {
                out.push(format!("{id}: the registry has no feature of this id"));
            }
        }
        out
    }

    // Passing example: one entry per feature with the hash of the current name. Failing examples: a feature with no entry, a name
    // changed after it was translated, an empty or Japanese `text`, and an entry for an id that the registry does not have.
    #[test]
    fn a_missing_outdated_or_unknown_name_is_reported() {
        let source = source_hash("名前");
        let entry = |id: &str, text: &str| format!("[{id}]\nsource = \"{source}\"\ntext = \"{text}\"\n");
        let features = [("a", "名前")];
        assert!(problems(&features, &entry("a", "Name")).is_empty());
        for (features, translation, why) in [
            (&features, String::new(), "a: no English name"),
            (
                &[("a", "新しい名前")],
                entry("a", "Name"),
                "a: the Japanese name changed",
            ),
            (&features, entry("a", ""), "a: `text` has to be"),
            (&features, entry("a", "名前"), "a: `text` has to be"),
            (
                &features,
                entry("a", "Name") + &entry("b", "Other"),
                "b: the registry has no feature",
            ),
        ] {
            let found = problems(features, &translation);
            assert!(found.len() == 1 && found[0].starts_with(why), "{why}: {found:?}");
        }
    }

    // The files of this repository (read from the working tree, so that a change of the registry alone is seen).
    #[test]
    fn every_feature_of_the_registry_has_a_current_english_name() {
        let package = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(data::PACKAGE_DIR);
        let read = |rel: &str| std::fs::read_to_string(package.join(rel)).expect(rel);
        let registry: toml::Table = read("harness-features.toml").parse().expect("the registry");
        let features: Vec<(&str, &str)> = registry["feature"]
            .as_array()
            .expect("the [[feature]] array")
            .iter()
            .map(|feature| {
                (
                    feature["id"].as_str().expect("id"),
                    feature["name"].as_str().expect("name"),
                )
            })
            .collect();
        let found = problems(&features, &read(&format!("locales/{}/{FILE}", Lang::En.code())));
        assert!(found.is_empty(), "locales/en/{FILE}:\n{}", found.join("\n"));
    }
}
