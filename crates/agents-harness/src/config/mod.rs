//! The only place that reads the settings (`.config/agent-harness.toml`), and the root of the target repository (→
//! src/agents_harness/docs/configuration.md#設定ファイル).
//!
//! Both the blocking side (`Guard::cfg` in `crates/agents-harness/src/hooks/guard/common.rs`) and the non-blocking side
//! (`crates/agents-harness/src/hooks/util.rs`) read repository-specific values only through here. The settings file is
//! data only, not code (reading it has no side effects).
//!
//! The root of the target repository is also decided only in this module (`repo_root`), and the reading rules (a key
//! that is not written takes its default, a value of the wrong type falls back to it and is added to `warning()`, and a
//! missing or broken file runs everything with defaults) are in `load` and `coerce`. The source of truth for the list of
//! keys and the values when not written is `defaults`.
//!
//! The files, by what changes together:
//!
//! - `repo_root` — the root of the target repository, and whether it is the harness repository.
//! - `load` — reading the settings file once, and the problems found while reading (`warning()`).
//! - `notice` — the line a subcommand writes when the file cannot be read, and the mark that keeps it to one.
//! - `paths` — the TOML path of each name in `defaults` (the correspondence table).
//! - `commented` — the keys that have no line in a settings file (T09 of doctor, and the test of the template seeds).
//! - `coerce` — returning a value read from TOML to the type of the default.
//! - `other` — one section of another repository's settings, as written (the watch serves every repository).
//! - `section` — the values of one section, and whether it was written.
//! - `typed` — typed reads of a section's values (`flag`, `text`, `strings`, …).
//! - `audit` — unknown keys and gaps in the correspondence table (T02 of doctor).
//! - `template` — the all-commented settings template that init places.
//! - `defaults` — the list of keys and the values when not written. `value` — the value type.
//!
//! The callers name the child directly. This file does not re-export.

pub mod audit;
pub mod coerce;
pub mod commented;
pub mod committed;
pub mod defaults;
pub mod load;
pub mod notice;
pub mod other;
pub mod paths;
pub mod repo_root;
#[cfg(test)]
mod repo_settings;
pub mod section;
pub mod template;
pub mod typed;
pub mod value;
