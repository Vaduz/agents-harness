//! The seeds of the units this clone does not take (declined, or the condition for applying is not met), which the document
//! check does not require to exist.
//!
//! A seed of one unit may point to a file of another unit (`AGENTS.md` points to `docs/directories.md`, which only the
//! `directories` unit places). A clone that declined that unit does not have the file, and the link in the seed that was
//! placed before is not a mistake of the clone. So the references to the files of such units are left out of the existence
//! check (→ docs/decisions/docs-checks.md#取らない単位の-seed-を指す参照は文書の検査で実在を要求しない).
//!
//! Only what is absent from the clone is returned, so a file the clone placed itself (its own ADR index) is still
//! checked as usual. A file that a unit the clone does take placed and the clone then deleted is not returned either.

use std::collections::BTreeSet;
use std::path::Path;

use super::plan::record::read_record;
use super::plan::units::unit_state;
use super::plan::{Options, UnitState};
use crate::data;
use crate::delivery::template_ledger;
use crate::delivery::template_ledger::ledger::{self, Ledger, Unit};
use crate::delivery::template_ledger::record::Record;

/// The places to leave out of the existence check, in the form `delivery::tree::deleted_seed` returns (a trailing `/` is
/// a directory and everything inside it; no `/` is that one path). Empty when the bundled ledger cannot be read.
pub fn places(root: &Path) -> Vec<String> {
    let Some(ledger) = data::text(ledger::LEDGER).and_then(|text| ledger::parse_ledger(text).ok()) else {
        return Vec::new();
    };
    let record = read_record(root).ok().flatten().unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for unit in withheld_units(&ledger, root, &record) {
        for place in unit_places(&ledger, unit, root) {
            if !out.contains(&place) {
                out.push(place);
            }
        }
    }
    out
}

/// The units this clone does not take: declined in the record, or the condition for applying is not met (the same decision
/// as `template apply`).
fn withheld_units<'a>(ledger: &'a Ledger, root: &Path, record: &Record) -> Vec<&'a Unit> {
    let opts = Options::default();
    ledger
        .units
        .iter()
        .filter(|unit| {
            matches!(
                unit_state(unit, root, record, &opts),
                UnitState::Declined | UnitState::Excluded(_)
            )
        })
        .collect()
}

/// Whether the clone has anything at `rel`.
fn present(root: &Path, rel: &str) -> bool {
    let path = root.join(rel.trim_end_matches('/'));
    path.exists() || path.is_symlink()
}

/// The places of one unit that are absent from the clone. A directory of `paths` that is absent is one place; one that is
/// present gives the absent files of the original seeds inside it. A file that is absent also gives the highest of its
/// directories that is absent, because a link may point to the directory (`docs/harness/`) and not the file.
fn unit_places(ledger: &Ledger, unit: &Unit, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for path in &unit.paths {
        if path.ends_with('/') {
            if !present(root, path) {
                push_directory(&mut out, path.trim_end_matches('/'));
                continue;
            }
            let inside: BTreeSet<&str> = ledger
                .rows(template_ledger::ORIGINAL)
                .iter()
                .map(|(rel, _)| rel.as_str())
                .filter(|rel| rel.starts_with(path.as_str()))
                .collect();
            out.extend(inside.into_iter().filter(|rel| !present(root, rel)).map(str::to_string));
        } else if !present(root, path) {
            out.push(path.clone());
            if let Some(top) = highest_absent_directory(root, path) {
                push_directory(&mut out, &top);
            }
        }
    }
    out
}

/// A directory twice: with the trailing `/` (everything inside it) and without (a link to the directory itself is
/// written without it).
fn push_directory(out: &mut Vec<String>, dir: &str) {
    out.push(format!("{dir}/"));
    out.push(dir.to_string());
}

/// The directory of `rel` closest to the root that is absent from the clone. None when the parent directory is present.
fn highest_absent_directory(root: &Path, rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    (1..parts.len())
        .map(|count| parts[..count].join("/"))
        .find(|dir| !present(root, dir))
}
