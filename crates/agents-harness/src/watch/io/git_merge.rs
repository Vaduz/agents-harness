//! The one git call of the clone group that writes the working tree: the merge, and what is undone when it fails. The rule that matters is that **only a merge the watch itself started
//! is ever undone**, because someone else may be in the middle of one in the same clone.
//!
//! How git 2.43.0 ends, measured in throwaway repositories (→ docs/decisions/architecture.md#watch-が戻すのは自分が始めた-merge-だけで他の操作の途中の-clone-には-pull-しない):
//! exit 2 means local changes were in the way; exit 1 that it ran and failed, which leaves a `MERGE_HEAD`. **Exit 128 says neither**: git answers it when it does not start (a
//! merge, a cherry-pick, or unmerged files are in the way), and also when it has written the merge and then cannot commit it (a signature that fails, a ref that cannot be
//! updated). After a fast-forward that cannot update the ref, the incoming files are staged and there is no `MERGE_HEAD`. An exit of 1 also happens when another git holds
//! `index.lock`: the `MERGE_HEAD` is written and the index is not, and whatever the other one stages afterwards would be thrown away by `git merge --abort`. The exit code of
//! `git merge --abort` does not say what it did either (it can restore everything and answer 1), so what is left is read instead.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::watch::io::git::{MERGE, TryGit, run_git, try_git, try_with};

/// What is left behind by a merge that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Undone {
    /// The merge had written the index and the working tree, and was aborted.
    Aborted,
    /// The index is as it was before the merge, and no `MERGE_HEAD` of ours is left (one written before the index was is forgotten with `--quit`).
    NothingToUndo,
    /// The index cannot be shown to be as it was before, and there is no `MERGE_HEAD` of ours to undo it by. Nothing was done; a person has to look.
    IndexChanged,
    /// A `MERGE_HEAD` of the commit we asked for is still there, because it could not be told whose it is or what the index holds, or because git could not undo it. A
    /// person has to look.
    Left,
}

/// A merge that did not happen: git's own words, and what became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeFailure {
    pub output: String,
    pub undone: Undone,
}

/// The index as `git ls-files -s` lists it: for each path, one `<mode> <blob> <stage>` per entry.
type Index = BTreeMap<String, Vec<String>>;

/// A merge that was tried and failed, before anything is undone.
pub struct Failed {
    /// The commit that was asked for, when it could be read and no merge was in progress before: the only case where anything may be undone.
    ours: Option<String>,
    before: Option<Index>,
    merged: TryGit,
}

/// Merges `commit` (a name or a commit id). A fast-forward where possible, a merge commit where the histories diverged: a checkout that carries local commits of its own is an
/// ordinary situation. **Not an observation**: only the apply side calls it.
pub fn merge(root: &Path, commit: &str) -> Result<(), MergeFailure> {
    attempt(root, commit).map_err(|failed| roll_back(root, &failed))
}

/// The merge itself, remembering what it takes to judge afterwards what it changed.
pub fn attempt(root: &Path, commit: &str) -> Result<(), Box<Failed>> {
    let ours = match merge_head(root) {
        Some(_) => None,
        None => resolve(root, commit),
    };
    let before = index(root);
    let merged = try_with(root, &["merge", "--no-edit", commit], false, MERGE);
    if merged.ok {
        return Ok(());
    }
    Err(Box::new(Failed { ours, before, merged }))
}

/// Undoes what [`attempt`] left, and only that. `--abort` puts the index and the working tree back, so it is used only when every change of the index is what this
/// merge writes; a merge that never wrote the index is forgotten with `--quit`, which touches neither. When neither can be told, nothing is done.
pub fn roll_back(root: &Path, failed: &Failed) -> MergeFailure {
    let undone = undo(root, failed);
    MergeFailure {
        output: failed.merged.out.trim().to_string(),
        undone,
    }
}

fn undo(root: &Path, failed: &Failed) -> Undone {
    let after = index(root);
    let readings = failed.before.as_ref().zip(after.as_ref());
    let unchanged = readings.is_some_and(|(before, after)| before == after);
    let not_ours = if unchanged {
        Undone::NothingToUndo
    } else {
        Undone::IndexChanged
    };
    // 1 is git's "ran and failed", 128 may be that too (see the head of this file), and no code at all is our time limit.
    let Some(ours) = &failed.ours else {
        return not_ours;
    };
    if !matches!(failed.merged.code, Some(1 | 128) | None) || merge_head(root).as_ref() != Some(ours) {
        return not_ours;
    }
    let Some((before, after)) = readings else {
        return Undone::Left;
    };
    // With 128 git may not have started at all, and then what is there is someone else's: an index it did not change and one left unmerged are both theirs to keep.
    let maybe_refused = failed.merged.code == Some(128);
    let (how, done) = if unchanged {
        if maybe_refused {
            return Undone::Left;
        }
        ("--quit", Undone::NothingToUndo)
    } else if !(maybe_refused && after.values().flatten().any(|entry| !entry.ends_with(" 0")))
        && written_by_merge(root, ours, before, after)
    {
        ("--abort", Undone::Aborted)
    } else {
        return Undone::Left;
    };
    // Judged by what is there afterwards: `--abort` can restore everything and still answer with a failure.
    let _ = try_git(root, &["merge", how]);
    if merge_head(root).is_none() && index(root).as_ref() == Some(before) {
        done
    } else {
        Undone::Left
    }
}

