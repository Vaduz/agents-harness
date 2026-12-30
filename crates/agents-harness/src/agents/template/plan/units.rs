//! The units: which of them are looked inside (declined, not applicable, named), the handling of the files in each, and
//! the plan of the whole. **Writes nothing.**

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::file::{Derived, FileCtx, choose, classify};
use super::record::{next_record, same_record};
use super::{Action, Options, Plan, UnitPlan, UnitState};
use crate::agents::template::source::Source;
use crate::delivery::template_ledger;
use crate::delivery::template_ledger::ledger::Unit;
use crate::delivery::template_ledger::record::Record;
use crate::delivery::tree::is_symlink;
use crate::languages;
use crate::msg;

/// How a unit is handled (whether to look inside).
pub fn unit_state(unit: &Unit, dst: &Path, record: &Record, opts: &Options) -> UnitState {
    if opts.decline.contains(&unit.name) {
        return UnitState::Declining;
    }
    if record.declined.contains(&unit.name) && !opts.overwrite.contains(&unit.name) {
        return UnitState::Declined;
    }
    if let Some(language) = &unit.when {
        match languages::node::enabled(language, dst) {
            Ok((true, _)) => {}
            Ok((false, why)) | Err(why) => return UnitState::Excluded(why),
        }
    }
    match present_entry(unit, dst) {
        Some(name) => UnitState::Excluded(msg!(
            "template.already_present",
            "リポジトリのルートに {name} がある",
            name = name
        )),
        None => UnitState::Open,
    }
}

/// The first entry in the root of the derived repository whose name begins with one of the unit's `skip_if_present`
/// (without regard to case). This is decided before the files are classified, so a file recorded as applied is not
/// overwritten with a newer version either (→
/// docs/decisions/template.md#license-の単位はライセンスのファイルが在るリポジトリを触らず無いときは-proprietary-を置く).
fn present_entry(unit: &Unit, dst: &Path) -> Option<String> {
    if unit.skip_if_present.is_empty() {
        return None;
    }
    let mut names: Vec<String> = fs::read_dir(dst)
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| {
            let lower = name.to_lowercase();
            unit.skip_if_present
                .iter()
                .any(|prefix| lower.starts_with(&prefix.to_lowercase()))
        })
        .collect();
    names.sort();
    names.into_iter().next()
}

/// Makes the plan. `record` is the record on the derived repository side (None if there is none), and `backups` is the
/// location for saved content of overwrites (relative to the repository). Returns Ok(plan), or Err(the reason a file
/// cannot be read; the caller prints it and stops with 1). **Writes nothing**.
pub(in crate::agents::template) fn plan(
    dst: &Path,
    source: &Source,
    record: Option<&Record>,
    opts: &Options,
    backups: &str,
) -> Result<Plan, String> {
    plan_refusing(dst, source, record, opts, backups).map_err(PlanError::into_text)
}

/// Why `plan_refusing` stopped: the arguments asked for something that cannot be done (a usage error, exit code 2), or a file
/// cannot be read (exit code 1).
#[derive(Debug, PartialEq, Eq)]
pub(in crate::agents::template) enum PlanError {
    Usage(String),
    Failed(String),
}

impl PlanError {
    /// The text to print.
    pub(in crate::agents::template) fn into_text(self) -> String {
        match self {
            Self::Usage(text) | Self::Failed(text) => text,
        }
    }

    /// The exit code and the text to print.
    pub(in crate::agents::template) fn into_exit(self) -> (i32, String) {
        let code = if matches!(self, Self::Usage(_)) { 2 } else { 1 };
        (code, self.into_text())
    }
}

impl From<String> for PlanError {
    fn from(text: String) -> Self {
        Self::Failed(text)
    }
}

