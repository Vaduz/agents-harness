//! The settings of the phases, read from what is committed at HEAD (→ docs/decisions/phases.md#回す定義は-head-に-commit-した設定のものだけにする).

use std::path::Path;

use crate::config::committed::section_at;
use crate::config::load::CONFIG_REL;
use crate::phases::core::spec::{Settings, parse};

/// The settings of the phases that HEAD of the clone at `root` holds, or the reason they cannot be read. A working tree that never mentions `phase` has nothing to run, so git is not started then (a start of a
/// session stays as quick as it was: the work tree only ever says less than HEAD in that case, and less is never run).
pub fn read(root: &Path) -> Result<Settings, String> {
    let written = std::fs::read_to_string(root.join(CONFIG_REL)).unwrap_or_default();
    if !written.contains("phase") {
        return Ok(Settings::default());
    }
    section_at(root, "phase").map(|section| parse(&section))
}

/// The same without the quick path: what HEAD holds, as `harness phases list` shows it.
pub fn read_committed(root: &Path) -> Result<Settings, String> {
    section_at(root, "phase").map(|section| parse(&section))
}

#[cfg(test)]
mod tests;
