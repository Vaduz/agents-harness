//! Decision table for the translation of delivered documents
//! (→ docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める). It holds failing examples and
//! passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! - The content delivered in the settings' language, the record's `language`, `sync --check`, and the doctor C33 and
//!   the reference to the setup method (`refs.setup`). It builds a git clone in a temporary directory and launches sync
//!   and doctor of the built executable (mise is not used). The files that have translations are taken from this
//!   repository's mapping table (`src/agents_harness/locales/en/sections.toml`)
//!   (→ docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める).
//! - The development subcommand translations. It is launched on a temporary clone in the form of the harness repository
//!   and on this repository's clone.
//!
//! The rules for copying and checking themselves are held by the unit tests of src/i18n/sections.rs,
//! src/i18n/refs.rs, src/delivery/rewrite/references.rs and the children of src/devtools/translations/.
//!
//! The cases are in the files under tests/translations/, one file for each subject: `delivered_language` (the content delivered
//! in the settings' language) and `translations` (the development subcommand). Cargo builds the test executable `translations`
//! from this file alone, so the files below are modules of it, not executables of their own.

mod common;

// The files are under tests/translations/ (a `mod` in this file would look for them in tests/).
#[path = "translations"]
mod cases {
    mod delivered_language;
    mod translations;
}
