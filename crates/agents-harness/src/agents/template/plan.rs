//! The plan. Gathers here everything that can be known before writing, and **writes nothing.**
//!
//! Per unit, it first decides the declined units and the units whose condition for applying is not met, and then sorts
//! the files in the remaining units (→ docs/adr/0003-bundle-template-seeds-in-harness.md#決定). The
//! ledger and the bundled content are received as an argument (`Source`).
//!
//! The types of the plan are here, because every child reads or builds them. The rest is in the children.
//!
//! - `file` — the handling of one file (the five kinds of result of the three-way merge are sorted in one place).
//! - `units` — the units: which are looked at, and the plan of the whole.
//! - `record` — the record on the derived repository side: reading it, making the record after writing, comparing.

use std::collections::BTreeMap;

use crate::delivery::template_ledger::ledger::Unit;
use crate::delivery::template_ledger::record::Record;
use crate::i18n::Lang;
use crate::msg;

mod file;
pub mod record;
pub mod units;

#[cfg(test)]
mod test_support;

/// How each file is handled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Place it (missing locally).
    Place,
    /// Do not place it (according to the record it was applied before, and the derived repository deleted it).
    Deleted,
    /// Same as the current bundled version.
    Same,
    /// Only out of date (still the version in the record, or, if there is no record, still a past version in the
    /// ledger). Overwrite with the current version.
    Stale,
    /// Still the settings template that init placed. Replace it with the current version (→
    /// docs/decisions/template.md#init-が置いた設定の雛形のままなら-bootstrap-がテンプレートの設定で置き換える).
    Scaffold,
    /// The overwrite flag. Save the local content, then overwrite with the current version.
    Overwrite,
    /// Edited, and the change of the template is already taken in.
    Taken,
    /// The three-way merge applies cleanly (the content after applying).
    Merge(Vec<u8>),
    /// The three-way merge conflicts (the result with markers, the number of conflicts).
    Conflict(Vec<u8>, i32),
    /// No base (matches no version of the template).
    NoBase,
    /// There is a version in the record (the version taken in earlier), but its content cannot be read from the git of
    /// the derived repository, and there is no other base either (the object was lost after recording with
    /// `--resolved`, or it was applied in another clone).
    LostBase,
    /// The file is a template version other than the one in the record, and the version in the record cannot serve as
    /// the base, so whether the repository set it back cannot be merged: nothing is written (→
    /// docs/decisions/template.md#記録より古いバージョンを基点にしてテンプレートの過去のバージョンと同じファイルをマージしない). `older` is whether
    /// the column of versions shows that the file is older than the version in the record. It is false when the version
    /// in the record is not in the column.
    OtherVersion { older: bool },
    /// `--resolved`. Record the current bundled version as taken in, as something fixed by hand (the file is not
    /// changed; → docs/decisions/template.md#template-apply---resolved-は同梱の今のバージョンを記録する).
    Resolved,
    /// The version in the record (the version applied earlier) is a seed whose content is in another language, and it
    /// is not in the column of versions of the language to apply. A file edited in a clone whose language setting was
    /// changed (→ docs/decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める). As with no base, nothing is
    /// written, and the current bundled version is written out.
    OtherLanguage(Lang),
    /// The three-way merge applies cleanly, but the result cannot be read as TOML (the same table appears twice, for
    /// example). Nothing is written, and the merged result is written out.
    Broken(Vec<u8>),
    /// Cannot be applied (the reason).
    Unmergeable(String),
    /// A file with no base, with the choice "overwrite" (`init`; → docs/decisions/template.md#基点の無い-seed-は-init-が上書きマージスキップを聞き元を-orig-に退避する).
    /// The local content is copied to the path in the field (next to the file, named `<name>.orig`), then the file is
    /// overwritten with the current bundled version.
    ReplaceKeep(String),
    /// A file with no base, with the choice "merge" that applies cleanly (`init`). The local content is copied to the
    /// path in the field, then the merged content is written.
    MergeKeep(Vec<u8>, String),
}

/// What the user chose for a file that has no base (`init` asks; `template apply` never does).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Overwrite with the current bundled version, keeping the local content as `<name>.orig`.
    Overwrite,
    /// Merge with the lines both versions share as the base, keeping the local content as `<name>.orig`.
    Merge,
    /// Leave the file as it is (the same as no choice).
    Skip,
}

impl Action {
    /// Whether this is a file that could not be applied (it is skipped without writing).
    pub fn is_error(&self) -> bool {
        matches!(
            self,
            Action::Conflict(..)
                | Action::NoBase
                | Action::LostBase
                | Action::OtherVersion { .. }
                | Action::OtherLanguage(_)
                | Action::Broken(_)
                | Action::Unmergeable(_)
        )
    }