/// Whether every path that differs between the two readings of the index is one the merge of `theirs` writes: left unmerged, or an incoming path holding what `theirs` holds
/// (or, where the clone changed it too, whatever the two were merged into).
fn written_by_merge(root: &Path, theirs: &str, before: &Index, after: &Index) -> bool {
    let range = |from_to: String| -> Option<BTreeSet<String>> {
        let names = run_git(root, &["diff", "--name-only", "--no-renames", "-z", &from_to]).ok()?;
        Some(split_nul(&names).map(str::to_string).collect())
    };
    let (Some(incoming), Some(local), Some(tree)) = (
        range(format!("HEAD...{theirs}")),
        range(format!("{theirs}...HEAD")),
        tree_of(root, theirs),
    ) else {
        return false;
    };
    before
        .keys()
        .chain(after.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .all(|path| {
            let entries = after.get(path).map_or(&[][..], Vec::as_slice);
            if entries.iter().any(|entry| !entry.ends_with(" 0")) {
                return true;
            }
            let now = entries.first().and_then(|entry| entry.strip_suffix(" 0"));
            incoming.contains(path) && (local.contains(path) || now == tree.get(path).map(String::as_str))
        })
}

fn split_nul(text: &str) -> impl Iterator<Item = &str> {
    text.split('\0').filter(|part| !part.is_empty())
}

fn index(root: &Path) -> Option<Index> {
    let listed = run_git(root, &["ls-files", "-s", "-z"]).ok()?;
    let mut index = Index::new();
    for record in split_nul(&listed) {
        let (entry, path) = record.split_once('\t')?;
        index.entry(path.to_string()).or_default().push(entry.to_string());
    }
    Some(index)
}

/// The files of a commit, as `<mode> <blob>` by path.
fn tree_of(root: &Path, commit: &str) -> Option<BTreeMap<String, String>> {
    let listed = run_git(root, &["ls-tree", "-r", "-z", "--full-tree", commit]).ok()?;
    split_nul(&listed)
        .map(|record| {
            let (entry, path) = record.split_once('\t')?;
            let mut words = entry.split(' ');
            let (mode, _kind, blob) = (words.next()?, words.next()?, words.next()?);
            Some((path.to_string(), format!("{mode} {blob}")))
        })
        .collect()
}

fn resolve(root: &Path, name: &str) -> Option<String> {
    let name = format!("{name}^{{commit}}");
    let done = try_git(root, &["rev-parse", "-q", "--verify", &name]);
    done.ok.then(|| done.stdout.trim().to_string())
}

fn merge_head(root: &Path) -> Option<String> {
    resolve(root, "MERGE_HEAD")
}

/// A git operation someone has started in the clone and not finished. The watch does not pull while there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Merge,
    CherryPick,
    Revert,
    /// A series of cherry-picks or reverts, between two of its commits.
    Sequencer,
    Am,
    /// Files with conflicts left, with none of the above (a `git stash pop` that conflicted).
    Unmerged,
    /// git could not say, so the clone is not taken to be free.
    Unreadable,
}

/// The operation in progress in `root`, or None. The state files are asked for by name through `git rev-parse --git-path`, so a linked worktree, whose are elsewhere,
/// is read right too. A rebase is not looked for: it detaches HEAD, and the branch check stops the pull first.
pub fn operation_in_progress(root: &Path) -> Option<Operation> {
    const STATES: [(&str, Operation); 5] = [
        ("MERGE_HEAD", Operation::Merge),
        ("CHERRY_PICK_HEAD", Operation::CherryPick),
        ("REVERT_HEAD", Operation::Revert),
        ("sequencer", Operation::Sequencer),
        ("rebase-apply", Operation::Am),
    ];
    let mut args = vec!["rev-parse"];
    for (name, _) in &STATES {
        args.extend(["--git-path", name]);
    }
    let Ok(paths) = run_git(root, &args) else {
        return Some(Operation::Unreadable);
    };
    let found = paths
        .lines()
        .zip(STATES)
        .find(|(path, _)| root.join(path).exists())
        .map(|(_, (_, operation))| operation);
    if found.is_some() {
        return found;
    }
    match run_git(root, &["ls-files", "-u", "-z"]) {
        Ok(unmerged) => (!unmerged.is_empty()).then_some(Operation::Unmerged),
        Err(_) => Some(Operation::Unreadable),
    }
}

#[cfg(test)]
mod tests;
