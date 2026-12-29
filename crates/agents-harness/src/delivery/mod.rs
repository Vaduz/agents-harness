//! What the harness delivers to a derived repository, and how a clone is matched against it (→
//! docs/distribution.md#派生リポジトリが持つもの).
//!
//! This file holds the part that two or more children use: how the files inside a delivered location are counted. The rest
//! is in the children, one per meaning space.
//!
//! - `list`: the list of delivered files and its expansion into the files to deliver.
//! - `required`: the kinds that delivered files always include, declared apart from the list, and matching them against
//!   the clone.
//! - `retired`: what the harness no longer delivers.
//! - `retired_seeds`: the seeds that left the ledger's units, and the versions their copies had.
//! - `rewrite`: the rules that rewrite the mentions inside delivered `.md` files (→
//!   docs/decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える).
//! - `seed`, `template_ledger`, `tree`: the seeds, the ledger of the form that bundles them, and the working tree of the
//!   derived repository.

pub mod list;
pub mod required;
pub mod retired;
pub mod retired_seeds;
pub mod rewrite;
pub mod seed;
pub mod template_ledger;
pub mod tree;

use crate::data;

/// Sort key for paths (compares the sequences of the parts split on `/`).
fn path_key(path: &str) -> Vec<&str> {
    path.split('/').collect()
}

/// Whether a directory or file name inside a delivered location is excluded (`__pycache__`, a name starting with a dot).
fn skipped_name(name: &str) -> bool {
    name == "__pycache__" || name.starts_with('.')
}

/// Whether to exclude a file inside a delivered location (`__pycache__`, names starting with a dot, `.pyc`).
pub(crate) fn skipped(rel: &str) -> bool {
    rel.split('/').any(skipped_name) || rel.ends_with(".pyc")
}

/// The files inside a bundled location (path in the package; the trailing `/` may be omitted) (relative to the
/// location; in the order of `path_key`).
fn walk_bundled(base: &str) -> Vec<String> {
    let prefix = format!("{}/", base.trim_end_matches('/'));
    let mut out: Vec<String> = data::files()
        .into_iter()
        .filter_map(|(path, _)| path.strip_prefix(&prefix).map(str::to_string))
        .filter(|rel| !skipped(rel))
        .collect();
    out.sort_by(|a, b| path_key(a).cmp(&path_key(b)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_order_follows_parts() {
        let mut paths = vec!["a-c", "a/b"];
        paths.sort_by(|a, b| path_key(a).cmp(&path_key(b)));
        assert_eq!(paths, vec!["a/b", "a-c"]);
    }
}
