//! The helpers that the T group (t/), the C group (c/), the GH group (gh/), and the node checks (node.rs) of doctor
//! share. Each file below holds one kind of helper, and a caller names the file it uses.
//!
//! - spawn.rs: how an external process is started and read (`run`, `run_with`, `tracked`, `own_command`), and the timeout that
//!   a unit test forces on every process.
//! - cell.rs: how the value of a cell, the reason a cell is not checked, and the words put in evidence are written
//!   (`verdict`, `timed_out_cell`, `shown`).
//! - draft.rs: what an item builds up while it makes its row: the conditions, the evidence, and the sentences of the remediation
//!   (`Draft`, with `put_not_checked` and `put_timed_out`).
//! - seed.rs: what the harness delivers and what the template places (`is_delivered`, `absent_template_files`, `seed_placer`,
//!   `seed_fetch_hint`).
//! - install.rs: where the pinned version is installed and why it cannot be launched (`harness_install`, `env_remediation`,
//!   `bootstrap_missing`, `run_placed`).
//! - settings.rs: the configuration values and the section of the configuration file written in evidence (`config_section`,
//!   `docs_disabled_reason`, `value_json`, `docs_settings`, `section`).
//! - cases.rs: the decision tables of an item (`Cases`).
//!
//! This file keeps what two or more of them read: where the clone is (`root`) and whether it is the harness repository
//! (`is_harness`). A group's own item functions and the helpers only that group reads stay in the group's directory;
//! nothing here may read t/, c/, or gh/. The latest run of a workflow on GitHub is in gh/latest_run.rs for that reason: only
//! the GH group reads it.

use std::path::Path;

use crate::config;

pub(super) mod cases;
pub(super) mod cell;
pub(super) mod draft;
pub(super) mod install;
pub(super) mod seed;
pub(super) mod settings;
pub(super) mod spawn;

/// The root of the target clone.
pub fn root() -> &'static Path {
    config::repo_root::root()
}

/// Whether this is the harness repository (identified by `[package] name` in crates/agents-harness/Cargo.toml.
/// `config::repo_root::declares_harness`).
pub fn is_harness() -> bool {
    config::repo_root::declares_harness(root())
}
