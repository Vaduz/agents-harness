//! Looking for what the settings write that the harness does not know (T02 of doctor).
//!
//! Unknown keys and gaps in the correspondence table (`paths`) are found, and the state of reading the settings is
//! summarized.

use std::collections::BTreeSet;

use super::coerce::coerce_table;
use super::defaults::{self, Defaults};
use super::load::{config_path, issue_warning, join_warning, problems_warning, section_table, table};
use super::paths::paths_for;
use super::value::Value;

/// The keys of a row of `[[phase.<name>]]`: the same for every phase.
pub const PHASE_KEYS: &[&str] = &["label", "command", "args", "timeout_seconds", "required"];

/// The keys a row of an array of tables (`[[section.name]]`) may have, as `("section.name", keys)`. The walk of `audit` does not look inside an array, so without this a
/// misspelled key inside a row (`restart_pathes`) would pass T02 silently; with it the key is reported as `section.name[N].key` (N counts from 1).
pub const ROW_KEYS: &[(&str, &[&str])] = &[
    (
        "watch.servers",
        &[
            "id",
            "script",
            "label",
            "build",
            "pre_start",
            "detached",
            "restart_paths",
            "ignore_paths",
            "start",
            "stop",
            "probe",
        ],
    ),
    ("watch.after_pull", &["label", "command", "args", "run_on"]),
    ("schedule.items", &["name", "at", "days", "every_hours", "message"]),
    ("phase.worker_add", PHASE_KEYS),
    ("phase.worker_remove", PHASE_KEYS),
    ("phase.task_accept", PHASE_KEYS),
    ("phase.session_start", PHASE_KEYS),
];

/// The keys in the rows of the arrays of tables of `section` (a table as written) that `ROW_KEYS` does not list. A row that is not a table is reported as a whole.
fn unknown_row_keys(section: &str, written: &toml::Table) -> Vec<String> {
    let mut found = Vec::new();
    for (path, known) in ROW_KEYS {
        let Some((owner, name)) = path.split_once('.') else {
            continue;
        };
        if owner != section {
            continue;
        }
        let Some(toml::Value::Array(rows)) = written.get(name) else {
            continue;
        };
        for (index, row) in rows.iter().enumerate() {
            let Some(table) = row.as_table() else {
                found.push(format!("{path}[{}]", index + 1));
                continue;
            };
            for key in table.keys() {
                if !known.contains(&key.as_str()) {
                    found.push(format!("{path}[{}].{key}", index + 1));
                }
            }
        }
    }
    found
}

/// What one section writes: the TOML paths that are keys, the keys that take a free-form table, and the paths that
/// are tables holding keys.
///
/// Keys that were retired and are still accepted when written: (section, keys). They are ignored, not reported as unknown,
/// so that a repository whose settings still hold them does not turn red after an upgrade (→
/// docs/decisions/config.md#取り下げたキーは書いてあっても無視する).
pub const RETIRED_KEYS: &[(&str, &[&str])] = &[
    ("github", &["dependabot", "audit_runner", "audit_level"]),
    ("session", &["role_env"]),
];

struct Known {
    section: String,
    leaves: BTreeSet<String>,
    freeform: BTreeSet<String>,
    branches: BTreeSet<String>,
}

impl Known {
    fn of(section: &str, defaults: &Defaults, mapping: &[(String, String)]) -> Known {
        let leaves: BTreeSet<String> = mapping.iter().map(|(path, _)| path.clone()).collect();
        let freeform = mapping
            .iter()
            .filter(|(_, name)| matches!(defaults::find(defaults, name), Some(Value::Table(_))))
            .map(|(path, _)| path.clone())
            .collect();
        let branches = leaves
            .iter()
            .filter_map(|path| path.rsplit_once('.').map(|(head, _)| head.to_string()))
            .collect();
        Known {
            section: section.to_string(),
            leaves,
            freeform,
            branches,
        }
    }