/// `plan` that tells a usage error from a failure to read.
pub(in crate::agents::template) fn plan_refusing(
    dst: &Path,
    source: &Source,
    record: Option<&Record>,
    opts: &Options,
    backups: &str,
) -> Result<Plan, PlanError> {
    let empty = Record::default();
    let before = record.unwrap_or(&empty);
    let mut units: Vec<(&Unit, UnitState)> = source
        .ledger
        .units
        .iter()
        .filter(|unit| opts.sees(unit))
        .map(|unit| (unit, unit_state(unit, dst, before, opts)))
        .collect();
    let probe: Vec<String> = units
        .iter()
        .filter(|(_, state)| *state == UnitState::Open)
        .flat_map(|(unit, _)| source.unit_files(unit))
        .filter(|rel| {
            let target = dst.join(rel);
            target.is_file() && !is_symlink(&target)
        })
        .collect();
    resolvable_units(&units, opts)?;
    let derived = Derived::new(dst, &probe);
    let mut plans = Vec::new();
    let mut older_bases = BTreeMap::new();
    for (unit, state) in units.drain(..) {
        let mut files = Vec::new();
        if state == UnitState::Open {
            let overwrite = opts.overwrite.contains(&unit.name);
            for rel in source.unit_files(unit) {
                let file = FileCtx {
                    rel: &rel,
                    source,
                    derived: &derived,
                };
                let (mut action, older_base) = classify(file, overwrite, before, backups)?;
                if let Some(choice) = opts.choices.get(&rel) {
                    action = choose(file, action, *choice, &opts.date)?;
                }
                if opts.resolved.contains(&rel) {
                    if !action.resolvable() {
                        return Err(PlanError::Usage(msg!(
                            "template.resolved_not_error",
                            "--resolved {rel}: 基点が無いファイルでも、衝突するファイルでもない（現在の扱い: {action}）。--resolved は、適用できないファイルを手動で直した後に実行する",
                            rel = rel,
                            action = action.describe()
                        )));
                    }
                    action = Action::Resolved;
                }
                if let Some(older_base) = older_base
                    && action != Action::Resolved
                {
                    older_bases.insert(rel.clone(), older_base);
                }
                files.push((rel, action));
            }
        }
        plans.push(UnitPlan {
            name: unit.name.clone(),
            state,
            files,
        });
    }
    let gone: Vec<String> = before
        .files
        .iter()
        .map(|(rel, _)| rel.clone())
        .filter(|rel| !source.files.contains_key(rel))
        .collect();
    let unknown = template_ledger::record::unknown_units(before, &source.ledger);
    let mut after = next_record(before, &plans, &gone, opts, source);
    let record_changed = !same_record(before, &after);
    let adopted: Vec<String> = plans
        .iter()
        .flat_map(|unit| unit.files.iter())
        .filter(|(rel, action)| *action == Action::Same && before.blob(rel) != after.blob(rel))
        .map(|(rel, _)| rel.clone())
        .collect();
    if record_changed {
        after.version.clone_from(&source.version);
    }
    Ok(Plan {
        version: source.version.clone(),
        units: plans,
        gone,
        unknown,
        record_existed: record.is_some(),
        record: after,
        record_changed,
        adopted,
        older_bases,
    })
}

