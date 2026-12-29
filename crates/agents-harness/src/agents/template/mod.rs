//! `template`.
//!
//! The split is as follows. This file holds only what two or more children use (`APPLY_SINCE`, `list_separator`).
//!
//! - `command` — the subcommand `template apply`: the description, the arguments, and the body (`main`, and
//!   `write_and_report`, which `install` also calls).
//! - `ready` — what stops before applying (`ready`), and the plan without the checks (`prepare`, which `init` calls).
//! - `source` — reads the bundled template (the ledger and the contents of the seeds) from the running executable.
//! - `project_name` — the name of the project that goes into the heading of the README the template places.
//! - `plan` — for each unit, sorts the files into place, pass, overwrite because only outdated, three-way merge, and
//!   skip (it writes nothing). Its children hold the handling of a file, the units, and the record.
//! - `merge3` — the three-way merge (`git merge-file`) and how the base is chosen.
//! - `settings_merge` — the merge of the two settings files by their headings and keys, after a conflict (text only:
//!   no git and no files).
//! - `output` — the output of the list, what was done, and what to do next, and the writes that follow the plan
//!   (including the record). Its children are `list`, `report`, and `write`.
//! - `place` — the locations under `tmp/` that are written to, and the date in their names.
//! - `git` — git reads, child processes, and temporary directories.
//!
//! What other layers use is `pub` in the child that holds it, and they name the child directly (nothing is exported again
//! from here). `ready::prepare` and `output::write::apply` return Err for the paths where a file cannot be read or
//! written; init prints it and stops with 1.
//!
//! `git` is opened up inside the crate. The developer subcommand that builds the template ledger
//! (`devtools::template_ledger`) uses the same part for git reads. Blob names are computed by the crate's `blob`, which
//! the ledger (`delivery::template_ledger`) also uses.

pub mod command;
pub(crate) mod git;
mod merge3;
pub mod output;
pub mod place;
pub mod plan;
mod project_name;
pub mod ready;
mod settings_merge;
pub mod source;
pub mod withheld;

use crate::msg;

/// The first version that has `template apply`. In a clone pinned to an earlier version, there is no way to run
/// template apply from the bootstrap of the pinned version (v1.0.x delivers bootstrap under the previous name, and the
/// template of v1.1.0 has only bootstrap and merge).
pub const APPLY_SINCE: &str = "v1.2.0";

/// The separator of a list (in the display language).
fn list_separator() -> String {
    msg!("template.list_separator", "・")
}
