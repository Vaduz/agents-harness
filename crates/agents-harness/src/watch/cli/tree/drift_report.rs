//! What the clone group says about a server whose build is older than HEAD. Split from `report` (the events of a fetch, a refusal, a dry run, and a pull) because it is a different subject:
//! it follows from `drift`, not from anything arriving.

use crate::msg;
use crate::watch::cli::tree::drift::Drift;
use crate::watch::cli::tree::report::{Said, detail, short};
use crate::watch::core::types::event::Mark;

/// How many changed paths are named for each server of a drift.
const MAX_DRIFT_PATHS_SHOWN: usize = 5;

/// HEAD moved by a route other than the watch's own pull (a pull by hand, a commit in the clone), and these servers run a build that lacks what changed. `prefixed` is for a run
/// that only says it (`--once`, `--dry-run`): it says what **would** be rebuilt.
pub fn drifted(drift: &Drift, prefixed: bool) -> Vec<Said> {
    let ids = drift
        .stale
        .iter()
        .map(|stale| stale.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let head = msg!(
        "watch.tree.drifted",
        "pull の外で HEAD が進み、build に入っていない変更がある → {ids} を build し直して再起動する（{head}）",
        ids = ids,
        head = short(&drift.head)
    );
    let head = if prefixed {
        format!("{} {head}", msg!("watch.tree.dry_run_mark", "（dry-run）"))
    } else {
        head
    };
    let mut said = vec![(Mark::Change, head, None)];
    for stale in &drift.stale {
        match &stale.paths {
            None => said.push(detail(msg!(
                "watch.tree.drift_base_gone",
                "{id}: build の元の commit {base} がリポジトリに無い",
                id = stale.id,
                base = short(&stale.base)
            ))),
            Some(paths) => {
                said.push(detail(msg!(
                    "watch.tree.drift_since",
                    "{id}: {base} 以後に {count} file が変わった",
                    id = stale.id,
                    base = short(&stale.base),
                    count = paths.len()
                )));
                said.extend(
                    paths
                        .iter()
                        .take(MAX_DRIFT_PATHS_SHOWN)
                        .map(|path| detail(format!("  {path}"))),
                );
                let rest = paths.len().saturating_sub(MAX_DRIFT_PATHS_SHOWN);
                if rest > 0 {
                    said.push(detail(msg!(
                        "watch.tree.more_files",
                        "... あと {count} file",
                        count = rest
                    )));
                }
            }
        }
    }
    said
}
