//! The part of doctor for the GitHub side: GH and GH-token. Nothing here reads c/ or t/; the helpers shared with them are
//! in common/.
//!
//! - alerts.rs is GH (Dependabot alerts and security updates of the repository, read from GitHub).
//! - latest_run.rs is the latest run of a workflow on GitHub, which token.rs reads (the one observation that depends
//!   on the network and the user's `gh`).
//! - token.rs is GH-token (the item), job.rs judges the token of each job, why.rs is the reason of the judgment, shell.rs
//!   reads the shell of a step, and workflow.rs reads the workflow by indentation (not by a YAML parser).

pub(super) mod alerts;
mod job;
pub(super) mod latest_run;
mod shell;
pub(super) mod token;
mod why;
mod workflow;
