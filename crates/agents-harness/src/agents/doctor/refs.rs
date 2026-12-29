//! The locations an item points at: the features that list it, the function that checks it, and its setup.

use std::borrow::Cow;
use std::path::Path;

use crate::msg;
use crate::pyjson::value::Json as J;

use super::items::item_setup;
use super::row::Row;

/// The feature registry (in the package of the harness repository). It is not delivered to a clone in the package form; there the
/// copy bundled in the executable is read (`registry_text`).
pub const FEATURES_REL: &str = concat!(crate::data::package_dir!(), "/harness-features.toml");
/// The same file as a path inside the package (the path of the bundled copy).
const FEATURES_IN_PACKAGE: &str = "harness-features.toml";

/// The locations of an item.
#[derive(Clone, Debug, Default)]
pub struct Refs {
    /// (feature id, feature name, location in the registry).
    pub overview: Vec<(String, String, String)>,
    pub check: Option<(String, String)>,
    pub setup: Option<String>,
}

impl Refs {
    pub fn to_json(&self) -> J {
        let overview: Vec<J> = self
            .overview
            .iter()
            .map(|(feature, name, at)| {
                let mut item = J::obj();
                item.set("feature", feature.as_str())
                    .set("name", name.as_str())
                    .set("at", at.as_str());
                item
            })
            .collect();
        let check = self.check.as_ref().map_or(J::Null, |(function, at)| {
            let mut item = J::obj();
            item.set("function", function.as_str()).set("at", at.as_str());
            item
        });
        let mut out = J::obj();
        out.set("overview", J::Array(overview))
            .set("check", check)
            .set("setup", J::from(self.setup.clone()));
        out
    }
}

// --- Locations -------------------------------------------------------------------------------

/// The text of the registry that the locations of the items are taken from. In the harness repository it is the file of the
/// clone, which T12 compares with the code of that clone. A derived clone does not have the file, so it is the copy bundled in the
/// executable: the file of the version that the locations name, so its line numbers are theirs. None if the harness repository has
/// no readable file (no fallback there, so that a missing registry is not hidden).
pub fn registry_text(root: &Path, is_harness: bool) -> Option<Cow<'static, str>> {
    if is_harness {
        return std::fs::read_to_string(root.join(FEATURES_REL)).ok().map(Cow::Owned);
    }
    crate::data::text(FEATURES_IN_PACKAGE).map(Cow::Borrowed)
}

/// The features in the registry file of the clone (id, name, and the doctor items they list), and why there are none when it
/// cannot be read.
pub fn feature_registry(root: &Path) -> (Vec<toml::Table>, String) {
    let Ok(text) = std::fs::read_to_string(root.join(FEATURES_REL)) else {
        return (
            Vec::new(),
            msg!("doctor.registry_missing", "{path} が無い", path = FEATURES_REL),
        );
    };
    parse_registry(&text)
}

/// The features in the text of a registry, and why there are none when it cannot be read.
pub fn parse_registry(text: &str) -> (Vec<toml::Table>, String) {
    let data: toml::Table = match toml::from_str(text) {
        Ok(data) => data,
        Err(err) => return (Vec::new(), crate::reasons::toml_error(&err, text)),
    };
    let Some(rows) = data.get("feature").and_then(toml::Value::as_array) else {
        return (Vec::new(), msg!("doctor.registry_no_features", "feature の配列が無い"));
    };
    (
        rows.iter().filter_map(|row| row.as_table().cloned()).collect(),
        String::new(),
    )
}

