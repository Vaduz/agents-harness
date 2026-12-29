//! The bundled template (the ledger and the contents of the seeds →
//! docs/adr/0003-bundle-template-seeds-in-harness.md#決定).
//!
//! It reads only what is bundled in the running executable (`data`). The ledger of the target clone (what
//! `delivery::seed` reads) is not used, because a derived repository does not have it. The decision (`plan`) receives
//! the ledger and the contents as arguments, so the decision table can be run with a provisional ledger and provisional
//! seeds.
//!
//! A seed that has a translation in the language to apply (`[language] repository` in the settings) gets the
//! translation, and a seed without one gets the original (the same rule as the delivery in `delivery::list::content`). The
//! columns of versions follow the same rule: a path that gets the translation looks up the column of the translation's
//! language, and the others look up the column of the original.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::project_name;

use crate::data;
use crate::delivery::template_ledger;
use crate::delivery::template_ledger::ledger::{Ledger, Unit};
use crate::i18n::Lang;
use crate::{msg, pin};

/// The template to apply.
pub struct Source {
    /// The ledger (units, and for each language the blob names of the past versions of each path).
    pub ledger: Ledger,
    /// Path in the derived repository → content of the current version to apply (the translation if there is one for
    /// `lang`, otherwise the original).
    pub files: BTreeMap<String, Vec<u8>>,
    /// The version of the template (the version of the executable that bundles it; in tag form).
    pub version: String,
    /// The language to apply.
    pub lang: Lang,
    /// The paths among `files` that get the translation of `lang`.
    pub translated: BTreeSet<String>,
}

impl Source {
    /// The bundle of the running executable, in the form that is applied in `lang`. Err (the build is broken) if the
    /// ledger is missing, unreadable, or inconsistent with the bundle.
    pub fn bundled(lang: Lang) -> Result<Source, String> {
        let text = data::text(template_ledger::ledger::LEDGER).ok_or_else(|| {
            msg!(
                "template.no_ledger",
                "同梱の seed の一覧（{ledger}）が無い",
                ledger = template_ledger::ledger::LEDGER
            )
        })?;
        let ledger = template_ledger::ledger::parse_ledger(text).map_err(|why| {
            msg!(
                "template.ledger_unreadable",
                "同梱の seed の一覧（{ledger}）を読めない: {why}",
                ledger = template_ledger::ledger::LEDGER,
                why = why
            )
        })?;
        // The content to apply (the original with the translation of the language to apply laid over it), and the blob
        // names of the bundle for each language, to check against the ledger.
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut overlay: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut bundled: template_ledger::problems::Bundled = vec![(template_ledger::ORIGINAL, Vec::new())];
        for (path, contents) in data::files() {
            let Some((each, rel)) = template_ledger::stored_lang_path(&path) else {
                continue;
            };
            if each == template_ledger::ORIGINAL {
                files.insert(rel.to_string(), contents.to_vec());
            } else if each == lang {
                overlay.insert(rel.to_string(), contents.to_vec());
            }
            let blob = (rel.to_string(), template_ledger::blob_of(contents));
            match bundled.iter_mut().find(|(known, _)| *known == each) {
                Some((_, list)) => list.push(blob),
                None => bundled.push((each, vec![blob])),
            }
        }
        let problems = template_ledger::problems::problems(&ledger, &bundled);
        if !problems.is_empty() {
            return Err(msg!(
                "template.ledger_mismatch",
                "同梱の seed の一覧と seed の内容が合わない（ビルドが壊れている）: {problems}",
                problems = problems.join(&super::list_separator())
            ));
        }
        // A seed that exists only as a translation is dropped by `problems`, so what is laid over is only the paths
        // that have an original.
        let translated: BTreeSet<String> = overlay.keys().cloned().collect();
        files.extend(overlay);
        Ok(Source {
            ledger,
            files,
            version: running_version(),
            lang,
            translated,
        })
    }

    /// Puts the name of the project of the clone at `root` into the placeholder heading of the files of the units with
    /// `fill_project_name`. Call it once, before planning, wherever a `Source` is made for a clone. If no name is found, the
    /// files stay as they are.
    pub fn fill_project_name(&mut self, root: &Path) {
        let rels: Vec<String> = self
            .ledger
            .units
            .iter()
            .filter(|unit| unit.fill_project_name)
            .flat_map(|unit| self.unit_files(unit))
            .collect();
        if rels.is_empty() {
            return;
        }
        let Some(name) = project_name::project_name(root) else {
            return;
        };
        for rel in rels {
            if let Some(body) = self.files.get_mut(&rel) {
                *body = project_name::filled(body, &name);
            }
        }
    }

    /// The bundled files that a unit has (in the order of the paths in the derived repository).
    pub fn unit_files(&self, unit: &Unit) -> Vec<String> {
        self.files.keys().filter(|rel| unit.covers(rel)).cloned().collect()
    }

    /// The blob names of the past versions of the content to apply at that path (newest first). A path that gets the
    /// translation uses the column of the translation's language, and the others use the column of the original.
    pub fn versions(&self, rel: &str) -> &[String] {
        let lang = if self.translated.contains(rel) {
            self.lang
        } else {
            template_ledger::ORIGINAL
        };
        self.ledger.row(lang, rel).unwrap_or(&[])
    }

    /// Whether `blob` is a past version of that path in any language. Used for "only outdated" in a clone with no record
    /// (so that even in a clone whose language was changed, a file nobody edited is read as only outdated and
    /// overwritten with the current version in the language to apply).
    pub fn any_version(&self, rel: &str, blob: &str) -> bool {
        self.ledger.history.iter().any(|(lang, _)| {
            self.ledger
                .row(*lang, rel)
                .is_some_and(|blobs| blobs.iter().any(|each| each == blob))
        })
    }

    /// If `blob` (the version in the record) is not in the column of versions of the content to apply but is in the
    /// column of another language, that language (a file edited in a clone whose language was changed).
    pub fn other_language(&self, rel: &str, blob: &str) -> Option<Lang> {
        if self.versions(rel).iter().any(|each| each == blob) {
            return None;
        }
        self.ledger.history.iter().map(|(lang, _)| *lang).find(|lang| {
            self.ledger
                .row(*lang, rel)
                .is_some_and(|blobs| blobs.iter().any(|each| each == blob))
        })
    }
}

/// The version of the running executable (in tag form).
pub fn running_version() -> String {
    pin::version::tag_form(env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_template_is_consistent() {
        // Passing example: the bundled ledger and seeds are consistent (the same check as `template-ledger --check`,
        // seen from the executable's side).
        let source = Source::bundled(template_ledger::ORIGINAL).unwrap();
        assert!(!source.ledger.units.is_empty());
        assert!(source.files.contains_key("AGENTS.md"), "{:?}", source.files.keys());
        assert!(source.files.keys().all(|rel| !rel.ends_with(template_ledger::SUFFIX)));
        let covered: usize = source
            .ledger
            .units
            .iter()
            .map(|unit| source.unit_files(unit).len())
            .sum();
        assert_eq!(covered, source.files.len());
        assert!(source.version.starts_with('v'), "{}", source.version);
    }
}
