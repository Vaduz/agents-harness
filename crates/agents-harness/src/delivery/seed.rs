//! The single place that reads the seed list (the `paths` of the units in `src/agents_harness/harness-template.toml`).
//!
//! A seed is something the harness places the first time and the derived repository then grows. The harness repository
//! keeps its contents in the bundled location, and keeps the list and past versions in the template ledger
//! (→ docs/adr/0003-bundle-template-seeds-in-harness.md#決定). The ledger is read by
//! `delivery::template_ledger`. What is read is the ledger of the target clone (inside the package in the harness
//! repository); it is not delivered to derived repositories, so there the list is empty.

use std::fs;
use std::path::Path;

use super::template_ledger;
use crate::config;

/// The seed list (relative to the repository root; an entry ending in `/` is a directory). The `paths` of the ledger's
/// units, in the order of the units. Empty when the ledger is missing or unreadable (the list is unknown, so nothing is
/// asserted).
pub fn seed(root: &Path) -> Vec<String> {
    load(root).map_or_default(|ledger| ledger.units.into_iter().flat_map(|unit| unit.paths).collect())
}

/// The seed files (the keys of the ledger's column of versions of the original, `[history.ja]`; paths in the derived
/// repository). The files inside the directories of the units' `paths`, listed one by one. Empty when the ledger is
/// missing or unreadable.
pub fn seed_files(root: &Path) -> Vec<String> {
    load(root).map_or_default(|ledger| {
        ledger
            .rows(template_ledger::ORIGINAL)
            .iter()
            .map(|(rel, _)| rel.clone())
            .collect()
    })
}

/// Reads the ledger of the target clone. None when it is missing or unreadable.
fn load(root: &Path) -> Option<template_ledger::ledger::Ledger> {
    fs::read_to_string(config::repo_root::ledger_path(template_ledger::ledger::LEDGER, root))
        .ok()
        .and_then(|text| template_ledger::ledger::parse_ledger(&text).ok())
}

/// Whether a repository-relative path is a seed. An entry ending in `/` is a directory and includes what is inside it.
pub fn is_seed(rel: &str, root: &Path) -> bool {
    seed(root).iter().any(|entry| {
        if entry.ends_with('/') {
            rel == entry.trim_end_matches('/') || rel.starts_with(entry.as_str())
        } else {
            rel == entry
        }
    })
}
