//! The ledger of the form that bundles the template's seeds, and the derived repository's record (→
//! docs/adr/0003-bundle-template-seeds-in-harness.md#決定).
//!
//! - The bundled location is `template/` inside the package, and each file is placed under the path in the derived
//!   repository with `.seed` added to its name (to keep nested `.gitignore`, `CLAUDE.md`, and `AGENTS.md` from taking
//!   effect in the harness repository, and to exclude them from the document checks and the linters). Adding and
//!   removing the name is held only by `stored_path()` and `derived_path()`. build.rs copies tracked files under their
//!   names as they are, and only the reading side removes it.
//! - The harness-side ledger (harness-template.toml inside the package; placed in the second change) holds the units
//!   (`[[unit]]`) and, for each path, the blob names of past versions (`[history.<language>]`; newest first, with the
//!   head being the current bundled contents). A blob name is always in git's SHA-1 form and is computed from the
//!   contents (`agents::template::blob`). It does not depend on the object format of the derived repository's git.
//! - Translations of seeds (→ docs/decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める) are placed under
//!   `locales/<language>/template/` with the same name as the original (`stored_lang_path`). The units are one set regardless of language, and the history columns are held
//!   per (path, language). The column of the original (ja) holds everything bundled, and the column of a translation's
//!   language holds only the paths that have a translation.
//! - The derived repository's record (the derived repository's .config/agent-harness-template.toml) holds the units
//!   applied, the units declined, and the blob name of each file at the time of applying. Only the parts that read and
//!   write it are placed in `record`, and the path that writes is held by the decision of applying the template
//!   (`agents::template` → docs/decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない).
//!
//! This file holds the rules of the bundled location and the parts that two or more children use. The rest is in the
//! children, one per meaning space: `ledger` (the harness-side ledger and how it is read and rewritten), `problems` (the
//! mismatches between the ledger and the bundle), and `record` (the derived repository's record).

pub mod ledger;
pub mod problems;
pub mod record;
mod retired;

use crate::blob::{ObjectFormat, blob_name};
use crate::i18n::{Lang, sections};
use crate::msg;

/// The bundled location (a path inside the package).
pub const DIR: &str = "template";
/// The marker added to bundled names.
pub const SUFFIX: &str = ".seed";
/// The language of the seeds' original. Translations are placed under `locales/<language>/template/`.
pub const ORIGINAL: Lang = Lang::Ja;

/// Path in the derived repository → bundled name (a path inside the package).
pub fn stored_path(derived: &str) -> String {
    format!("{DIR}/{derived}{SUFFIX}")
}

/// Bundled name (a path inside the package) → path in the derived repository. None if it is outside the location, has
/// no marker, or is empty.
pub fn derived_path(stored: &str) -> Option<&str> {
    stored
        .strip_prefix(DIR)?
        .strip_prefix('/')?
        .strip_suffix(SUFFIX)
        .filter(|rel| !rel.is_empty())
}

/// Bundled name (a path inside the package) → (language, path in the derived repository). The original is under
/// `template/`, and a translation under `locales/<language>/template/`. None if it is neither.
pub fn stored_lang_path(stored: &str) -> Option<(Lang, &str)> {
    if let Some(rel) = derived_path(stored) {
        return Some((ORIGINAL, rel));
    }
    let (lang, rest) = sections::strip_locale(stored)?;
    derived_path(rest).map(|rel| (lang, rel))
}

/// The blob name of the contents (the form used in the ledger and the record. Always SHA-1).
pub fn blob_of(data: &[u8]) -> String {
    blob_name(data, ObjectFormat::Sha1)
}

/// The form of a blob name (40 lowercase hexadecimal digits of SHA-1).
fn is_blob(text: &str) -> bool {
    text.len() == 40
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn string_of(value: &toml::Value, what: &str) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| msg!("template_ledger.not_string", "{what} が文字列でない", what = what))
}

fn strings_of(value: &toml::Value, what: &str) -> Result<Vec<String>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| msg!("template_ledger.not_array", "{what} が配列でない", what = what))?;
    items
        .iter()
        .map(|item| string_of(item, &msg!("template_ledger.element", "{what} の要素", what = what)))
        .collect()
}

/// The separator of lists (in the display language).
fn list_separator() -> String {
    msg!("template_ledger.list_separator", "・")
}

/// Reads text as a TOML table. If it cannot be read, the reason.
fn parse_table(text: &str) -> Result<toml::Table, String> {
    text.parse().map_err(|err: toml::de::Error| {
        msg!(
            "template_ledger.not_toml",
            "TOML として読めない: {why}",
            why = crate::reasons::toml_error(&err, text)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_and_derived_paths_round_trip() {
        for rel in [
            "README.md",
            ".gitignore",
            ".agents/skills/fix-issue/SKILL.md",
            "log/.gitkeep",
            "x.seed",
        ] {
            let stored = stored_path(rel);
            assert!(stored.starts_with("template/") && stored.ends_with(".seed"), "{stored}");
            assert_eq!(derived_path(&stored), Some(rel), "{stored}");
        }
        assert_eq!(stored_path("CLAUDE.md"), "template/CLAUDE.md.seed");
        // Failing examples: outside the location, no marker, empty, and a different location whose name merely starts
        // with the location's name.
        assert_eq!(derived_path("docs/README.md.seed"), None);
        assert_eq!(derived_path("template/README.md"), None);
        assert_eq!(derived_path("template/.seed"), None);
        assert_eq!(derived_path("templates/README.md.seed"), None);
    }

    #[test]
    fn stored_lang_path_reads_originals_and_translations() {
        // Passing examples: the original is under template/, and a translation is under locales/<language>/template/.
        assert_eq!(
            stored_lang_path("template/AGENTS.md.seed"),
            Some((Lang::Ja, "AGENTS.md"))
        );
        assert_eq!(
            stored_lang_path("locales/en/template/.config/tmuxp.yaml.seed"),
            Some((Lang::En, ".config/tmuxp.yaml"))
        );
        // Failing examples: something that is not a seed in the translation location, a location named after the
        // original's language, an unknown language, and a name without the marker.
        for stored in [
            "locales/en/docs/hooks.md",
            "locales/ja/template/AGENTS.md.seed",
            "locales/fr/template/AGENTS.md.seed",
            "locales/en/template/AGENTS.md",
            "locales/en/sections.toml",
        ] {
            assert_eq!(stored_lang_path(stored), None, "{stored}");
        }
    }

    #[test]
    fn blob_of_is_sha1_blob_name() {
        // `printf 'hello\n' | git hash-object --stdin`.
        assert_eq!(blob_of(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
        assert!(is_blob(&blob_of(b"")));
        assert!(!is_blob("CE013625030BA8DBA906F756967F9E9CA394464A"));
        assert!(!is_blob("ce01362"));
    }
}
