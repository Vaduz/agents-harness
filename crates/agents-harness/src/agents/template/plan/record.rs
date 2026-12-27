//! The record on the derived repository side (`.config/agent-harness-template.toml`): reading it, making the record after
//! writing, and comparing two records.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use super::{Options, Outcome, UnitPlan, UnitState};
use crate::agents::template::list_separator;
use crate::agents::template::source::Source;
use crate::delivery::template_ledger;
use crate::delivery::template_ledger::blob_of;
use crate::delivery::template_ledger::record::{RECORD, Record};
use crate::msg;

/// Reads the record on the derived repository side. Returns Ok(None) if there is none. Returns Err(where to fix) if it
/// cannot be read or is inconsistent.
pub fn read_record(dst: &Path) -> Result<Option<Record>, String> {
    let path = dst.join(RECORD);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).map_err(|err| {
        msg!(
            "template.record_unreadable",
            "{record} を読めない: {err}",
            record = RECORD,
            err = err
        )
    })?;
    let record = template_ledger::record::parse_record(&text).map_err(|why| {
        msg!(
            "template.record_broken",
            "{record} を読めない: {why}",
            record = RECORD,
            why = why
        )
    })?;
    let problems = template_ledger::record::record_problems(&record);
    if !problems.is_empty() {
        return Err(msg!(
            "template.record_inconsistent",
            "{record} が食い違っている: {problems}",
            record = RECORD,
            problems = problems.join(&list_separator())
        ));
    }
    Ok(Some(record))
}

/// The record after writing (`version` is decided by the caller).
///
/// A file that was applied gets the blob name of the current version, and when all files of a unit were applied, the
/// unit is added to the applied units. A unit to decline is removed from the applied units and added to the declined
/// units, and a unit that was overwritten is removed from the declined units. Paths removed from the template are
/// dropped.
pub(super) fn next_record(
    before: &Record,
    units: &[UnitPlan],
    gone: &[String],
    opts: &Options,
    source: &Source,
) -> Record {
    let mut after = before.clone();
    for name in &opts.decline {
        if !after.declined.contains(name) {
            after.declined.push(name.clone());
        }
        after.applied.retain(|applied| applied != name);
    }
    for unit in units.iter().filter(|unit| unit.state == UnitState::Open) {
        if opts.overwrite.contains(&unit.name) {
            after.declined.retain(|declined| *declined != unit.name);
        }
        for (rel, action) in &unit.files {
            if !action.records() {
                continue;
            }
            let blob = blob_of(&source.files[rel]);
            match after.files.iter_mut().find(|(path, _)| path == rel) {
                Some(entry) => entry.1 = blob,
                None => after.files.push((rel.clone(), blob)),
            }
        }
        if unit.outcome() != Outcome::Error && !after.applied.contains(&unit.name) {
            after.applied.push(unit.name.clone());
        }
    }
    after.files.retain(|(rel, _)| !gone.contains(rel));
    after
}

/// Whether the content of the records (applied units, declined units, files) is the same. The order and `version` are
/// not looked at.
pub(super) fn same_record(a: &Record, b: &Record) -> bool {
    let set = |names: &[String]| names.iter().cloned().collect::<BTreeSet<String>>();
    let map = |files: &[(String, String)]| files.iter().cloned().collect::<BTreeMap<String, String>>();
    set(&a.applied) == set(&b.applied) && set(&a.declined) == set(&b.declined) && map(&a.files) == map(&b.files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::template::plan::test_support::{Tree, V1, V2, action, docs, run, unit};
    use crate::agents::template::plan::{Action, Outcome};

    #[test]
    fn same_content_passes_and_is_recorded() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V2), ("extra.md", b"extra\n")]);
        // Passing example: if it is the same as the current version it passes, and in a clone with no record the record
        // is created.
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Same);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Pass);
        assert!(plan.record_changed && !plan.has_writes());
        // The files the same as the current version that the record newly holds are named, so that they go into the
        // commit with the record (a run that stopped halfway wrote them). A file that is placed is named by `writes`, not
        // here.
        assert_eq!(plan.adopted, ["doc.md", "extra.md"]);
        let placing = Tree::new("sha1");
        placing.commit(&[("extra.md", b"extra\n")]);
        let placed = run(&placing, &docs(), None, &Options::default());
        assert_eq!(*action(&placed, "doc.md"), Action::Place);
        assert_eq!(placed.adopted, ["extra.md"]);
        // Failing example (the side that does not write): if the record has the same content, the record is not written
        // either, and version is not rewritten. Nothing is named, because the record holds the files already.
        let mut before = plan.record.clone();
        before.version = "v0.0.1".to_string();
        let plan = run(&tree, &docs(), Some(&before), &Options::default());
        assert!(!plan.record_changed && !plan.has_diff());
        assert_eq!(plan.record.version, "v0.0.1");
        assert!(plan.adopted.is_empty());
        // Only the file whose recorded value changes is named (the record holds doc.md at the past version).
        let mut older = before.clone();
        older.files.retain(|(rel, _)| rel != "doc.md");
        older.files.push(("doc.md".to_string(), blob_of(V1)));
        let plan = run(&tree, &docs(), Some(&older), &Options::default());
        assert_eq!(plan.adopted, ["doc.md"]);
    }
}
