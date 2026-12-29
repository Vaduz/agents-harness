//! The lines of a settings file against the keys of the defaults: which key has no line, and which table key has no
//! heading (→ src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる).
//!
//! T09 of doctor reads the settings of a clone through here, and the unit test of this file reads the template seeds
//! through here, so that the two cannot give different answers.
//!
//! A key has a line when its own table has one: `rust.file_lines` of `[size]` needs `file_lines` in `[size.rust]`, and
//! the `file_lines` of `[size]` does not stand for it.

use std::collections::BTreeSet;

use super::defaults::{Defaults, find};
use super::paths::paths_for;
use super::value::Value;

/// The keys that the template seeds leave out on purpose, as (`section.key`, the reason). The unit test below fails
/// for an entry that is no longer needed: a key that every seed has a line for, or that the defaults do not have.
pub const LEFT_OUT: &[(&str, &str)] = &[];

/// Table name → the `key = value` rows of its commented lines, in the order the tables appear.
pub type Rows = Vec<(String, Vec<String>)>;

/// Table name → the names of the keys written (not commented).
pub type Written = Vec<(String, BTreeSet<String>)>;

/// The keys that have no line, and the table keys that have no heading, as `section.key`.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Gaps {
    pub lines: Vec<String>,
    pub tables: Vec<String>,
}

/// Keys that the user uncommented and wrote.
pub fn written_keys(text: &str) -> Written {
    let head = regex::Regex::new(r"^\[([A-Za-z_][\w.]*)\]\s*$").expect("regex");
    let key = regex::Regex::new(r"^([A-Za-z_][\w-]*)\s*=").expect("regex");
    let mut out: Written = Vec::new();
    let mut table = String::new();
    for line in text.split('\n') {
        let stripped = line.trim();
        if let Some(found) = head.captures(stripped) {
            table = found[1].to_string();
            if !out.iter().any(|(name, _)| *name == table) {
                out.push((table.clone(), BTreeSet::default()));
            }
            continue;
        }
        if stripped.starts_with('#') || table.is_empty() {
            continue;
        }
        if let Some(found) = key.captures(stripped)
            && let Some(slot) = out.iter_mut().find(|(name, _)| *name == table)
        {
            slot.1.insert(found[1].to_string());
        }
    }
    out
}

/// Picks up `key = value` for each table from commented-out lines (only those that can be read as TOML on one line).
pub fn commented_tables(text: &str) -> Rows {
    let commented_head = regex::Regex::new(r"^#\s*\[([A-Za-z_][\w.]*)\]\s*$").expect("regex");
    let commented_key = regex::Regex::new(r"^#\s*([A-Za-z_][\w-]*\s*=\s*.+?)\s*$").expect("regex");
    let written_head = regex::Regex::new(r"^\[([A-Za-z_][\w.]*)\]\s*$").expect("regex");
    let mut tables: Rows = Vec::new();
    let mut table = String::new();
    let open = |name: &str, tables: &mut Rows| {
        if !tables.iter().any(|(known, _)| known == name) {
            tables.push((name.to_string(), Vec::new()));
        }
    };
    for line in text.split('\n') {
        let stripped = line.trim();
        if let Some(found) = commented_head
            .captures(stripped)
            .or_else(|| written_head.captures(stripped))
        {
            table = found[1].to_string();
            open(&table, &mut tables);
            continue;
        }
        let Some(found) = commented_key.captures(stripped) else {
            continue;
        };
        if table.is_empty() {
            continue;
        }
        let row = found[1].to_string();
        if toml::from_str::<toml::Table>(&row).is_err() {
            continue;
        }
        if let Some(slot) = tables.iter_mut().find(|(known, _)| *known == table) {
            slot.1.push(row);
        }
    }
    tables
}

/// The key name of a `key = value` row.
fn key_of(row: &str) -> &str {
    row.split_once('=').map_or(row, |(key, _)| key).trim()
}

/// Whether the table has a line for the key, commented or written.
fn has_line(table: &str, key: &str, tables: &Rows, written: &Written) -> bool {
    let commented = tables
        .iter()
        .any(|(name, rows)| name == table && rows.iter().any(|row| key_of(row) == key));
    commented || written.iter().any(|(name, keys)| name == table && keys.contains(key))
}

