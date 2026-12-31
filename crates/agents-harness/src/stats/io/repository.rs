//! What `harness stats` reads to tell the repositories apart: the clones next to an Organizer's clone, its tasks log, and the conversations its records name. Reads only, and claims nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::clone_place::{Here, here_of, kin_to};
use crate::events::core::record::{Body, Record};
use crate::message::io::dirs::Dirs;
use crate::records::io::files::under;
use crate::records::io::notice;
use crate::records::io::others::others;
use crate::records::io::view::view;
use crate::stats::core::report::{IssueRun, Log};
use crate::stats::core::repository::Repository;
use crate::stats::core::runs::runs_of;
use crate::tasks::io::store::{TaskLog, repos};
use crate::worker_clone::{clone_path, clones_parent, repo_name};

/// The roots of the clones: the Organizer's, the Workers' that exist next to it, and those the tasks log names (a directory that is now another repository's clone is not one of them).
fn clones(organizer_root: &Path, numbers: &[u32], runs: &[IssueRun]) -> Vec<PathBuf> {
    let organizer = repo_name(organizer_root);
    let parent = clones_parent(organizer_root);
    let mut found = BTreeSet::from([organizer_root.to_path_buf()]);
    found.extend(numbers.iter().map(|number| clone_path(parent, &organizer, *number)));
    // Asking a clone for its `origin` starts git, so each directory of a long log is asked once, and those found above are not asked at all.
    let named: BTreeSet<PathBuf> = runs
        .iter()
        .map(|run| parent.join(&run.clone))
        .filter(|dir| !found.contains(dir))
        .collect();
    let kin = kin_to(organizer_root);
    found.extend(named.into_iter().filter(|dir| !dir.join(".git").exists() || kin(dir)));
    found.into_iter().collect()
}

fn repository(
    dirs: &Dirs,
    organizer_root: &Path,
    numbers: &[u32],
    runs: &[IssueRun],
    own: BTreeSet<String>,
) -> Repository {
    let others = others(dirs, organizer_root);
    Repository {
        clones: clones(organizer_root, numbers, runs),
        theirs: others.theirs.difference(&own).cloned().collect(),
        own,
        since_ms: others.left_ms,
    }
}

/// The repository of the clone the command is typed in, its log, and the sentence that says its records are another's when they are (the log is then empty).
pub fn this_one(dirs: &Dirs, here: &Here) -> (Log, Option<String>) {
    let view = view(dirs, &here.organizer_root);
    let foreign = notice::foreign(dirs, &view, &here.place);
    let (runs, own) = if view.standing.usable() {
        let records = under(dirs, &view.key);
        (runs_of(&TaskLog::at(&records.tasks).read().0), records.conversations())
    } else {
        (Vec::new(), BTreeSet::new())
    };
    let repository = repository(dirs, &here.organizer_root, &here.numbers, &runs, own);
    (Log { repository, runs }, foreign)
}

/// Every tasks log of the machine with the repository it is of.
pub fn every_one(dirs: &Dirs) -> Vec<Log> {
    repos(dirs)
        .into_iter()
        .map(|(key, root, log)| {
            let runs = runs_of(&log.read().0);
            let own = under(dirs, &key).conversations();
            let repository = repository(dirs, &root, &here_of(&root).numbers, &runs, own);
            Log { repository, runs }
        })
        .collect()
}

/// Writes the cwd of each session line with its symbolic links resolved, as the roots of the clones are. A directory that is gone stays as written.
pub fn resolve_cwds(records: &mut [Record]) {
    let mut known: BTreeMap<String, String> = BTreeMap::new();
    for record in records {
        if let Body::Session(change) = &mut record.body {
            let resolved = known.entry(change.cwd.clone()).or_insert_with(|| {
                std::fs::canonicalize(&change.cwd)
                    .map_or_else(|_| change.cwd.clone(), |path| path.to_string_lossy().to_string())
            });
            change.cwd.clone_from(resolved);
        }
    }
}
