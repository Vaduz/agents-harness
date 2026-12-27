//! The plan (`Plan`): everything that is known before writing. The children hold the stages that build it and print it.
//!
//! `--check` prints the plan and ends. init uses the same plan and output. A caller names a child itself
//! (`plan::diff::plan_sync`, `plan::render::render`).
//!
//! - `record`: the record of what was delivered before (reading it, the one to write, and whether it differs).
//! - `paths`: paths in the clone (whether a path may be deleted, symlinks in a parent, the files in a delivery location).
//! - `diff`: building the plan (`plan_sync()`): comparing the delivered files and symlinks with the clone.
//! - `render`: the first-stage output of the plan (`render()`).

pub mod diff;
mod paths;
pub mod record;
pub mod render;
pub mod seeds;

use super::merge::Merged;
use crate::githooks;
use crate::i18n::Lang;

/// A file to overwrite: its path, and whether the content is the same and only the executable bit differs. Keeping the
/// distinction in the entry means it cannot disagree with the list of files to overwrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overwrite {
    pub rel: String,
    pub mode_only: bool,
}

impl Overwrite {
    /// An entry whose content differs (the executable bit may differ too).
    pub fn content(rel: impl Into<String>) -> Self {
        Overwrite {
            rel: rel.into(),
            mode_only: false,
        }
    }

    /// An entry whose content is the same and only the executable bit differs.
    pub fn mode_only(rel: impl Into<String>) -> Self {
        Overwrite {
            rel: rel.into(),
            mode_only: true,
        }
    }
}

/// What is known before writing.
pub struct Plan {
    /// Files delivered before and not delivered by this version (only those that exist).
    pub delete: Vec<String>,
    /// Paths that are in the record but not in a form that may be deleted.
    pub unsafe_paths: Vec<String>,
    /// Files whose content or executable bit differs. Each says whether only the executable bit differs.
    pub overwrite: Vec<Overwrite>,
    /// Files missing from the working tree.
    pub create: Vec<String>,
    /// Symlinks to create or create again.
    pub symlink: Vec<String>,
    /// Files not written because a real file is there or a symlink sits in a parent.
    pub blocked: Vec<String>,
    /// Files of which only some keys are merged (in the order of the list).
    pub merge: Vec<Merged>,
    /// Files in a delivery location that are in neither the record nor the list (not deleted).
    pub stray: Vec<String>,
    /// Copies of seeds that left the ledger's units and were edited (not deleted; reported with the managed file).
    pub kept_seeds: Vec<String>,
    /// The record to write (what this version delivers).
    pub record: Vec<String>,
    pub record_changed: bool,
    /// The language of the delivered documents (`[language] repository` in the settings).
    pub language: Lang,
    /// Whether to write the `language` line of the record (the line is absent, or its value differs from `language`).
    pub language_changed: bool,
    pub hooks_path: githooks::State,
    pub hooks_path_reason: String,
}

impl Plan {
    /// Whether there is anything to write (including repointing core.hooksPath). sync and init decide whether to write
    /// by this.
    pub fn has_diff(&self) -> bool {
        self.delivered_diff() || self.hooks_path == githooks::State::Write
    }

    /// Whether the delivered files, symlinks, merged keys, or record disagree with this version. The exit code of
    /// `--check` is decided by this.
    ///
    /// core.hooksPath is a per-clone git setting and is not part of the clone (a new clone always has it unset). It is
    /// a separate fact from whether what was delivered matches the version (check T10), and whether it is pointed is
    /// seen by check C12. If it were counted, `--check` would always give 1 in a new clone and in a CI checkout
    /// (→ docs/decisions/sync.md#sync---check-の終了コードは届けたファイルの差だけで決める). The repointing is left in the display.
    pub fn delivered_diff(&self) -> bool {
        !(self.delete.is_empty()
            && self.overwrite.is_empty()
            && self.create.is_empty()
            && self.symlink.is_empty()
            && self.blocked.is_empty()
            && self.merge.is_empty())
            || self.record_changed
            || self.language_changed
    }
}