/// Whether the unit of a file named with `--resolved` is a unit whose files are looked at (a file of a declined unit, a
/// unit whose condition for applying is not met, or a `--overwrite` unit is a usage error).
/// Returns Ok(()) or Err(the message to stop with). A path not in the bundle is stopped earlier by the caller
/// (`ready`).
fn resolvable_units(units: &[(&Unit, UnitState)], opts: &Options) -> Result<(), PlanError> {
    for rel in &opts.resolved {
        let Some((unit, state)) = units.iter().find(|(unit, _)| unit.covers(rel)) else {
            continue;
        };
        let why = match state {
            UnitState::Declined => msg!("template.unit_declined", "記録で断った単位"),
            UnitState::Declining => msg!("template.unit_declining", "--decline で断る単位"),
            UnitState::Excluded(_) => msg!("template.unit_excluded", "適用する条件に合わない単位"),
            UnitState::Open if opts.overwrite.contains(&unit.name) => {
                msg!("template.unit_overwritten", "--overwrite で同梱のバージョンにする単位")
            }
            UnitState::Open => continue,
        };
        return Err(PlanError::Usage(msg!(
            "template.resolved_unit",
            "--resolved {rel}: {unit}（{why}）のファイルなので記録できない",
            rel = rel,
            unit = unit.name,
            why = why
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::template::output::write::apply;
    use crate::agents::template::place::{overwritten_rel, seed_merge_rel};
    use crate::agents::template::plan::Outcome;
    use crate::agents::template::plan::record::read_record;
    use crate::agents::template::plan::test_support::{
        BACKUPS, Tree, V1, V2, action, docs, git, record, run, source, source_of, unit, write,
    };
    use crate::delivery::template_ledger::blob_of;
    use std::fs;

    /// A template with two units: `docs` (doc.md, extra.md) and `other` (other.md).
    fn two_units() -> Source {
        source(
            &[
                ("doc.md", &[V2, V1]),
                ("extra.md", &[b"extra\n"]),
                ("other.md", &[b"other\n"]),
            ],
            &[("docs", &["doc.md", "extra.md"], None), ("other", &["other.md"], None)],
        )
    }

    #[test]
    fn declined_units_are_not_opened() {
        let tree = Tree::new("sha1");
        let before = Record {
            declined: vec!["docs".to_string()],
            ..Record::default()
        };
        // Failing example: a unit declined in the record is not looked inside, and the record is not changed.
        let plan = run(&tree, &docs(), Some(&before), &Options::default());
        assert_eq!(unit(&plan, "docs").state, UnitState::Declined);
        assert!(unit(&plan, "docs").files.is_empty());
        assert!(!plan.record_changed && !plan.has_diff());
        // Passing example: the overwrite flag removes the decline and applies.
        let opts = Options {
            overwrite: vec!["docs".to_string()],
            ..Options::default()
        };
        let plan = run(&tree, &docs(), Some(&before), &opts);
        assert_eq!(unit(&plan, "docs").state, UnitState::Open);
        assert!(plan.record.declined.is_empty() && plan.record.applied == ["docs"]);
        // --decline removes it from the applied units and adds it to the declined units (the files are not looked at).
        let applied = Record {
            applied: vec!["docs".to_string()],
            ..Record::default()
        };
        let opts = Options {
            decline: vec!["docs".to_string()],
            ..Options::default()
        };
        let plan = run(&tree, &docs(), Some(&applied), &opts);
        assert_eq!(unit(&plan, "docs").state, UnitState::Declining);
        assert!(plan.record.applied.is_empty() && plan.record.declined == ["docs"]);
        assert!(plan.record_changed && !plan.has_writes());
    }

    #[test]
    fn node_units_follow_the_language_guard() {
        let tree = Tree::new("sha1");
        let source = source(
            &[("tsconfig.json", &[b"{}\n"]), ("README.md", &[b"# r\n"])],
            &[
                ("node", &["tsconfig.json"], Some("node")),
                ("readme", &["README.md"], None),
            ],
        );
        // Failing example: in a clone with no package.json, the unit with condition node is not applicable (and is not
        // put into the record either).
        let plan = run(&tree, &source, None, &Options::default());
        assert!(matches!(&unit(&plan, "node").state, UnitState::Excluded(why) if why.contains("package.json")));
        assert_eq!(unit(&plan, "node").outcome(), Outcome::Excluded);
        assert_eq!(plan.record.applied, ["readme"]);
        // Passing example: in a clone with package.json placed, it is applied.
        write(&tree.root, "package.json", b"{}\n");
        let plan = run(&tree, &source, None, &Options::default());
        assert_eq!(*action(&plan, "tsconfig.json"), Action::Place);
        assert_eq!(plan.record.applied, ["node", "readme"]);
    }

    #[test]
    fn a_unit_with_skip_if_present_leaves_a_repository_that_has_the_entry() {
        let tree = Tree::new("sha1");
        let mut source = source(
            &[("LICENSE", &[b"new\n", b"old\n"])],
            &[("license", &["LICENSE"], None)],
        );
        source.ledger.units[0].skip_if_present = vec!["LICENSE".to_string(), "COPYING".to_string()];
        // Passing example: with no license file it is placed, and recorded.
        let plan = run(&tree, &source, None, &Options::default());
        assert_eq!(*action(&plan, "LICENSE"), Action::Place);
        assert_eq!(plan.record.applied, ["license"]);
        // Failing examples: an entry of another name or case (`License-MIT.txt`, `COPYING`, a directory) leaves the unit
        // alone: nothing is written, nothing is asked, and the record does not change.
        for entry in ["License-MIT.txt", "COPYING", "LICENSES/MIT.txt"] {
            let other = Tree::new("sha1");
            other.commit(&[(entry, b"mit\n")]);
            let plan = run(&other, &source, None, &Options::default());
            assert!(
                matches!(&unit(&plan, "license").state, UnitState::Excluded(why) if why.contains(entry.split('/').next().unwrap())),
                "{entry}"
            );
            assert_eq!(unit(&plan, "license").outcome(), Outcome::Excluded, "{entry}");
            assert!(
                !plan.has_writes() && !plan.has_errors() && !plan.record_changed,
                "{entry}"
            );
        }
        // Failing example: a file that the record says was applied is not overwritten with the newer version either (the
        // old version is in the ledger, so otherwise it would be out of date only).
        let applied = Tree::new("sha1");
        applied.commit(&[("LICENSE", b"old\n")]);
        let before = Record {
            applied: vec!["license".to_string()],
            files: vec![("LICENSE".to_string(), blob_of(b"old\n"))],
            ..Record::default()
        };
        let plan = run(&applied, &source, Some(&before), &Options::default());
        assert_eq!(unit(&plan, "license").outcome(), Outcome::Excluded);
        assert!(!plan.has_writes() && !plan.record_changed);
        assert_eq!(plan.record, before);
        // Passing example: a repository that deleted the file it was recorded as applied is not given it again.
        let deleted = Tree::new("sha1");
        deleted.commit(&[("other.md", b"x\n")]);
        let plan = run(&deleted, &source, Some(&before), &Options::default());
        assert_eq!(*action(&plan, "LICENSE"), Action::Deleted);
        assert!(!plan.has_writes());
    }

    #[test]
    fn only_named_units_are_seen() {
        let tree = Tree::new("sha1");
        let source = source(
            &[("a.md", &[b"a\n"]), ("b.md", &[b"b\n"])],
            &[("a", &["a.md"], None), ("b", &["b.md"], None)],
        );
        let opts = Options {
            only: vec!["b".to_string()],
            ..Options::default()
        };
        let plan = run(&tree, &source, None, &opts);
        assert_eq!(plan.units.len(), 1);
        assert_eq!(plan.record.applied, ["b"]);
        // Even when the units to look at are narrowed, a unit named by a flag is looked at (a unit to decline goes into
        // the record and also appears in the list).
        let opts = Options {
            only: vec!["b".to_string()],
            decline: vec!["a".to_string()],
            ..Options::default()
        };
        let plan = run(&tree, &source, None, &opts);
        assert_eq!(plan.units.len(), 2);
        assert_eq!(unit(&plan, "a").state, UnitState::Declining);
        assert_eq!(plan.record.declined, ["a"]);
        let opts = Options {
            only: vec!["b".to_string()],
            overwrite: vec!["a".to_string()],
            ..Options::default()
        };
        let plan = run(&tree, &source, None, &opts);
        assert_eq!(*action(&plan, "a.md"), Action::Place);
    }

    #[test]
    fn gone_paths_and_unknown_units_are_reported() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V2), ("extra.md", b"extra\n")]);
        let mut before = record(&[("doc.md", V2), ("extra.md", b"extra\n"), ("old.md", b"old\n")]);
        before.applied = vec!["docs".to_string(), "renamed".to_string()];
        // Passing example: a path that is in the record but not in the bundle is shown as removed from the template and
        // is removed from the record. A unit that is not in the ledger is kept.
        let plan = run(&tree, &docs(), Some(&before), &Options::default());
        assert_eq!(plan.gone, ["old.md"]);
        assert_eq!(plan.unknown, ["renamed"]);
        assert!(plan.record.blob("old.md").is_none() && plan.record.applied.contains(&"renamed".to_string()));
        assert!(plan.record_changed);
        // Failing example (the side that does not show): in the record after removal, it is no longer shown.
        let plan = run(&tree, &docs(), Some(&plan.record), &Options::default());
        assert!(plan.gone.is_empty() && !plan.record_changed);
    }

    #[test]
    fn resolved_files_record_the_current_version_and_merge_on_the_next_one() {
        // The derived repository took in the change of V2 of the template (line 2) by hand and fixed line 5 itself.
        // There is no template version in the history, so there is no base.
        let ours: &[u8] = b"a\nB\nc\nd\nE\n";
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", ours), ("extra.md", b"extra\n")]);
        let opts = Options {
            resolved: vec!["doc.md".to_string()],
            ..Options::default()
        };
        let source = docs();
        let plan_now = run(&tree, &source, None, &Options::default());
        assert_eq!(*action(&plan_now, "doc.md"), Action::NoBase);
        // Passing example: --resolved records the blob of the current bundled version and does not change the file. The
        // unit goes into the applied units.
        let first = run(&tree, &source, None, &opts);
        assert_eq!(*action(&first, "doc.md"), Action::Resolved);
        assert_eq!(unit(&first, "docs").outcome(), Outcome::Apply);
        assert_eq!(first.record.blob("doc.md"), Some(blob_of(V2).as_str()));
        assert_eq!(first.record.applied, ["docs"]);
        assert!(first.record_changed && !first.has_writes() && !first.has_errors());
        // Failing example: if the blob of the local content were recorded, the next run would read it as only out of
        // date and plan to overwrite it (the reason this value is not written).
        let plan_own = run(&tree, &source, Some(&record(&[("doc.md", ours)])), &Options::default());
        assert_eq!(*action(&plan_own, "doc.md"), Action::Stale);
        // When it is written, the object of the current bundled version goes into the git of the derived repository,
        // and the file does not change.
        assert!(tree.root.join(".git").exists());
        apply(&tree.root, &source, &first).unwrap();
        assert_eq!(fs::read(tree.root.join("doc.md")).unwrap(), ours);
        assert_eq!(git(&tree.root, &["cat-file", "blob", &blob_of(V2)]), V2);
        let written = read_record(&tree.root).unwrap().unwrap();
        // Passing example: the second time with the same bundle passes as already taken in and writes nothing.
        let second = run(&tree, &source, Some(&written), &Options::default());
        assert_eq!(*action(&second, "doc.md"), Action::Taken);
        assert!(!second.has_diff());
        // Passing example: with the next version of the template (V3, which fixed line 1), the three-way merge applies
        // with the recorded V2 as the base.
        let v3: &[u8] = b"A\nB\nc\nd\ne\n";
        let next = source_of(&[("doc.md", &[v3, V2, V1]), ("extra.md", &[b"extra\n"])]);
        let third = run(&tree, &next, Some(&written), &Options::default());
        assert_eq!(*action(&third, "doc.md"), Action::Merge(b"A\nB\nc\nd\nE\n".to_vec()));
        // Failing example: in a clone that does not have the object of the recorded version (the same commit and
        // record), it is shown separately as the content of the version taken in being missing.
        let other = Tree::new("sha1");
        other.commit(&[("doc.md", ours), ("extra.md", b"extra\n")]);
        let lost = run(&other, &next, Some(&written), &Options::default());
        assert_eq!(*action(&lost, "doc.md"), Action::LostBase);
        assert!(lost.has_errors());
        // If the content of the version in the record can be read but the version is not in the ledger (a clone where
        // the version was reverted, for example), it is not shown as the content of the version taken in being missing,
        // but as no base.
        let unknown: &[u8] = b"unknown\n";
        write(&other.root, "unknown.md", unknown);
        git(&other.root, &["hash-object", "-w", "unknown.md"]);
        fs::remove_file(other.root.join("unknown.md")).unwrap();
        let unlisted = run(
            &other,
            &next,
            Some(&record(&[("doc.md", unknown)])),
            &Options::default(),
        );
        assert_eq!(*action(&unlisted, "doc.md"), Action::NoBase);
        // If there is no record, there is no base, as before.
        assert_eq!(
            *action(&run(&other, &next, None, &Options::default()), "doc.md"),
            Action::NoBase
        );
        // A file whose content of the version taken in is missing can also be fixed by hand again and recorded.
        let opts_next = Options {
            resolved: vec!["doc.md".to_string()],
            ..Options::default()
        };
        let again = plan(&other.root, &next, Some(&written), &opts_next, &overwritten_rel()).unwrap();
        assert_eq!(again.record.blob("doc.md"), Some(blob_of(v3).as_str()));
    }

    #[test]
    fn resolved_is_refused_outside_unappliable_files() {
        let opts = |unit_opts: Options| Options {
            resolved: vec!["doc.md".to_string()],
            ..unit_opts
        };
        // Passing example: a file that had a conflict, resolved by hand with one's own lines kept (it conflicts every
        // time with the same base), can be recorded.
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V1), ("extra.md", b"extra\n")]);
        write(&tree.root, "doc.md", b"a\nX\nc\nd\ne\n");
        assert!(matches!(
            action(&run(&tree, &docs(), None, &Options::default()), "doc.md"),
            Action::Conflict(..)
        ));
        let plan_ok = run(&tree, &docs(), None, &opts(Options::default()));
        assert_eq!(*action(&plan_ok, "doc.md"), Action::Resolved);
        // Even when the units to look at are narrowed, the unit of a `--resolved` file is looked at.
        let narrowed = plan(
            &tree.root,
            &two_units(),
            None,
            &opts(Options {
                only: vec!["other".to_string()],
                ..Options::default()
            }),
            BACKUPS,
        )
        .unwrap();
        assert_eq!(*action(&narrowed, "doc.md"), Action::Resolved);
        // Failing example: a file that can be applied (only out of date here) is a usage error.
        write(&tree.root, "doc.md", V1);
        let err = plan(&tree.root, &docs(), None, &opts(Options::default()), BACKUPS)
            .err()
            .expect("recorded a file that is only outdated");
        assert!(
            err.contains("--resolved doc.md") && err.contains("編集していない古いバージョン"),
            "{err}"
        );
        // Failing example: a file of a declined unit, a unit declined in this run, a unit to overwrite, or a unit whose
        // condition for applying is not met.
        write(&tree.root, "doc.md", b"a\nX\nc\nd\ne\n");
        let declined = Record {
            declined: vec!["docs".to_string()],
            ..Record::default()
        };
        let named = |list: &str| {
            let mut base = Options::default();
            match list {
                "decline" => base.decline = vec!["docs".to_string()],
                "overwrite" => base.overwrite = vec!["docs".to_string()],
                _ => {}
            }
            opts(base)
        };
        for (record, options, needle) in [
            (Some(&declined), named(""), "記録で断った単位"),
            (None, named("decline"), "--decline で断る単位"),
            (None, named("overwrite"), "--overwrite で同梱のバージョンにする単位"),
        ] {
            let err = plan(&tree.root, &docs(), record, &options, BACKUPS)
                .err()
                .unwrap_or_else(|| panic!("recorded the file ({needle})"));
            assert!(err.contains(needle), "{err}");
        }
        let node = source(&[("doc.md", &[V2, V1])], &[("docs", &["doc.md"], Some("node"))]);
        let err = plan(&tree.root, &node, None, &opts(Options::default()), BACKUPS)
            .err()
            .expect("recorded a file of an excluded unit");
        assert!(err.contains("適用する条件に合わない単位"), "{err}");
    }

    #[test]
    fn apply_writes_what_was_planned_and_leaves_skipped_files() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V1)]);
        write(&tree.root, "doc.md", b"a\nX\nc\nd\ne\n");
        // doc.md that conflicts, and extra.md that is placed. Only extra.md and the record are applied, and doc.md is
        // not changed, with the result with markers written out.
        let source = docs();
        let first = plan(&tree.root, &source, None, &Options::default(), &overwritten_rel()).unwrap();
        apply(&tree.root, &source, &first).unwrap();
        assert_eq!(fs::read(tree.root.join("doc.md")).unwrap(), b"a\nX\nc\nd\ne\n");
        assert_eq!(fs::read(tree.root.join("extra.md")).unwrap(), b"extra\n");
        let marked = fs::read(tree.root.join(seed_merge_rel()).join("doc.md")).unwrap();
        assert!(
            marked.windows(7).any(|part| part == b"<<<<<<<"),
            "{}",
            String::from_utf8_lossy(&marked)
        );
        let written = read_record(&tree.root).unwrap().unwrap();
        assert_eq!(written.blob("extra.md"), Some(blob_of(b"extra\n").as_str()));
        assert!(written.blob("doc.md").is_none() && written.applied.is_empty());
        // Failing example (the side that does not write): the second time after the fix applies only doc.md and deletes
        // the location of conflicts from the previous run.
        write(&tree.root, "doc.md", b"a\nb\nc\nd\nE\n");
        let second = plan(
            &tree.root,
            &source,
            Some(&written),
            &Options::default(),
            &overwritten_rel(),
        )
        .unwrap();
        apply(&tree.root, &source, &second).unwrap();
        assert_eq!(fs::read(tree.root.join("doc.md")).unwrap(), b"a\nB\nc\nd\nE\n");
        assert!(!tree.root.join(seed_merge_rel()).exists());
        let written = read_record(&tree.root).unwrap().unwrap();
        assert_eq!(written.applied, ["docs"]);
        assert_eq!(written.blob("doc.md"), Some(blob_of(V2).as_str()));
    }
}
