//! Pinning the version, and the location of the pinned version (→ docs/package.md#rust-の実行ファイルの形).
//!
//! The tool name is the github backend (`github:Vaduz/agents-harness`). The location is the directory that `mise where` returns,
//! and the executable is the harness directly under it (the github backend places the top level of the tar.gz as it is).
//! Whether the location is usable is judged by the executable in the location and the answer of its `--version`.
//!
//! This file holds the names of the files the harness writes and of the tool, which more than one of the children below read and which many callers read. A caller names a child itself
//! (`pin::mise::where_place`, `pin::version::tag_form`).
//!
//! - `files`: the two files the harness writes, the record of the list delivered last time and the version pin in conf.d (their leading comments, reading, writing).
//! - `version`: the form of a version (the tag name), and comparing versions.
//! - `mise`: starting mise, and looking up and installing the pinned version with it.
//! - `exe`: executables (looked up from PATH, the one in a location, the one running now) and their version.
//! - `handover`: handing a command over to the clone's bootstrap when the executable found by name is not the one the clone calls for.
//! - `launch_gate`: refusing to open a Worker pane in a clone whose pin is older than the release that has the handover.

use crate::data;

pub mod exe;
pub mod files;
pub mod handover;
pub mod launch_gate;
pub mod mise;
pub mod version;

/// The record of the list delivered last time (relative to the root).
pub const PATH: &str = ".agents/harness/harness-pin.toml";
pub const DELIVERED: &str = "delivered";
/// The language of the delivered documents (delivered in the value of `[language] repository` in the settings. sync writes it every time → docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める).
pub const LANGUAGE: &str = "language";
/// The version pin (mise's project settings. Relative to the root).
pub const CONF_D: &str = ".config/mise/conf.d/agents-harness.toml";
/// The tool name (held fixed by the package. Only the version is read from conf.d).
pub const TOOL: &str = concat!("github:", data::repository!());
/// The distribution name (the package name shown in the answer of version and in `--version`).
pub const DIST: &str = "agents-harness";
