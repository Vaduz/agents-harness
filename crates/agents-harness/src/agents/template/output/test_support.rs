//! The plans and the bundles that the tests of the children build.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::agents::template::plan::{Action, Plan, UnitPlan, UnitState};
use crate::agents::template::source::Source;
use crate::delivery::template_ledger::ledger::Ledger;
use crate::delivery::template_ledger::record::Record;
use crate::i18n::Lang;
use crate::tempdir::TempDir;

/// A bundle holding `files` (path → content of the current version), with an empty ledger.
pub fn source_of(files: &[(&str, &str)]) -> Source {
    Source {
        ledger: Ledger::default(),
        files: files
            .iter()
            .map(|(rel, body)| ((*rel).to_string(), body.as_bytes().to_vec()))
            .collect::<BTreeMap<_, _>>(),
        version: "v1.0.0".to_string(),
        lang: Lang::Ja,
        translated: BTreeSet::new(),
    }
}

/// A plan with one unit holding `files` in this order. The record changes when `record_changed` is true.
pub fn plan_of<S: Into<String>>(files: Vec<(S, Action)>, record_changed: bool) -> Plan {
    Plan {
        version: "v1.0.0".to_string(),
        units: vec![UnitPlan {
            name: "unit".to_string(),
            state: UnitState::Open,
            files: files.into_iter().map(|(rel, action)| (rel.into(), action)).collect(),
        }],
        gone: Vec::new(),
        unknown: Vec::new(),
        record_existed: false,
        record: Record::default(),
        record_changed,
        adopted: Vec::new(),
        older_bases: BTreeMap::new(),
    }
}

pub fn scratch() -> TempDir {
    TempDir::new("agents-harness-output-").expect("temp directory")
}

pub fn put(dst: &Path, rel: &str, body: &str) {
    let path = dst.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

pub fn read(dst: &Path, rel: &str) -> Option<String> {
    fs::read_to_string(dst.join(rel)).ok()
}
