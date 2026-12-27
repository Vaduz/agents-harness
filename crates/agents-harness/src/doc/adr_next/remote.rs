//! The ADR numbers that the default branch of origin already carries, as this clone last saw it (the remote-tracking
//! ref; nothing is fetched). A number that a clone elsewhere committed and pushed is not on the disk of this clone until
//! it pulls, and the reservations do not show it when they were made in another temporary directory or were removed, so the
//! next number must not be taken from the disk and the reservations alone.

use std::path::Path;

use super::numbers::adr_number_of;
use crate::doc::common;
use crate::process;

/// The seconds given to each git call.
const TIMEOUT: u64 = 30;

/// The remote-tracking ref of the default branch of origin: what `refs/remotes/origin/HEAD` points at, or else
/// `refs/remotes/origin/main` or `refs/remotes/origin/master` if one of them exists. None if there is none.
fn default_ref(root: &Path) -> Option<String> {
    let run = |args: &[&str]| {
        process::git::git(args, root, TIMEOUT)
            .filter(process::Done::success)
            .map(|done| done.stdout.trim().to_string())
            .filter(|out| !out.is_empty())
    };
    if let Some(target) = run(&["symbolic-ref", "-q", "refs/remotes/origin/HEAD"]) {
        return Some(target);
    }
    ["refs/remotes/origin/main", "refs/remotes/origin/master"]
        .into_iter()
        .find(|name| run(&["rev-parse", "--verify", "-q", name]).is_some())
        .map(str::to_string)
}

/// The ADR numbers in `adr_dir` on the default branch of origin. Empty if there is no such branch, `adr_dir` is outside the
/// clone, or git cannot be run.
pub(super) fn remote_numbers(adr_dir: &Path) -> Vec<u32> {
    let root = common::root();
    let Ok(relative) = adr_dir.strip_prefix(root) else {
        return Vec::new();
    };
    let Some(reference) = default_ref(root) else {
        return Vec::new();
    };
    let place = format!("{}/", relative.display());
    let Some(done) = process::git::git(
        &["ls-tree", "--name-only", "-z", &reference, "--", &place],
        root,
        TIMEOUT,
    )
    .filter(process::Done::success) else {
        return Vec::new();
    };
    done.stdout
        .split('\0')
        .filter_map(|path| path.rsplit('/').next())
        .filter_map(adr_number_of)
        .collect()
}