    /// A short name of the handling (shown in the message for a usage error).
    pub(in crate::agents) fn describe(&self) -> String {
        match self {
            Action::Place => msg!("template.describe_place", "この clone に無い"),
            Action::Deleted => msg!("template.describe_deleted", "適用した記録があり、削除したファイル"),
            Action::Same => msg!("template.describe_same", "同梱のバージョンと同じ"),
            Action::Stale => msg!("template.describe_stale", "編集していない古いバージョン"),
            Action::Scaffold => msg!("template.describe_scaffold", "init が置いた設定ファイルのまま"),
            Action::Overwrite => msg!("template.describe_overwrite", "--overwrite で上書き"),
            Action::Taken => msg!("template.describe_taken", "同梱のバージョンを反映済み"),
            Action::Merge(_) => msg!("template.describe_merge", "衝突なしで 3 方向マージできる"),
            Action::Conflict(..) => msg!("template.describe_conflict", "衝突"),
            Action::NoBase => msg!("template.describe_no_base", "基点が無い"),
            Action::LostBase => msg!("template.describe_lost_base", "前に反映したバージョンの内容が無い"),
            Action::OtherVersion { older: true } => {
                msg!("template.describe_older_version", "記録より古いバージョンと一致する")
            }
            Action::OtherVersion { older: false } => {
                msg!("template.describe_other_version", "記録と別のバージョンと一致する")
            }
            Action::Unmergeable(why) => msg!("template.describe_unmergeable", "適用できない: {why}", why = why),
            Action::Resolved => msg!("template.describe_resolved", "手動で直したと記録する"),
            Action::OtherLanguage(lang) => msg!(
                "template.describe_other_language",
                "前に適用したバージョンが別の言語（{code}）",
                code = lang.code()
            ),
            Action::Broken(_) => msg!("template.describe_broken", "マージの結果が TOML として読めない"),
            Action::ReplaceKeep(_) => msg!(
                "template.describe_replace_keep",
                "上書き（元のファイルは .orig に残す）"
            ),
            Action::MergeKeep(..) => msg!("template.describe_merge_keep", "マージ（元のファイルは .orig に残す）"),
        }
    }

    /// Whether it can be recorded with `--resolved` (no base, or a conflict. A file of another version than the one in
    /// the record, a file of a changed language and a file whose merge result cannot be read can also be fixed by hand
    /// and recorded).
    fn resolvable(&self) -> bool {
        matches!(
            self,
            Action::Conflict(..)
                | Action::NoBase
                | Action::LostBase
                | Action::OtherVersion { .. }
                | Action::OtherLanguage(_)
                | Action::Broken(_)
        )
    }

    /// Whether to write the file of the derived repository.
    pub fn writes(&self) -> bool {
        matches!(
            self,
            Action::Place
                | Action::Stale
                | Action::Scaffold
                | Action::Overwrite
                | Action::Merge(_)
                | Action::ReplaceKeep(_)
                | Action::MergeKeep(..)
        )
    }

    /// Where the local content is copied before the file is written (relative to the repository). None if the handling
    /// keeps no copy next to the file.
    pub fn kept_as(&self) -> Option<&str> {
        match self {
            Action::ReplaceKeep(path) | Action::MergeKeep(_, path) => Some(path),
            _ => None,
        }
    }

    /// Whether this is a file with no base it can be merged over, which `init` asks about (the unit is an error until
    /// the user chooses).
    pub fn lacks_base(&self) -> bool {
        matches!(self, Action::NoBase | Action::LostBase | Action::OtherVersion { .. })
    }

    /// Whether to write the blob name of the current version of the path in the record (files that were applied). For a
    /// deleted file, the previous value is kept, and for a file that could not be applied, nothing is written (it is
    /// looked at again next time).
    pub fn records(&self) -> bool {
        !(self.is_error() || *self == Action::Deleted)
    }
}

/// A merge of an edited file whose base is not the version in the record and is not known to be at least as new: the
/// content of that version cannot be used, so lines that the repository removed can come back. It is said next to the
/// file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OlderBase {
    /// The blob name of the base, shortened as in the label of the conflict markers.
    pub base: String,
    /// Whether the version in the record is in the column of versions (then the base is older than it).
    pub listed: bool,
}

/// How a unit is handled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitState {
    /// Declined in the record.
    Declined,
    /// Declined in this run with `--decline`.
    Declining,
    /// The condition for applying is not met (the reason).
    Excluded(String),
    /// The files inside were looked at.
    Open,
}

/// The result of a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// There is something to write, and there is no file that cannot be applied.
    Apply,
    /// There is nothing to write and no file that cannot be applied.
    Pass,
    /// There is a file that cannot be applied (that file is skipped, and the rest is applied).
    Error,
    /// Declined.
    Declined,
    /// The condition for applying is not met.
    Excluded,
}

/// The plan of each unit.
pub struct UnitPlan {
    pub name: String,
    pub state: UnitState,
    /// (path in the derived repository, handling). Only a unit whose files were looked at has it.
    pub files: Vec<(String, Action)>,
}

