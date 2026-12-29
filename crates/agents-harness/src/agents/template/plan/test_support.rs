//! The decision table of the handling of each file and of the record. It runs with a
//! provisional ledger and provisional seeds (building `Source` directly) and a git clone in a temporary directory,
//! because the real bundle has no content of past versions and cannot produce "only out of date" in a clone with no
//! record from the executable. It holds failing examples and passing examples in pairs (→
//! src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ). This file holds what the tests of the
//! children share.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::units::plan;
use super::{Action, Options, Plan, UnitPlan};
use crate::agents::template::source::Source;
use crate::delivery::template_ledger;
use crate::delivery::template_ledger::blob_of;
use crate::delivery::template_ledger::ledger::{Ledger, Unit};
use crate::delivery::template_ledger::record::Record;
use crate::tempdir::TempDir;

/// The location for saved content of overwrites (the fixed date of the decision table).
pub const BACKUPS: &str = "tmp/2000-01-01-harness-seed-overwritten";
pub const V1: &[u8] = b"a\nb\nc\nd\ne\n";
/// The current version in which the template fixed the 2nd line of V1.
pub const V2: &[u8] = b"a\nB\nc\nd\ne\n";

/// git that does not read the user's git settings and does not start hooks. It panics on failure.
pub fn git(repo: &Path, args: &[&str]) -> Vec<u8> {
    let done = Command::new("git")
        .args([
            "-c",
            "user.name=template-plan",
            "-c",
            "user.email=template-plan@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "maintenance.auto=false",
        ])
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git");
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    done.stdout
}

pub fn write(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A clone in the shape of a derived repository (only git init). `format` is the object format.
pub struct Tree {
    _scratch: TempDir,
    pub root: PathBuf,
}

impl Tree {
    pub fn new(format: &str) -> Tree {
        let scratch = TempDir::new("agents-harness-template-plan-").unwrap();
        let root = scratch.path.canonicalize().unwrap();
        git(&root, &["init", "-q", &format!("--object-format={format}"), "."]);
        Tree {
            _scratch: scratch,
            root,
        }
    }

    /// Writes a file and commits.
    pub fn commit(&self, files: &[(&str, &[u8])]) {
        for (rel, body) in files {
            write(&self.root, rel, body);
        }
        git(&self.root, &["add", "--all"]);
        git(&self.root, &["commit", "-q", "--no-verify", "-m", "派生"]);
    }
}

/// A provisional template. `rows` is (path, column of versions (newest first; the first is the current version)),
/// and the units are (name, paths, when) of `units`.
pub fn source(rows: &[(&str, &[&[u8]])], units: &[(&str, &[&str], Option<&str>)]) -> Source {
    Source {
        ledger: Ledger {
            units: units
                .iter()
                .map(|(name, paths, when)| Unit {
                    name: name.to_string(),
                    description: format!("{name} の説明"),
                    paths: paths.iter().map(std::string::ToString::to_string).collect(),
                    when: when.map(str::to_string),
                    skip_if_present: Vec::new(),
                    fill_project_name: false,
                })
                .collect(),
            retired: Vec::new(),
            history: vec![(
                template_ledger::ORIGINAL,
                rows.iter()
                    .map(|(rel, versions)| (rel.to_string(), versions.iter().map(|body| blob_of(body)).collect()))
                    .collect(),
            )],
        },
        files: rows
            .iter()
            .map(|(rel, versions)| (rel.to_string(), versions[0].to_vec()))
            .collect(),
        version: "v9.9.9".to_string(),
        lang: template_ledger::ORIGINAL,
        translated: BTreeSet::new(),
    }
}

/// A template with only the unit `docs`, which has two files: `doc.md` (V2, V1) and `extra.md`.
pub fn docs() -> Source {
    source(
        &[("doc.md", &[V2, V1]), ("extra.md", &[b"extra\n"])],
        &[("docs", &["doc.md", "extra.md"], None)],
    )
}

/// Builds a template with only the unit `docs` from columns of versions.
pub fn source_of(rows: &[(&str, &[&[u8]])]) -> Source {
    source(rows, &[("docs", &["doc.md", "extra.md"], None)])
}

pub fn record(files: &[(&str, &[u8])]) -> Record {
    Record {
        files: files
            .iter()
            .map(|(rel, body)| (rel.to_string(), blob_of(body)))
            .collect(),
        ..Record::default()
    }
}

pub fn run(tree: &Tree, source: &Source, record: Option<&Record>, opts: &Options) -> Plan {
    plan(&tree.root, source, record, opts, BACKUPS).unwrap()
}

/// The handling of `rel` in the unit `name`.
pub fn action<'a>(plan: &'a Plan, rel: &str) -> &'a Action {
    &plan
        .files()
        .find(|(path, _)| path == rel)
        .unwrap_or_else(|| panic!("{rel} is not looked at"))
        .1
}

pub fn unit<'a>(plan: &'a Plan, name: &str) -> &'a UnitPlan {
    plan.units.iter().find(|unit| unit.name == name).unwrap()
}