/// The gaps of one file against `sections`, leaving out the keys of `left_out`.
pub fn gaps(sections: &[(&str, Defaults)], tables: &Rows, written: &Written, left_out: &[(&str, &str)]) -> Gaps {
    let mut gaps = Gaps::default();
    for (section, defaults) in sections {
        for (path, name) in paths_for(section, defaults) {
            let full = format!("{section}.{path}");
            let (table, key) = full.rsplit_once('.').expect("a section and a key");
            if left_out.iter().any(|(left, _)| *left == full) || has_line(table, key, tables, written) {
                continue;
            }
            // A table key, whose keys the user names, has a heading in place of a line.
            if matches!(find(defaults, &name), Some(Value::Table(_))) {
                let headed =
                    tables.iter().any(|(known, _)| *known == full) || written.iter().any(|(known, _)| *known == full);
                if !headed {
                    gaps.tables.push(full);
                }
            } else {
                gaps.lines.push(full);
            }
        }
    }
    gaps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults::section_defaults;

    const SEEDS: &[(&str, &str)] = &[
        (
            "ja",
            include_str!("../../../../src/agents_harness/template/.config/agent-harness.toml.seed"),
        ),
        (
            "en",
            include_str!("../../../../src/agents_harness/locales/en/template/.config/agent-harness.toml.seed"),
        ),
    ];

    fn gaps_of(text: &str, left_out: &[(&str, &str)]) -> Gaps {
        gaps(
            &section_defaults(),
            &commented_tables(text),
            &written_keys(text),
            left_out,
        )
    }

    /// The entries of `left_out` that no text needs.
    fn unneeded<'a>(left_out: &[(&'a str, &str)], texts: &[&str]) -> Vec<&'a str> {
        let found: Vec<Gaps> = texts.iter().map(|text| gaps_of(text, &[])).collect();
        left_out
            .iter()
            .map(|(key, _)| *key)
            .filter(|key| {
                !found
                    .iter()
                    .any(|gaps| gaps.lines.iter().chain(&gaps.tables).any(|gap| gap == key))
            })
            .collect()
    }

    /// The text without the line of `key` under the heading of `table`.
    fn without(text: &str, table: &str, key: &str) -> String {
        let mut inside = false;
        let mut removed = 0;
        let kept: Vec<&str> = text
            .split('\n')
            .filter(|line| {
                let bare = line.trim_start_matches(['#', ' ']);
                if bare.starts_with('[') && bare.trim_end().ends_with(']') {
                    inside = bare.trim_end() == format!("[{table}]");
                }
                let hit = inside && bare.starts_with(&format!("{key} = "));
                removed += usize::from(hit);
                !hit
            })
            .collect();
        assert_eq!(removed, 1, "one line of [{table}] {key}");
        kept.join("\n")
    }

    // Every key of the defaults has a line in the template seed of each language, so that a new key cannot be left out.
    #[test]
    fn the_template_seeds_have_a_line_for_every_key() {
        for (lang, seed) in SEEDS {
            assert_eq!(
                gaps_of(seed, LEFT_OUT),
                Gaps::default(),
                "keys of config/defaults.rs with no line in the {lang} seed .config/agent-harness.toml.seed: add \
                 the commented line, or add the key and the reason to LEFT_OUT"
            );
        }
    }

    // Failing examples of the test above: a line taken out of a seed is named. A nested key is not covered by the key
    // of the same name in another table.
    #[test]
    fn a_line_taken_out_of_a_seed_is_named() {
        for (_, seed) in SEEDS {
            for (table, key) in [("language", "message"), ("size.rust", "file_lines")] {
                let found = gaps_of(&without(seed, table, key), LEFT_OUT);
                assert_eq!(found.lines, [format!("{table}.{key}")]);
            }
        }
    }

    // A table key needs its heading (failing example), and a written line or heading counts like a commented one
    // (passing examples).
    #[test]
    fn a_table_key_needs_its_heading_and_written_lines_count() {
        let sections: Vec<(&str, Defaults)> = vec![(
            "docs",
            vec![
                ("ENABLED", Value::Bool(true)),
                ("PATH_PLACEHOLDERS", Value::Table(Vec::new())),
            ],
        )];
        let of = |text: &str| gaps(&sections, &commented_tables(text), &written_keys(text), &[]);
        let none = of("# [docs]\n");
        assert_eq!(
            (none.lines, none.tables),
            (
                vec!["docs.enabled".to_string()],
                vec!["docs.path_placeholders".to_string()]
            )
        );
        assert_eq!(
            of("# [docs]\n# enabled = true\n# [docs.path_placeholders]\n"),
            Gaps::default()
        );
        assert_eq!(
            of("[docs]\nenabled = false\n[docs.path_placeholders]\n"),
            Gaps::default()
        );
    }

    // An entry of LEFT_OUT that is no longer needed is found: the key has a line, or the defaults do not have it.
    #[test]
    fn left_out_holds_only_keys_that_a_seed_lacks() {
        let seeds: Vec<&str> = SEEDS.iter().map(|(_, seed)| *seed).collect();
        assert_eq!(
            unneeded(LEFT_OUT, &seeds),
            Vec::<&str>::new(),
            "remove these from LEFT_OUT"
        );
        let lacking = without(seeds[0], "language", "message");
        let entries = [
            ("language.message", "a seed lacks it"),
            ("language.github", "every seed has it"),
            ("language.gone", "no such key"),
        ];
        assert_eq!(unneeded(&entries, &[&lacking]), ["language.github", "language.gone"]);
        assert_eq!(gaps_of(&lacking, &entries).lines, Vec::<String>::new());
    }

    // Commented prose is not picked up, and a key name is what stands before the equal sign.
    #[test]
    fn commented_tables_skip_prose() {
        let text = "# [docs]\n# index = \"AGENTS.md\"\n# docs_only = true は「文書だけの変更でも回す」。\n[git]\n# enabled = true\n";
        assert_eq!(
            commented_tables(text),
            [
                ("docs".to_string(), vec!["index = \"AGENTS.md\"".to_string()]),
                ("git".to_string(), vec!["enabled = true".to_string()])
            ]
        );
        let written = written_keys("[docs]\nindex = \"README.md\"\n# roots = []\n");
        assert_eq!(written.len(), 1);
        assert!(written[0].1.contains("index"));
        assert_eq!(
            (key_of("enabled = true"), key_of("roots=[]"), key_of("bare")),
            ("enabled", "roots", "bare")
        );
    }
}