    /// Adds to `found` the paths in `table` (under `prefix`) that are not known, as `<section>.<path>`.
    ///
    /// Whether `path` (within the section) is a retired key.
    fn retired(&self, path: &str) -> bool {
        RETIRED_KEYS
            .iter()
            .any(|(section, keys)| *section == self.section && keys.contains(&path))
    }

    fn collect_unknown(&self, table: &toml::Table, prefix: &str, found: &mut Vec<String>) {
        for (key, value) in table {
            let path = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            if self.freeform.contains(&path) || self.leaves.contains(&path) || self.retired(&path) {
                continue;
            }
            if let (Some(inner), true) = (value.as_table(), self.branches.contains(&path)) {
                self.collect_unknown(inner, &path, found);
                continue;
            }
            found.push(format!("{}.{path}", self.section));
        }
    }
}

/// The warning of the loader found from the file alone: the state of the file, then the values of the wrong type of every
/// section in `sections`, in the order of `sections`, in the same form as `warning()` (within a section joined by the list
/// separator, between sections by a space). It does not read the state that `warning()` accumulates as sections are read,
/// so the same file gives the same text whichever other readers ran first.
fn warning_of_file(sections: &[(&'static str, Defaults)]) -> String {
    join_warning(issue_warning(), problems_warning(&type_problems(sections, table())))
}

/// The problems of the values of the wrong type that `written` (the whole settings as written) has in the sections of
/// `sections`, one list for each section that has any, in the order of `sections`. The same problems `section::values` adds to `warning()`, found without adding.
fn type_problems(sections: &[(&'static str, Defaults)], written: &toml::Table) -> Vec<Vec<String>> {
    let empty = toml::Table::new();
    sections
        .iter()
        .map(|(section, defaults)| {
            let table = written.get(*section).and_then(toml::Value::as_table).unwrap_or(&empty);
            coerce_table(table, defaults, section).1
        })
        .filter(|problems| !problems.is_empty())
        .collect()
}

/// Looks for unknown keys and gaps in the correspondence table, and summarizes the state of reading the settings (used
/// by T02 of doctor).
pub fn audit(sections: &[(&'static str, Defaults)]) -> serde_json::Value {
    let mut unknown = Vec::new();
    let mut unmapped = Vec::new();
    for (section, defaults) in sections {
        let mapping = paths_for(section, defaults);
        let mapped: BTreeSet<&str> = mapping.iter().map(|(_, name)| name.as_str()).collect();
        let mut missing: Vec<&str> = defaults
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| !mapped.contains(name))
            .collect();
        missing.sort_unstable();
        unmapped.extend(missing.iter().map(|name| format!("{section}.{name}")));
        let Some(written) = section_table(section) else {
            continue;
        };
        Known::of(section, defaults, &mapping).collect_unknown(written, "", &mut unknown);
        unknown.extend(unknown_row_keys(section, written));
    }
    unknown.sort();
    unmapped.sort();
    let mut sections_written: Vec<String> = table()
        .iter()
        .filter(|(_, value)| value.is_table())
        .map(|(key, _)| key.clone())
        .collect();
    sections_written.sort();
    serde_json::json!({
        "path": config_path().display().to_string(),
        "exists": config_path().exists(),
        "warning": warning_of_file(sections),
        "unknown": unknown,
        "unmapped": unmapped,
        "sections": sections_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(text: &str) -> toml::Table {
        text.parse().expect("TOML")
    }

    #[test]
    fn the_wrong_types_are_found_from_the_file_alone_in_the_order_of_the_sections() {
        // Passing example: values of the right type give no problem. Failing examples: a wrong type in 4 sections is reported
        // for all 4, in the order of `sections` (not the order written), and asking again gives the same list.
        let sections = defaults::section_defaults();
        let good = written("[guard]\nname = \"x\"\n[docs]\nenabled = true\n");
        assert!(type_problems(&sections, &good).is_empty());
        assert!(type_problems(&sections, &toml::Table::new()).is_empty());
        let bad = written(
            "[docs]\nenabled = 3\n[linters]\nskip = 7\n[guard]\nname = 5\n[coverage]\nenabled = \"yes\"\n[watch]\nlog_lines = \"x\"\n",
        );
        let found = type_problems(&sections, &bad);
        let keys: Vec<&str> = found
            .iter()
            .flatten()
            .map(|problem| {
                ["guard.name", "linters.skip", "coverage.enabled", "docs.enabled"]
                    .into_iter()
                    .find(|key| problem.contains(key))
                    .expect("a known key")
            })
            .collect();
        assert_eq!(keys, ["guard.name", "linters.skip", "coverage.enabled", "docs.enabled"]);
        assert_eq!(found, type_problems(&sections, &bad));
    }

    #[test]
    fn the_text_of_the_problems_joins_within_a_section_and_by_a_space_between_sections() {
        // Passing example: no problem gives an empty text. Failing example: a problem given twice is named once, in the order
        // first given, also across sections; the sections are separated by a space and the problems of a section by the list
        // separator (the same form as `warning()`).
        assert_eq!(problems_warning(&[]), "");
        let list = |items: &[&str]| items.iter().map(ToString::to_string).collect::<Vec<_>>();
        let text = problems_warning(&[list(&["b", "a", "b"]), list(&["a", "c"]), list(&["d", "e"])]);
        let separator = crate::msg!("config.list_separator", "・");
        assert_eq!(text, format!("b{separator}a c d{separator}e"));
    }

    #[test]
    fn a_retired_session_key_is_ignored_and_a_misspelled_one_next_to_it_is_unknown() {
        // Passing example: `role_env` was removed from `[session]` (the role is always read from `AGENT_ROLE`), and a repository that still writes it is not told it is
        // unknown. Failing examples: a misspelling of a live key next to it, and the same word in a section that never had it.
        let known_in = |section: &str, text: &str| {
            let defaults = defaults::defaults(section);
            let mapping = paths_for(section, &defaults);
            let mut found = Vec::new();
            Known::of(section, &defaults, &mapping).collect_unknown(&written(text), "", &mut found);
            found
        };
        assert!(known_in("session", "role_env = \"MY_ROLE\"\nrole_format = \"{root}\"\n").is_empty());
        assert_eq!(
            known_in("session", "role_env = \"MY_ROLE\"\nrole_formt = \"{root}\"\n"),
            ["session.role_formt"]
        );
        assert_eq!(known_in("docs", "role_env = \"MY_ROLE\"\n"), ["docs.role_env"]);
    }

    #[test]
    fn a_misspelled_key_in_a_row_of_an_array_of_tables_is_unknown_and_the_known_ones_are_not() {
        // Passing example: every key known. Failing examples: a misspelling in the second row (numbered from 1), a row of the other array, and an array that is not of tables.
        let good = written(
            "[[servers]]\nid = \"web\"\nscript = \"dev\"\nrestart_paths = [\"web/\"]\n[[after_pull]]\ncommand = \"make\"\nrun_on = []\n",
        );
        assert!(unknown_row_keys("watch", &good).is_empty());
        let bad = written(
            "[[servers]]\nid = \"a\"\nscript = \"dev\"\n[[servers]]\nid = \"b\"\nrestart_pathes = [\"x\"]\n[[after_pull]]\ncommand = \"make\"\nrun = true\n",
        );
        assert_eq!(
            unknown_row_keys("watch", &bad),
            ["watch.servers[2].restart_pathes", "watch.after_pull[1].run"]
        );
        assert_eq!(
            unknown_row_keys("watch", &written("servers = [\"web\"]")),
            ["watch.servers[1]"]
        );
        // Other sections are not looked at, and a section with no such array has nothing to report.
        assert!(unknown_row_keys("docs", &bad).is_empty());
        assert!(unknown_row_keys("watch", &written("pull = true")).is_empty());
    }
}
