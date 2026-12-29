//! The derived repository's record: the units applied, the units declined, and the blob name of each file at the time of
//! applying. Only the parts that read and write it are placed here, and the path that writes is held by the decision of
//! applying the template (`agents::template` →
//! docs/decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::ledger::Ledger;
use super::{is_blob, parse_table, string_of, strings_of};
use crate::i18n::Lang;
use crate::msg;
use crate::pyjson::dump::quoted;

/// The derived repository's record (relative to the repository root).
pub const RECORD: &str = ".config/agent-harness-template.toml";

/// The derived repository's record as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// The harness version applied last.
    pub version: String,
    /// The units applied.
    pub applied: Vec<String>,
    /// The units declined (not placed).
    pub declined: Vec<String>,
    /// (path in the derived repository, blob name at the time of applying). The value is the blob name of the template
    /// version that file took in, and the blob name of the result of a 3-way merge is not written (→
    /// docs/decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない).
    pub files: Vec<(String, String)>,
}

impl Record {
    /// The record's blob name for that path. None if absent.
    pub fn blob(&self, rel: &str) -> Option<&str> {
        self.files
            .iter()
            .find(|(path, _)| path == rel)
            .map(|(_, blob)| blob.as_str())
    }
}

/// Reads the record. If the form is wrong, the reason. A missing key is read as empty (a record in which only
/// `declined` was written by hand can also be read).
pub fn parse_record(text: &str) -> Result<Record, String> {
    let table = parse_table(text)?;
    let mut record = Record::default();
    for (key, value) in &table {
        match key.as_str() {
            "version" => record.version = string_of(value, "version")?,
            "applied" => record.applied = strings_of(value, "applied")?,
            "declined" => record.declined = strings_of(value, "declined")?,
            "files" => {
                let rows = value
                    .as_table()
                    .ok_or_else(|| msg!("template_ledger.files_not_table", "files が表でない"))?;
                for (rel, blob) in rows {
                    record.files.push((
                        rel.clone(),
                        string_of(blob, &msg!("template_ledger.record_file", "files の {rel}", rel = rel))?,
                    ));
                }
            }
            other => {
                return Err(msg!(
                    "template_ledger.unknown_record_key",
                    "知らないキー {other}（使えるのは version・applied・declined・files）",
                    other = other
                ));
            }
        }
    }
    Ok(record)
}

/// The body of the record (written in full. The keys are in a fixed order).
pub fn render_record(record: &Record, lang: Lang) -> String {
    let list = |names: &[String]| -> String {
        let items: Vec<String> = names.iter().map(|name| quoted(name)).collect();
        format!("[{}]", items.join(", "))
    };
    // The leading note stays as text in the repository, so it is written in the language applied (the configured
    // language) (→ docs/decisions/i18n.md#リポジトリに残る文面は設定の言語だけで決め環境では変えない).
    let mut out = crate::msg_in!(
        lang,
        "template.record_header",
        "# テンプレート（seed）を当てた記録（agents-harness の ADR 0003）。harness install が書く。\n\
         # declined に単位の名前を足すと、その単位は置かない。\n"
    );
    let _ = writeln!(out, "version = {}", quoted(&record.version));
    let _ = writeln!(out, "applied = {}", list(&record.applied));
    let _ = writeln!(out, "declined = {}", list(&record.declined));
    out.push_str("\n[files]\n");
    let mut files: Vec<&(String, String)> = record.files.iter().collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for (rel, blob) in files {
        let _ = writeln!(out, "{} = {}", quoted(rel), quoted(blob));
    }
    out
}

/// Mismatches within the record itself. The same unit is in both applied and declined, the same unit appears twice, or
/// the form of a blob name is wrong.
pub fn record_problems(record: &Record) -> Vec<String> {
    let mut out = Vec::new();
    for (key, names) in [("applied", &record.applied), ("declined", &record.declined)] {
        let mut once = BTreeSet::new();
        for name in names {
            if !once.insert(name.as_str()) {
                out.push(msg!(
                    "template_ledger.duplicate_entry",
                    "{key} に {name} が 2 回ある",
                    key = key,
                    name = name
                ));
            }
        }
    }
    for name in &record.applied {
        if record.declined.contains(name) {
            out.push(msg!(
                "template_ledger.applied_and_declined",
                "{name} が applied と declined の両方にある",
                name = name
            ));
        }
    }
    for (rel, blob) in &record.files {
        if !is_blob(blob) {
            out.push(msg!(
                "template_ledger.record_not_blob",
                "files の {rel}: {blob} は blob の名前（SHA-1 の 16 進 40 桁）でない",
                rel = rel,
                blob = format!("{blob:?}")
            ));
        }
    }
    out
}