impl UnitPlan {
    pub fn outcome(&self) -> Outcome {
        match self.state {
            UnitState::Declined | UnitState::Declining => Outcome::Declined,
            UnitState::Excluded(_) => Outcome::Excluded,
            UnitState::Open => {
                if self.files.iter().any(|(_, action)| action.is_error()) {
                    Outcome::Error
                } else if self
                    .files
                    .iter()
                    .any(|(_, action)| action.writes() || *action == Action::Resolved)
                {
                    Outcome::Apply
                } else {
                    Outcome::Pass
                }
            }
        }
    }
}

/// The specification of units passed as arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Units to look at (all if empty).
    pub only: Vec<String>,
    /// Units to decline.
    pub decline: Vec<String>,
    /// Units to overwrite.
    pub overwrite: Vec<String>,
    /// Files to record as fixed by hand (paths in the derived repository).
    pub resolved: Vec<String>,
    /// What the user chose for files that have no base, by path (only `init` fills it). A path that is not a file
    /// with no base is left as it is.
    pub choices: BTreeMap<String, Choice>,
    /// The date put in the name of a `.orig` file when `<name>.orig` already exists (`YYYY-MM-DD`). Empty means today.
    pub date: String,
}

impl Options {
    /// Whether to look at that unit. Even when the units to look at are narrowed, the units to decline, the units to
    /// overwrite, and the units of files to record as fixed by hand are looked at (a unit named by a flag is not
    /// silently dropped).
    fn sees(&self, unit: &Unit) -> bool {
        let named = |list: &[String]| list.contains(&unit.name);
        self.only.is_empty()
            || named(&self.only)
            || named(&self.decline)
            || named(&self.overwrite)
            || self.resolved.iter().any(|rel| unit.covers(rel))
    }
}

/// Gathers here everything that can be known before writing. `--check` prints this and ends.
pub struct Plan {
    /// The version of the template.
    pub version: String,
    pub units: Vec<UnitPlan>,
    /// Paths that are in the record but not in the bundle (removed from the template. They are left in the derived
    /// repository and removed from the record).
    pub gone: Vec<String>,
    /// Units named by the record that are not in the ledger (kept in the record).
    pub unknown: Vec<String>,
    /// Whether the record file existed.
    pub record_existed: bool,
    /// The record after writing.
    pub record: Record,
    /// Whether the content of the record (applied units, declined units, files) changes. It is written only when it
    /// changes.
    pub record_changed: bool,
    /// Files the same as the current bundled version that the record newly holds or changes in this run (they are not
    /// written, but they go into the commit with the record; → docs/decisions/template.md#seed-を当てる途中で書けなくなったときは戻さず打ち直しで収束させる).
    pub adopted: Vec<String>,
    /// Edited files that are merged over another base than the version in the record (see `OlderBase`), by path.
    pub older_bases: BTreeMap<String, OlderBase>,
}

impl Plan {
    /// Whether there is a file that could not be applied.
    pub fn has_errors(&self) -> bool {
        self.units.iter().any(|unit| unit.outcome() == Outcome::Error)
    }

    /// Whether to write files of the derived repository.
    pub fn has_writes(&self) -> bool {
        self.files().any(|(_, action)| action.writes())
    }

    /// Whether `--check` returns 1 (there is any of: a file to write, a change of the record, a file that could not be
    /// applied).
    pub fn has_diff(&self) -> bool {
        self.has_writes() || self.record_changed || self.has_errors()
    }

    /// All the files that were looked at (in the order of units).
    pub fn files(&self) -> impl Iterator<Item = &(String, Action)> {
        self.units.iter().flat_map(|unit| unit.files.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::template::output::list::file_label;
    use std::collections::HashSet;

    #[test]
    fn every_handling_has_its_own_name_and_only_a_pass_is_left_out_of_the_list() {
        // Passing examples: the handlings that leave a file as it is are not listed.
        for action in [Action::Same, Action::Taken, Action::Deleted] {
            assert!(file_label(&action).is_none(), "{action:?}");
        }
        // Failing examples: everything that writes or stops a file is listed, under a name no other handling has.
        let listed = [
            Action::Place,
            Action::Stale,
            Action::Scaffold,
            Action::Overwrite,
            Action::Merge(Vec::new()),
            Action::Conflict(Vec::new(), 2),
            Action::NoBase,
            Action::LostBase,
            Action::OtherVersion { older: true },
            Action::OtherVersion { older: false },
            Action::Resolved,
            Action::OtherLanguage(Lang::ALL[0]),
            Action::Broken(Vec::new()),
            Action::Unmergeable("why".to_string()),
            Action::ReplaceKeep("a.orig".to_string()),
            Action::MergeKeep(Vec::new(), "a.orig".to_string()),
        ];
        let labels: HashSet<String> = listed.iter().filter_map(file_label).collect();
        assert_eq!(labels.len(), listed.len(), "{labels:?}");
        let names: HashSet<String> = listed.iter().map(Action::describe).collect();
        assert_eq!(names.len(), listed.len(), "{names:?}");
    }
}
