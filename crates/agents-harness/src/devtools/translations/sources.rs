//! Where the files that must have a translation, and the translations, are found: the translation location, the
//! delivery list of the working tree, and the template's seeds.

use std::fs;
use std::path::Path;

use super::{has_japanese, shown};
use crate::delivery::{self, template_ledger};
use crate::i18n::Lang;
use crate::i18n::sections;

/// In the translation location, the translations of the output messages and of the names of the features, and the
/// correspondence table (not translations of delivered files; directly under the location).
const LOCALE_OWN: &[&str] = &[
    "messages.toml",
    "help.toml",
    crate::i18n::features::FILE,
    "sections.toml",
];

/// Files (paths inside the package) under the location `dir` (a path inside the package). Names for which `skip` is
/// true are skipped without descending.
fn walk(base: &Path, dir: &str, skip: &dyn Fn(&str, &str) -> bool, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(base.join(dir)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if skip(dir, &name) {
            continue;
        }
        let rel = format!("{dir}/{name}");
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(base, &rel, skip, out);
        } else {
            out.push(rel);
        }
    }
}

/// Translations in the translation location (paths inside the package, in path order). `LOCALE_OWN` directly under the
/// location is excluded.
pub(super) fn translated_files(base: &Path, lang: Lang) -> Vec<String> {
    let place = format!("locales/{}", lang.code());
    let mut out = Vec::new();
    walk(
        base,
        &place,
        &|dir, name| dir == place && LOCALE_OWN.contains(&name),
        &mut out,
    );
    out.sort();
    out
}

/// The delivery list of the working tree (`src/agents_harness/harness-delivery.toml`), read once. Both things the translations need from it
/// come from its (from, to) pairs: the sources (`from`) of what is delivered, which decide the files that must have a
/// translation, and the pairs themselves, which resolve the seeds' links. The list is read in one way
/// (`delivery::list::parse_ledger`, the same as sync and doctor), so a list that cannot be read as a whole is reported as
/// broken instead of being read as less than it is.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Delivery {
    /// Whether the list exists. A clone with no list (the provisional clone of the decision table) requires no translation.
    listed: bool,
    /// The list's (from, to). A `from` that is a location ends in `/`.
    pub pairs: Vec<(String, String)>,
}

impl Delivery {
    /// Reads the list in the working tree. Empty when there is none. The reason when the list is broken.
    pub fn read(base: &Path) -> Result<Delivery, String> {
        match fs::read_to_string(base.join(delivery::list::LEDGER)) {
            Ok(text) => Delivery::parse(&text),
            Err(_) => Ok(Delivery::default()),
        }
    }

    /// Reads the text of the list. The reason when it is not valid TOML, when an item lacks a field, or when it delivers
    /// nothing (this command runs only in the harness repository, whose list always delivers something, so an empty
    /// list only makes every link of the seeds look mismatched).
    pub fn parse(text: &str) -> Result<Delivery, String> {
        let broken = |why: String| format!("{} が読めない: {why}", shown(delivery::list::LEDGER));
        // `parse_ledger` reports a TOML error with only its message, so the position (line and column) is taken from here.
        text.parse::<toml::Table>()
            .map_err(|err| broken(crate::reasons::toml_error(&err, text)))?;
        // Past the TOML check, `parse_ledger` fails only on a missing field, and says which one (`'to'`).
        let ledger = delivery::list::parse_ledger(text)
            .map_err(|field| broken(format!("[[deliver]] などの項目にフィールド {field} が無い")))?;
        if ledger.deliver.is_empty() {
            return Err(broken("配布するもの（[[deliver]]）が 1 つも無い".to_string()));
        }
        Ok(Delivery {
            listed: true,
            pairs: ledger.deliver,
        })
    }
}