/// Of the units the record names, those not in the ledger (the sequences of applied and declined).
pub fn unknown_units(record: &Record, ledger: &Ledger) -> Vec<String> {
    record
        .applied
        .iter()
        .chain(&record.declined)
        .filter(|name| !ledger.units.iter().any(|unit| &unit.name == *name))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::template_ledger::ledger::Unit;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn files(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(rel, blob)| (rel.to_string(), blob.to_string()))
            .collect()
    }

    #[test]
    fn record_is_kept_out_of_delivered_places() {
        // The record is placed in the location that the derived repository owns (.config/). The location that is made
        // to match what sync delivers (.agents/harness/) would be reported with files that are in neither the record
        // nor the list, so it is avoided (ADR 0003).
        assert!(RECORD.starts_with(".config/"), "{RECORD}");
        assert!(!RECORD.starts_with(".agents/"), "{RECORD}");
    }

    #[test]
    fn record_round_trips() {
        let record = Record {
            version: "v1.2.0".to_string(),
            applied: vec!["readme".to_string(), "config".to_string()],
            declined: vec!["node".to_string()],
            files: files(&[("README.md", A), (".config/agent-harness.toml", B)]),
        };
        let text = render_record(&record, Lang::Ja);
        assert!(text.starts_with("# テンプレート（seed）を当てた記録"), "{text}");
        // The leading note is written in the language applied, and the keys and values do not change with language.
        let en = render_record(&record, Lang::En);
        assert!(en.starts_with("# The record of applying the template (seed)"), "{en}");
        let body = |text: &str| text[text.find("version = ").unwrap()..].to_string();
        assert_eq!(body(&text), body(&en));
        assert!(
            text.contains(&format!(
                "[files]\n\".config/agent-harness.toml\" = \"{B}\"\n\"README.md\" = \"{A}\"\n"
            )),
            "{text}"
        );
        let mut back = parse_record(&text).unwrap();
        back.files.sort();
        let mut want = record.clone();
        want.files.sort();
        assert_eq!(back, want);
        assert!(record_problems(&record).is_empty());
    }

    #[test]
    fn record_reads_missing_keys_as_empty() {
        let record = parse_record("declined = [\"node\"]\n").unwrap();
        assert_eq!(record.declined, ["node"]);
        assert!(record.version.is_empty() && record.applied.is_empty() && record.files.is_empty());
        assert_eq!(parse_record("").unwrap(), Record::default());
    }

    #[test]
    fn record_rejects_wrong_shapes() {
        for (text, needle) in [
            ("decline = []\n", "知らないキー decline"),
            ("applied = \"readme\"\n", "applied が配列でない"),
            ("version = 1\n", "version が文字列でない"),
            ("files = 1\n", "files が表でない"),
            ("[files]\n\"README.md\" = 1\n", "files の README.md が文字列でない"),
        ] {
            let err = parse_record(text).unwrap_err();
            assert!(err.contains(needle), "{text:?} → {err} (does not contain {needle})");
        }
    }

    #[test]
    fn record_problems_are_found() {
        let record = Record {
            applied: vec!["readme".to_string(), "node".to_string(), "readme".to_string()],
            declined: vec!["node".to_string()],
            files: files(&[("README.md", "xyz")]),
            ..Record::default()
        };
        let found = record_problems(&record);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found.iter().any(|p| p == "applied に readme が 2 回ある"), "{found:?}");
        assert!(
            found.iter().any(|p| p == "node が applied と declined の両方にある"),
            "{found:?}"
        );
        assert!(found.iter().any(|p| p.contains("files の README.md")), "{found:?}");
    }

    #[test]
    fn unknown_units_are_listed() {
        let ledger = Ledger {
            units: ["readme", "skill-fix-issue"]
                .iter()
                .map(|name| Unit {
                    name: name.to_string(),
                    description: String::new(),
                    paths: Vec::new(),
                    when: None,
                    skip_if_present: Vec::new(),
                    fill_project_name: false,
                })
                .collect(),
            history: Vec::new(),
            retired: Vec::new(),
        };
        let record = Record {
            applied: vec!["readme".to_string(), "gone".to_string()],
            declined: vec!["skill-fix-issue".to_string(), "other".to_string()],
            ..Record::default()
        };
        assert_eq!(unknown_units(&record, &ledger), ["gone", "other"]);
        let known = Record {
            applied: vec!["readme".to_string()],
            ..Record::default()
        };
        assert!(unknown_units(&known, &ledger).is_empty());
    }
}
