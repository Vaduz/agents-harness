//! The phases of `workers add` and `workers remove`: the moment, and who the commands are run for.

use std::path::Path;

use super::Ctx;
use crate::phases::core::plan::Context;
use crate::phases::core::spec::Phase;

/// Which of the two operations.
#[derive(Clone, Copy)]
pub enum Moment {
    Add,
    Remove,
}

/// The context of the phase for the Worker `number` whose clone is `clone`: the commands run in that clone, from the settings at HEAD of the Organizer's clone (`ctx.root`).
pub fn phase_context(moment: Moment, ctx: &Ctx, clone: &Path, number: u32) -> Context {
    Context {
        phase: match moment {
            Moment::Add => Phase::WorkerAdd,
            Moment::Remove => Phase::WorkerRemove,
        },
        clone: clone.to_path_buf(),
        settings_root: ctx.root.clone(),
        worker: Some(number),
        issue: None,
        budget_seconds: None,
    }
}
