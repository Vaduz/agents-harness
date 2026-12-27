//! The pin that origin holds, read before upgrading (so that the upgrade does not go to a version older than origin's pin, and
//! does not make a commit that conflicts with it when origin is pulled).

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use super::GIT_TIMEOUT;
use crate::{pin, process};

/// Seconds allowed for the `git fetch` of the default branch of origin. When it does not end in time (no network, a
/// prompt that no one answers), the local `origin/<branch>` is read as it is.
const FETCH_TIMEOUT: u64 = 20;

/// The default branch of origin as the name after `origin/`: what `refs/remotes/origin/HEAD` points to, or else the
/// upstream of the current branch if it is on origin. None if neither can be found (no origin).
fn default_branch(root: &Path) -> Option<String> {
    let name = |args: &[&str]| {
        process::git::git_in(root, args, GIT_TIMEOUT)
            .filter(process::Done::success)
            .and_then(|done| done.stdout.trim().strip_prefix("origin/").map(str::to_string))
            .filter(|branch| !branch.is_empty() && branch != "HEAD")
    };
    name(&["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"])
        .or_else(|| name(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{upstream}"]))
}

/// Fetches `branch` of origin (the answer is not looked at: when it fails, the local `origin/<branch>` is read). The
/// children are stopped together on the time limit, and git never asks on a terminal.
fn fetch(root: &Path, branch: &str) {
    let root_text = root.to_string_lossy();
    let mut command = process::git::command();
    command
        .args(["-C", root_text.as_ref(), "fetch", "--quiet", "origin", branch])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    let _ = process::timed::run_prepared_group(&mut command, Duration::from_secs(FETCH_TIMEOUT));
}

/// The pinned version at `origin/<branch>` (None if there is no such ref, no pin file there, or no readable version).
fn pin_at(root: &Path, branch: &str) -> Option<String> {
    let spec = format!("origin/{branch}:{}", pin::CONF_D);
    let done = process::git::git_in(root, &["show", spec.as_str()], GIT_TIMEOUT).filter(process::Done::success)?;
    Some(pin::files::version_of(&done.stdout)).filter(|version| !version.is_empty())
}

/// If the pin on the default branch of origin is newer than `fixed`: (the branch, origin's pinned version). The default
/// branch is fetched first (the clone may not have fetched for days, and then its `origin/<branch>` does not know the new pin).
/// None when origin or its pin cannot be found (the upgrade goes on as before), and when origin's pin is not newer.
pub(super) fn newer_pin(root: &Path, fixed: &str) -> Option<(String, String)> {
    newer_pin_on(root, default_branch(root)?, fixed)
}

/// `newer_pin` for a default branch the caller has already resolved (the PR flow resolves it with the rule `harness tasks` and the guard use,
/// which does not fall back to the upstream of the current branch: that is the Issue's branch in a Worker's clone).
pub(super) fn newer_pin_on(root: &Path, branch: String, fixed: &str) -> Option<(String, String)> {
    fetch(root, &branch);
    let theirs = pin_at(root, &branch)?;
    pin::version::newer(&theirs, fixed).then_some((branch, theirs))
}
