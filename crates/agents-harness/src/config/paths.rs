//! The correspondence between the TOML paths of a section and the names in `defaults`.
//!
//! The source of truth for the list of keys and the values when not written is `defaults`. This file only says where a
//! name is written in TOML, for a section that has nesting.

use super::defaults::Defaults;

/// "TOML path → name" of a section that has nesting.
const ADVISORY_PATHS: &[(&str, &str)] = &[
    ("ledger_dir", "LEDGER_DIR"),
    ("noise_prefixes", "NOISE_PREFIXES"),
    ("tmp_notice", "TMP_NOTICE"),
    ("role_notice", "ROLE_NOTICE"),
    ("doc_hint", "DOC_HINT"),
    ("format.command", "FORMAT_COMMAND"),
    ("format.extensions", "FORMAT_EXTENSIONS"),
    ("format.ignore_path", "FORMAT_IGNORE_PATH"),
    ("format.timeout_seconds", "FORMAT_TIMEOUT_SECONDS"),
    ("lint.command", "LINT_COMMAND"),
    ("lint.extensions", "LINT_EXTENSIONS"),
    ("lint.max_files", "MAX_LINT_FILES"),
];
const GIT_PATHS: &[(&str, &str)] = &[
    ("forbid_add_all", "FORBID_ADD_ALL"),
    ("require_commit_pathspec", "REQUIRE_COMMIT_PATHSPEC"),
    ("forbid_force_push", "FORBID_FORCE_PUSH"),
    ("forbid_no_verify", "FORBID_NO_VERIFY"),
    ("forbid_delete_push", "FORBID_DELETE_PUSH"),
    ("forbid_temp_index", "FORBID_TEMP_INDEX"),
    ("pre_commit.enabled", "PRE_COMMIT_ENABLED"),
    ("pre_commit.provider", "PRE_COMMIT_PROVIDER"),
    ("pre_commit.steps", "PRE_COMMIT_STEPS"),
    ("pre_commit.parallel", "PRE_COMMIT_PARALLEL"),
    ("pre_commit.key_check", "PRE_COMMIT_KEY_CHECK"),
    ("pre_commit.key_check_allow", "PRE_COMMIT_KEY_CHECK_ALLOW"),
];
const SIZE_PATHS: &[(&str, &str)] = &[
    ("enabled", "ENABLED"),
    ("file_lines", "FILE_LINES"),
    ("function_lines", "FUNCTION_LINES"),
    ("arguments", "ARGUMENTS"),
    ("exempt", "EXEMPT"),
    ("rust.file_lines", "RUST_FILE_LINES"),
    ("rust.function_lines", "RUST_FUNCTION_LINES"),
    ("rust.arguments", "RUST_ARGUMENTS"),
    ("rust.args", "RUST_ARGS"),
    ("typescript.file_lines", "TYPESCRIPT_FILE_LINES"),
    ("typescript.function_lines", "TYPESCRIPT_FUNCTION_LINES"),
    ("typescript.arguments", "TYPESCRIPT_ARGUMENTS"),
    ("typescript.args", "TYPESCRIPT_ARGS"),
];
/// Keys that take the 3 values true / false / "auto" (`<section>.<TOML path>`).
pub const TRISTATE_PATHS: &[&str] = &["node.enabled"];

/// "TOML path → name" of that section. For a section without nesting, the lowercase of the name is the TOML key as it
/// is.
pub fn paths_for(section: &str, defaults: &Defaults) -> Vec<(String, String)> {
    let explicit = match section {
        "advisory" => Some(ADVISORY_PATHS),
        "git" => Some(GIT_PATHS),
        "size" => Some(SIZE_PATHS),
        _ => None,
    };
    match explicit {
        Some(paths) => paths
            .iter()
            .map(|(path, name)| (path.to_string(), name.to_string()))
            .collect(),
        None => defaults
            .iter()
            .map(|(name, _)| (name.to_lowercase(), name.to_string()))
            .collect(),
    }
}

/// Takes one from nested tables with a key of the form `a.b`.
pub(crate) fn dig<'a>(table: &'a toml::Table, path: &str) -> Option<&'a toml::Value> {
    let mut parts = path.split('.');
    let mut node = table.get(parts.next()?)?;
    for part in parts {
        node = node.as_table()?.get(part)?;
    }
    Some(node)
}