/// Feature id in the text of a registry → the line number of its `id = "…"`.
pub fn feature_lines(text: &str) -> Vec<(String, usize)> {
    let head = regex::Regex::new(r"^\[\[\s*feature\s*\]\]").expect("regex");
    let id = regex::Regex::new(r#"^\s*id\s*=\s*"([^"]*)""#).expect("regex");
    let mut lines: Vec<(String, usize)> = Vec::new();
    let mut inside = false;
    for (number, line) in text.split('\n').enumerate() {
        if line.starts_with('[') {
            inside = head.is_match(line);
            continue;
        }
        if let Some(found) = id.captures(line).filter(|_| inside) {
            let name = found[1].to_string();
            if !lines.iter().any(|(known, _)| *known == name) {
                lines.push((name, number + 1));
            }
        }
    }
    lines
}

/// Turns the location of the setup into a form that can be opened in this clone (the same function as `{ref:…}` in
/// messages). In the harness repository it gives the path in the package; in a derived clone it gives the path of the
/// delivered file, and if the language of the settings has a translation, it maps the slug to the slug of the
/// translation (→
/// docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める). For things that are not
/// delivered (hooks and the README of tools), it gives the location in the harness repository with the repository name and the version.
fn setup_ref(reference: &str, is_harness: bool) -> String {
    crate::i18n::refs::render(reference, crate::i18n::language::repository(), is_harness)
}

/// The bundled mark ("(bundled in harness)". It appears in evidence; refs are rendered by `setup_ref` without
/// translating it).
pub fn bundled_in() -> String {
    msg!(
        "doctor.bundled_in",
        "（{executable} に同梱）",
        executable = crate::data::EXECUTABLE
    )
}

/// A location in the harness repository (relative to the repository root, `<path>` or `<path>:<line>`) in the form to show in this clone. In the harness repository it is
/// the path as it is. In any other clone the file is not there (the registry and the Rust source are not delivered), so it is written with the repository name and the
/// version (`i18n::refs::upstream`).
fn outside_clone(at: &str, is_harness: bool) -> String {
    if is_harness {
        at.to_string()
    } else {
        crate::i18n::refs::upstream(at)
    }
}

/// The locations of one item.
pub fn references(row: &Row, features: &[toml::Table], lines: &[(String, usize)], is_harness: bool) -> Refs {
    let mut overview = Vec::new();
    for feature in features {
        if crate::strings::toml_strings(feature.get("doctor")).contains(&row.id) {
            let name = feature
                .get("id")
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string();
            let at = lines
                .iter()
                .find(|(known, _)| *known == name)
                .map_or(FEATURES_REL.to_string(), |(_, number)| {
                    format!("{FEATURES_REL}:{number}")
                });
            let title = feature
                .get("name")
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string();
            overview.push((name, title, outside_clone(&at, is_harness)));
        }
    }
    Refs {
        overview,
        check: row.origin.map(|origin| {
            (
                origin.function.to_string(),
                outside_clone(&format!("{}:{}", origin.file, origin.line), is_harness),
            )
        }),
        setup: item_setup(&row.id).map(|setup| setup_ref(setup, is_harness)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::PASS;
    use crate::here;

    fn feature(text: &str) -> toml::Table {
        toml::from_str(text).expect("a feature table")
    }

    // The line of a feature is the line of its `id = "…"` inside a `[[feature]]` table (1-based). An `id` in another table is not a
    // feature, and a feature id written twice keeps the first line.
    #[test]
    fn a_features_line_is_the_line_of_its_id_inside_a_feature_table() {
        let text = "# comment\n[other]\nid = \"not-a-feature\"\n\n[[feature]]\nid = \"guard\"\nname = \"G\"\n\n[[ feature ]]\n  id = \"sync\"\n\n[[feature]]\nid = \"guard\"\n";
        assert_eq!(
            feature_lines(text),
            [("guard".to_string(), 6), ("sync".to_string(), 10)]
        );
    }

    // The registry that is read: the file of the clone in the harness repository, and the bundled copy elsewhere. A pair: a harness
    // repository without the file has none, and a derived clone does not read a file of its own at that path.
    #[test]
    fn a_derived_clone_reads_the_bundled_registry_and_the_harness_repository_its_own_file() {
        let dir = crate::tempdir::TempDir::new("doctor-registry-text").expect("a directory");
        assert_eq!(registry_text(&dir.path, true), None);
        let registry = dir.path.join(FEATURES_REL);
        std::fs::create_dir_all(registry.parent().unwrap()).unwrap();
        std::fs::write(&registry, "of the clone\n").unwrap();
        assert_eq!(registry_text(&dir.path, true).as_deref(), Some("of the clone\n"));
        let bundled = registry_text(&dir.path, false).expect("the bundled registry");
        assert!(!parse_registry(&bundled).0.is_empty());
    }

    // Where an item points: the features that list it under `doctor` (with the line of the feature in the registry), the function that
    // checks it, and its setup. A feature that does not list the item is not there. In a clone that is not the harness repository the
    // locations are written with the repository name and the version, because the registry and the source are not delivered.
    #[test]
    fn an_item_points_at_the_features_that_list_it_and_at_the_function_that_checks_it() {
        let features = [
            feature("id = \"a\"\nname = \"A\"\ndoctor = [\"T05\", \"T06\"]"),
            feature("id = \"b\"\nname = \"B\"\ndoctor = [\"T06\"]"),
            feature("id = \"c\"\ndoctor = [\"T05\"]"),
        ];
        let lines = [("a".to_string(), 12_usize)];
        let row = Row::new("T05", here!("check_t05")).cells(PASS, PASS, PASS);
        let here_refs = references(&row, &features, &lines, true);
        // `c` has no name and no line, so it has an empty name and the registry alone as its location.
        assert_eq!(
            here_refs.overview,
            [
                ("a".to_string(), "A".to_string(), format!("{FEATURES_REL}:12")),
                ("c".to_string(), String::new(), FEATURES_REL.to_string()),
            ]
        );
        let (function, at) = here_refs.check.clone().expect("the checking function");
        assert_eq!(function, "check_t05");
        assert!(at.starts_with(file!()), "{at}");
        // Failing example: an item no feature lists has no overview, and a row with no origin has no function to point at.
        let mut unlisted = Row::new("T99", here!("check_t99")).cells(PASS, PASS, PASS);
        assert!(references(&unlisted, &features, &lines, true).overview.is_empty());
        unlisted.origin = None;
        assert!(references(&unlisted, &features, &lines, true).check.is_none());
        // In a derived clone the locations carry the repository and the version.
        let derived = references(&row, &features, &lines, false);
        let expected = crate::i18n::refs::upstream(&format!("{FEATURES_REL}:12"));
        assert_eq!(derived.overview[0].2, expected);
        assert!(
            derived
                .check
                .expect("function")
                .1
                .contains(&format!("@v{}:", env!("CARGO_PKG_VERSION")))
        );
    }
}
