//! The bundled hook bodies and the table of their string literals (read by doctor T08 →
//! docs/decisions/doctor.md#t08-は同梱した-hook-の本体の文字列リテラルの表を読む).
//!
//! The executable bundles all the `.rs` files under src/hooks/ (including this file). The reason the table is not
//! hand-copied is that a hand-copied table would silently miss added texts. The table is read on the spot for an
//! inspection of the harness repository, and for an inspection of a derived repository it is output by the binary at
//! the location of the pinned version through the hidden subcommand `__hooks literals`.
//!
//! The table also holds, as rows, the bundled translations of the keys of the message markers (`msg!`, `msg_in!`) in
//! the hook bodies (`translations`; →
//! docs/decisions/i18n.md#文面は-msg-の印と英語の訳の表で持ち自己検査が欠けと古さを止める). This is so that T08 can
//! find an old text even if it remains on the translation side. With the binary at the location of an old version that
//! does not output the translation rows, T08 reads only the string literals of the source.
//!
//! How string literals are read is in `crate::i18n::lexer` (`string_literals`).

use std::collections::BTreeSet;

use include_dir::{Dir, DirEntry, include_dir};

use crate::i18n::lexer::string_literals;
use crate::i18n::messages::parse_messages;
use crate::i18n::{Lang, scan};

static HOOKS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/src/hooks");

/// The beginning of the path used when reporting the bundled hook bodies (relative to the root of the harness
/// repository).
pub const HOOKS_DIR: &str = "crates/agents-harness/src/hooks";

/// One string literal or one translation (one line of `__hooks literals`).
#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    /// The path from the root of the harness repository (`crates/agents-harness/src/hooks/<relative>.rs`, or
    /// `src/agents_harness/locales/<language>/<name>.toml` for a translation file).
    pub file: String,
    /// The head line of the literal, or the line of the table heading of the translation key (counted from 1).
    pub line: usize,
    /// The content (a literal is as written in the source, with escapes not resolved; see the description at the top of
    /// the module. A translation is a TOML value).
    pub text: String,
}

/// The bundled `.rs` files (path from the root, content), in path order. Parts that are not UTF-8 become replacement
/// characters (this does not happen because the source built).
pub fn sources() -> Vec<(String, String)> {
    let mut out = Vec::new();
    collect(&HOOKS, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn collect(dir: &'static Dir<'static>, out: &mut Vec<(String, String)>) {
    for entry in dir.entries() {
        match entry {
            DirEntry::Dir(sub) => collect(sub, out),
            DirEntry::File(file) => {
                let rel = file.path().to_string_lossy().replace('\\', "/");
                if rel.ends_with(".rs") {
                    out.push((
                        format!("{HOOKS_DIR}/{rel}"),
                        String::from_utf8_lossy(file.contents()).into_owned(),
                    ));
                }
            }
        }
    }
}

/// The string literals of all the bundled `.rs` files (in order of file, then line; within the same line, in source
/// order).
pub fn table() -> Vec<Literal> {
    sources()
        .into_iter()
        .flat_map(|(file, source)| {
            string_literals(&source).into_iter().map(move |(line, text)| Literal {
                file: file.clone(),
                line,
                text,
            })
        })
        .collect()
}

/// The bundled translations of the keys of the message markers in the bundled hook bodies. For
/// each translation file of a language that has translations, it returns the `text`, `one`, and `other` of the key one
/// per row, in order of file, then line. The content is a TOML value (with escapes resolved), so unlike a source
/// literal, a newline is an actual newline. Translation files that are not bundled or cannot be read are skipped
/// (doctor C33 checks that).
pub fn translations() -> Vec<Literal> {
    let keys: BTreeSet<String> = sources()
        .iter()
        .flat_map(|(file, source)| scan::calls(file, source).0)
        .map(|call| call.key)
        .collect();
    let mut out = Vec::new();
    for path in Lang::TRANSLATED.into_iter().flat_map(Lang::messages_paths) {
        let Some(text) = crate::data::text(&path) else {
            continue;
        };
        let Ok(entries) = parse_messages(text) else {
            continue;
        };
        let file = format!("{}{path}", crate::data::PACKAGE_PREFIX);
        for (key, entry) in entries.iter().filter(|(key, _)| keys.contains(*key)) {
            let header = format!("[{key}]");
            let line = text.lines().position(|row| row.trim() == header).map_or(0, |at| at + 1);
            for value in [&entry.text, &entry.one, &entry.other].into_iter().flatten() {
                out.push(Literal {
                    file: file.clone(),
                    line,
                    text: value.clone(),
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    out
}

/// The table that `__hooks literals` outputs and T08 reads: the string literals (`table`) and the translations
/// (`translations`).
pub fn rows() -> Vec<Literal> {
    let mut out = table();
    out.extend(translations());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_covers_embedded_sources_in_order() {
        let sources = sources();
        assert!(
            sources
                .iter()
                .all(|(file, _)| file.starts_with(HOOKS_DIR) && file.ends_with(".rs"))
        );
        assert!(
            sources
                .iter()
                .any(|(file, _)| file == &format!("{HOOKS_DIR}/literals.rs"))
        );
        assert!(
            sources
                .iter()
                .any(|(file, _)| file == &format!("{HOOKS_DIR}/guard/mod.rs"))
        );
        let table = table();
        let keys: Vec<(&str, usize)> = table.iter().map(|row| (row.file.as_str(), row.line)).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted);
    }

    // Translation rows: only the translations of the keys of the markers in the hook bodies are
    // output, at the heading line of the bundled translation file. Passing example: the translation of a guard text (a
    // hook key) is included at the heading line of its table. Failing example: the translation of a text outside the
    // hooks (a cli text) is not included.
    #[test]
    fn translations_cover_only_hook_keys() {
        let messages = crate::data::text("locales/en/messages.toml").expect("bundled translation");
        let line_of = |key: &str| {
            messages
                .lines()
                .position(|row| row == format!("[{key}]"))
                .map(|at| at + 1)
                .expect("heading")
        };
        let rows = translations();
        let file = "src/agents_harness/locales/en/messages.toml";
        assert!(rows.iter().all(|row| row.file == file), "{rows:?}");
        let has = |key: &str| rows.iter().any(|row| row.line == line_of(key));
        assert!(has("guard.detected_command"), "{rows:?}");
        assert!(
            rows.iter().any(|row| row.line == line_of("guard.detected_command")
                && row.text.starts_with("{reason} Detected command:")),
            "{rows:?}"
        );
        assert!(!has("cli.unknown_command"), "{rows:?}");
        let lines: Vec<usize> = rows.iter().map(|row| row.line).collect();
        let mut sorted = lines.clone();
        sorted.sort_unstable();
        assert_eq!(lines, sorted);
        // rows lists the translations after the table of string literals.
        assert_eq!(super::rows().len(), table().len() + rows.len());
    }
}
