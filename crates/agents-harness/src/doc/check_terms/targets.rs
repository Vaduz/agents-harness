//! How the files to check are chosen: all the targets (no argument), the named files, or the .md files going into the
//! commit.

use std::path::Path;

use crate::config::value::Value;
use crate::doc::{common, exemptions};
use crate::process;

/// The targets when no file is named: all tracked .md files minus `[docs.exempt]`, `[docs.exempt_dirs]`,
/// `[docs.terms_exempt_dirs]` and the delivered files.
pub(super) fn terms_targets(values: &[(String, Value)]) -> Vec<String> {
    let keep = common::not_exempt(&[], &exemptions::keys(values, "TERMS_EXEMPT_DIRS"));
    let mut targets: Vec<String> = common::target_docs(values)
        .into_iter()
        .filter(|path| keep(path))
        .collect();
    targets.sort();
    targets
}

/// The .md files going into the commit (added, copied, modified, renamed). None if git cannot read the index.
pub(super) fn staged_markdown(root: &Path) -> Option<Vec<String>> {
    let done = process::git::git(
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--diff-filter=ACMR",
            "--",
            "*.md",
        ],
        root,
        10,
    )?;
    if !done.success() {
        return None;
    }
    Some(
        done.stdout
            .split('\0')
            .filter(|name| !name.trim().is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// How the files to check are chosen.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Select {
    /// All the targets (no argument).
    All,
    /// The named files, which do not go through the exemption tables.
    Named(Vec<String>),
    /// The .md files going into the commit that are among the targets.
    Staged,
}
