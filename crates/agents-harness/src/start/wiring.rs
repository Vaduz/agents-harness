//! The wiring of the guard at launch: stopping when it is ignored by a `.gitignore`, finding the existing Worker clones that lack it, and telling whether a repository is ready to launch (→ docs/decisions/restart.md#init-と-start-は-gitignore-に無視されたハーネスの配線を見つけて止める).
//!
//! The wiring is the settings of Claude (`.claude/settings.json`) and the links of the hosts (`.claude/skills`, `.codex/hooks.json`). A Worker clone without it runs without the hook of the guard and without
//! the permission rules, and nothing in the pane says so. Only the wiring that the Organizer's clone has is asked of a Worker clone, so a repository that does not use a host is not stopped for it.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::Setup;
use crate::delivery::{self, required};
use crate::launch::role_rel;
use crate::msg;
use crate::role;

/// The wiring paths that `root` has, from the root of the clone.
fn wiring_in(root: &Path) -> Vec<String> {
    required::LINKS
        .iter()
        .map(|(path, _)| *path)
        .chain(required::MERGED.iter().map(|(path, _)| *path))
        .filter(|path| root.join(path).symlink_metadata().is_ok())
        .map(str::to_string)
        .collect()
}

/// The text that stops the launch because a `.gitignore` ignores the wiring that exists in `root`, or None. Not asked in the harness repository (its wiring is its own), nor when git cannot answer.
pub(super) fn ignored_stop(root: &Path) -> Option<String> {
    if crate::config::repo_root::declares_harness(root) {
        return None;
    }
    let ledger = delivery::list::ledger().ok()?;
    let found = crate::ignored::blocked(root, &ledger, true);
    (!found.is_empty()).then(|| crate::ignored::report(&found, "harness start"))
}

/// The existing Worker clones of `setup` that lack some of the wiring that the Organizer's clone has, with the wiring they lack. A clone that does not exist yet is not looked at (it is prepared from origin,
/// and looked at again after that).
pub(super) fn lacking(setup: &Setup) -> Vec<(PathBuf, Vec<String>)> {
    let wiring = wiring_in(setup.root);
    setup
        .workers
        .iter()
        .chain(setup.added.iter().map(|(_, clone)| clone))
        .filter(|clone| clone.is_dir())
        .filter_map(|clone| {
            let missing: Vec<String> = wiring
                .iter()
                .filter(|path| clone.join(path).symlink_metadata().is_err())
                .cloned()
                .collect();
            (!missing.is_empty()).then(|| (clone.clone(), missing))
        })
        .collect()
}

/// Prints why the launch stops for the clones that lack the wiring, and how to fix it.
pub(super) fn stop_without(lacking: &[(PathBuf, Vec<String>)]) {
    let _ = std::io::stdout().flush();
    eprintln!(
        "{}",
        msg!(
            "start.without_wiring",
            "設定ファイル（guard の hook と許可のルール）を持たない clone があるので、tmux を起動しない。起動すると、その Worker は guard の hook も許可のルールも無しで動く"
        )
    );
    for (clone, paths) in lacking {
        eprintln!(
            "{}",
            msg!(
                "start.without_wiring_clone",
                "  {clone}（{paths}）",
                clone = clone.display(),
                paths = paths.join(&super::uncommitted::list_separator())
            )
        );
    }
    eprintln!(
        "{}",
        msg!(
            "start.without_wiring_fix",
            "直し方: その clone のセッションか人が、その clone で git pull --ff-only を実行する（harness start は他の clone のワーキングツリーを変更しない）。origin に設定ファイルがまだ無ければ、先にこの clone で commit して push する"
        )
    );
}

/// Whether `root` has what a launch needs after `harness init` ended with a failure: the layout, the role prompts, the wiring, and the wiring is not ignored. Then the failure is one that does not concern the launch
/// (a seed that conflicts, for one).
pub(super) fn ready(root: &Path, layout_rel: &str) -> bool {
    let wiring: Vec<&str> = required::LINKS
        .iter()
        .map(|(path, _)| *path)
        .chain(required::MERGED.iter().map(|(path, _)| *path))
        .collect();
    let present = |path: &str| root.join(path).symlink_metadata().is_ok();
    let files = [
        layout_rel.to_string(),
        role_rel(role::ORGANIZER, root),
        role_rel(role::WORKER, root),
    ];
    files.iter().all(|path| present(path)) && wiring.iter().all(|path| present(path)) && ignored_stop(root).is_none()
}

#[cfg(test)]
mod tests;
