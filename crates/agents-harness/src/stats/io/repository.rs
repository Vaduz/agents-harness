//! What `harness stats` reads to tell the repositories apart: the clones next to an Organizer's clone, its tasks log, and the conversations its records name. Reads only, and claims nothing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::clone_place::{Here, here_of};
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

/// The roots of the clones: the Organizer's, the Workers' that exist next to it, and those the tasks log names that are gone (a directory that is now another git clone is not one of them).
fn clones(organizer_root: &Path, numbers: &[u32], runs: &[IssueRun]) -> Vec<PathBuf> {
    let organizer = repo_name(organizer_root);
    let parent = clones_parent(organizer_root);
    let mut found = BTreeSet::from([organizer_root.to_path_buf()]);
    found.extend(numbers.iter().map(|number| clone_path(parent, &organizer, *number)));
    found.extend(
        runs.iter()
            .map(|run| parent.join(&run.clone))
            .filter(|dir| !dir.join(".git").exists()),
    );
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