/// Files that must have a translation (paths inside the package, in path order). All `.md` files
/// in the working tree's delivery list, those of `sections::DATA_FILES` that are delivered, and template seeds whose
/// original contains Japanese. In a location delivered as a whole clone, the names excluded are the same as at delivery
/// (`delivery::skipped`). Empty for a clone with no delivery list (the provisional clone of the decision table).
pub(super) fn required_files(base: &Path, delivery: &Delivery) -> Vec<String> {
    if !delivery.listed {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (from, _) in &delivery.pairs {
        if from.ends_with('/') {
            walk(
                base,
                from.trim_end_matches('/'),
                &|_, name| delivery::skipped(name),
                &mut out,
            );
        } else {
            out.push(from.clone());
        }
    }
    out.retain(|rel| rel.ends_with(".md") || sections::DATA_FILES.contains(&rel.as_str()));
    // Of the template seeds, those whose original contains Japanese (for a seed that does not
    // contain Japanese, the original can be applied to the clone of every language).
    let mut seeds = Vec::new();
    walk(base, template_ledger::DIR, &|_, _| false, &mut seeds);
    out.extend(seeds.into_iter().filter(|rel| {
        sections::is_seed(rel) && fs::read_to_string(base.join(rel)).is_ok_and(|text| has_japanese(&text))
    }));
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivery_list_that_cannot_be_read_as_a_whole_is_reported() {
        // A list that is valid TOML but lacks a field, or delivers nothing, is broken. It must not be read as less than
        // it is, which made every link of the seeds look mismatched.
        for (text, why) in [
            ("[[deliver]]\nfrom = \"docs/\"\n", "'to'"),
            ("[[deliver]]\nto = \"docs/\"\n", "'from'"),
            (
                "[[deliver]]\nfrom = \"a/\"\nto = \"b/\"\n\n[[deliver]]\nfrom = \"docs/\"\n",
                "'to'",
            ),
            ("", "1 つも無い"),
            ("# 注釈だけ\n", "1 つも無い"),
            ("executable = [\"x\"]\n", "1 つも無い"),
            ("deliver = \"x\"\n", "1 つも無い"),
            ("[[deliver]\nfrom = \"docs/\"\n", "TOML の書き方が合わない（"),
        ] {
            let err = Delivery::parse(text).expect_err(text);
            assert!(
                err.starts_with("src/agents_harness/harness-delivery.toml が読めない: ") && err.contains(why),
                "{text:?}: {err}"
            );
        }
    }

    #[test]
    fn delivery_list_with_items_is_read_in_its_order() {
        let text = "executable = [\"x\"]\n\n[[deliver]]\nfrom = \"docs/\"\nto = \".agents/harness/docs/\"\n\n\
                    [[deliver]]\nfrom = \"bin/bootstrap\"\nto = \".agents/harness/bin/bootstrap\"\n";
        let found = Delivery::parse(text).unwrap();
        assert!(found.listed);
        assert_eq!(
            found.pairs,
            [
                ("docs/".to_string(), ".agents/harness/docs/".to_string()),
                ("bin/bootstrap".to_string(), ".agents/harness/bin/bootstrap".to_string()),
            ]
        );
    }

    #[test]
    fn seeds_with_japanese_require_translations() {
        // A seed whose original contains Japanese must have a translation. A seed that does not
        // contain Japanese (LICENSE and the like) is not required.
        let scratch = crate::tempdir::TempDir::new("agents-harness-translations-").unwrap();
        let base = scratch.path.clone();
        for (rel, body) in [
            (
                "harness-delivery.toml",
                "[[deliver]]\nfrom = \"docs/\"\nto = \".agents/harness/docs/\"\n",
            ),
            ("docs/a.md", "# 頭\n"),
            ("template/README.md.seed", "# 説明\n"),
            ("template/LICENSE.seed", "Apache License\n"),
            ("template/.config/x.toml.seed", "# 注釈\nx = 1\n"),
            ("template/notes.txt", "印の無いファイル\n"),
        ] {
            let path = base.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
        let delivery = Delivery::read(&base).unwrap();
        assert_eq!(
            required_files(&base, &delivery),
            ["docs/a.md", "template/.config/x.toml.seed", "template/README.md.seed"]
        );
    }
}
