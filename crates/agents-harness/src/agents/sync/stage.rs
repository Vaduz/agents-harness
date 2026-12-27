//! What sync stages: the paths to stage, `git add` in the index of the clone, and what `sync --to` saw before it handed over to
//! the sync of the pinned version.

use std::collections::HashSet;
use std::path::Path;

use super::plan::Plan;
use crate::delivery::{self, list::Ledger};
use crate::pyshlex::quote;
use crate::{git_status, msg, pin, process};

/// Time to wait for git (seconds).
const GIT_TIMEOUT: u64 = 60;

/// One `git add -- <path>` line (continued across lines when long). Paths are quoted so that they are safe for the shell.
pub fn stage_command(paths: &[String]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut line = "git add --".to_string();
    for rel in paths {
        let word = quote(rel);
        if line.chars().count() + 1 + word.chars().count() > 100 {
            lines.push(format!("{line} \\"));
            line = "  ".to_string();
        }
        line = if line.trim().is_empty() {
            format!("  {word}")
        } else {
            format!("{line} {word}")
        };
    }
    lines.push(line);
    lines.join("\n")
}

/// Of the records (the version pin file and conf.d), those with uncommitted changes (those for which git status prints
/// something).
///
/// `sync --to` and init rewrite conf.d and the pin file and launch the sync of the pinned version as a separate process, so
/// what was rewritten is observed from the git state. Empty if git cannot be read.
pub fn uncommitted_records(root: &Path) -> Vec<String> {
    // Every file, not `.config/` for a directory that is not tracked yet; `-z` so that no name is quoted.
    let args = [&git_status::STATUS_ALL[..], &["-z", "--", pin::PATH, pin::CONF_D]].concat();
    let Some(done) = process::git::git_in(root, &args, GIT_TIMEOUT).filter(process::Done::success) else {
        return Vec::new();
    };
    let found: HashSet<String> = git_status::parse_nul(&done.stdout)
        .iter()
        .flat_map(git_status::Entry::paths)
        .map(str::to_string)
        .collect();
    [pin::PATH, pin::CONF_D]
        .into_iter()
        .filter(|rel| found.contains(*rel) || found.iter().any(|path| path.starts_with(rel)))
        .map(str::to_string)
        .collect()
}

/// Tracked paths (including those removed from the working tree). Names that cannot be read are replaced with the
/// replacement character.
fn tracked_paths(root: &Path) -> Vec<String> {
    process::git::ls_files(root, &["-z"], &[], GIT_TIMEOUT).map_or_else(Vec::new, |done| {
        done.stdout
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect()
    })
}

/// The paths the plan touches, with a location delivered as a whole tree combined into one entry per tree, and the pin file when
/// the record changes. Not filtered by what exists, so it can be built before anything is written (`init --dry` lists it).
pub fn planned_paths(ledger: &Ledger, plan: &Plan) -> Vec<String> {
    let trees = delivery::list::delivered_trees(ledger);
    let mut wanted: Vec<String> = Vec::new();
    let touched = plan
        .delete
        .iter()
        .chain(&plan.create)
        .chain(plan.overwrite.iter().map(|item| &item.rel))
        .chain(&plan.symlink)
        .chain(plan.merge.iter().map(|item| &item.rel));
    for rel in touched {
        let tree = trees
            .iter()
            .find(|tree| rel == *tree || rel.starts_with(&format!("{tree}/")));
        wanted.push(tree.unwrap_or(rel).clone());
    }
    if plan.record_changed {
        wanted.push(pin::PATH.to_string());
    }
    wanted
}

/// The paths to stage (`planned_paths()` of what was written).
///
/// Paths that `git add` would refuse (absent and untracked) are not listed. The records (the version pin file and conf.d)
/// are listed when they were rewritten and also when they have uncommitted changes (`uncommitted_records()`).
pub fn stage_paths(root: &Path, ledger: &Ledger, plan: &Plan) -> Vec<String> {
    let mut wanted = planned_paths(ledger, plan);
    wanted.extend(uncommitted_records(root));
    stageable(root, wanted)
}

/// `wanted` without duplicates and without the paths that `git add` would refuse (absent and untracked).
fn stageable(root: &Path, wanted: Vec<String>) -> Vec<String> {
    let tracked: HashSet<String> = tracked_paths(root).into_iter().collect();
    let mut seen = HashSet::new();
    wanted
        .into_iter()
        .filter(|rel| seen.insert(rel.clone()))
        .filter(|rel| {
            let target = root.join(rel);
            target.exists()
                || std::fs::symlink_metadata(&target).is_ok()
                || tracked.contains(rel)
                || tracked.iter().any(|path| path.starts_with(&format!("{rel}/")))
        })
        .collect()
}

/// What `sync --to` saw before it handed over to the sync of the pinned version, to tell afterwards what that sync wrote.
pub struct BeforeHandover {
    /// The `delivered` of the record before the hand-over (what was delivered before, so that the deleted paths are known).
    record: Vec<String>,
    /// The content before the hand-over of the files that a sync may only touch in part (the version pin file and the files merged
    /// into), `None` for a file that was absent.
    watched: Vec<(String, Option<Vec<u8>>)>,
}

impl BeforeHandover {
    /// Reads the record and the content of the watched files (the files merged into are the ones this version's list names).
    pub fn read(root: &Path) -> BeforeHandover {
        let record = super::plan::record::read_record(root)
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut rels = vec![pin::PATH.to_string()];
        if let Ok(ledger) = delivery::list::ledger() {
            rels.extend(ledger.merge.iter().map(|merge| merge.to.clone()));
        }
        let watched = rels
            .into_iter()
            .map(|rel| {
                let bytes = std::fs::read(root.join(&rel)).ok();
                (rel, bytes)
            })
            .collect();
        BeforeHandover { record, watched }
    }

    /// The paths to stage after `sync --to` handed over to the sync of the pinned version, which may be an older version that
    /// does not stage by itself: the `delivered` of the records before and after the hand-over (so that the deleted files are included), conf.d, and
    /// the watched files whose content changed. A watched file that the sync did not write is not named, so an edit of the user
    /// in it stays unstaged. The code that wrote them is not this version's, so the plan is not at hand.
    pub fn paths_to_stage(&self, root: &Path) -> Vec<String> {
        let after = super::plan::record::read_record(root)
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut wanted: Vec<String> = self.record.iter().chain(&after).cloned().collect();
        wanted.push(pin::CONF_D.to_string());
        for (rel, was) in &self.watched {
            if std::fs::read(root.join(rel)).ok() != *was {
                wanted.push(rel.clone());
            }
        }
        stageable(root, wanted)
    }
}

/// Stages `paths` in the index of the clone, naming each path (never `-A` or `.`, so nothing outside the caller is touched; the
/// paths are taken literally, so a name with `*` or `:` does not widen the match). It does not commit. Returns the number of
/// files that are staged under those paths afterwards, or the reason `git add` failed (git may then have staged some of the
/// paths). Shared by init and a sync run by hand.
pub fn stage_in_index(root: &Path, paths: &[String]) -> Result<usize, String> {
    // With no path, `git diff --cached` would count the whole index.
    if paths.is_empty() {
        return Ok(0);
    }
    let run = |head: &[&'static str]| {
        let mut args: Vec<&str> = vec!["--literal-pathspecs"];
        args.extend_from_slice(head);
        args.push("--");
        args.extend(paths.iter().map(String::as_str));
        process::git::git_in(root, &args, GIT_TIMEOUT)
    };
    match run(&["add"]) {
        None => Err(msg!(
            "sync.stage_no_git",
            "git を起動できないか、{seconds} 秒で終わらなかった",
            seconds = GIT_TIMEOUT
        )),
        Some(done) if !done.success() => Err(done.stderr.trim().lines().next().unwrap_or_default().to_string()),
        Some(_) => Ok(staged_count(root, paths).unwrap_or(paths.len())),
    }
}

/// The number of files that are staged under `paths` now (None if git cannot be read). The paths are taken literally.
pub fn staged_count(root: &Path, paths: &[String]) -> Option<usize> {
    if paths.is_empty() {
        return Some(0);
    }
    let mut args: Vec<&str> = vec!["--literal-pathspecs", "diff", "--cached", "--name-only", "-z", "--"];
    args.extend(paths.iter().map(String::as_str));
    process::git::git_in(root, &args, GIT_TIMEOUT)
        .filter(process::Done::success)
        .map(|done| done.stdout.split('\0').filter(|name| !name.is_empty()).count())
}

/// The paths that a sync run without `--check` would stage, from the plan before anything is written (sorted, without
/// duplicates): `planned_paths()` and the records that have uncommitted changes.
pub fn paths_to_stage(root: &Path, ledger: &Ledger, plan: &Plan) -> Vec<String> {
    let mut wanted = planned_paths(ledger, plan);
    wanted.extend(uncommitted_records(root));
    wanted.sort();
    wanted.dedup();
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::plan::Overwrite;
    use crate::githooks;
    use crate::i18n::Lang;

    // Passing example: a file whose content differs and a file whose executable bit only differs are both planned for
    // staging, in the order of the list. Failing example: a file with no difference is not in the plan, so it is not planned.
    #[test]
    fn planned_paths_include_both_kinds_of_overwrite() {
        let ledger = Ledger {
            deliver: Vec::new(),
            symlink: Vec::new(),
            executable: Vec::new(),
            merge: Vec::new(),
            switch: Vec::new(),
        };
        let plan = Plan {
            delete: Vec::new(),
            unsafe_paths: Vec::new(),
            overwrite: vec![Overwrite::content("a.md"), Overwrite::mode_only("run.sh")],
            create: Vec::new(),
            symlink: Vec::new(),
            blocked: Vec::new(),
            merge: Vec::new(),
            stray: Vec::new(),
            kept_seeds: Vec::new(),
            record: Vec::new(),
            record_changed: false,
            language: Lang::Ja,
            language_changed: false,
            hooks_path: githooks::State::Set,
            hooks_path_reason: String::new(),
        };
        assert_eq!(
            planned_paths(&ledger, &plan),
            vec!["a.md".to_string(), "run.sh".to_string()]
        );
    }

    // The records that are not tracked yet are found also when the settings hide untracked files and their directories are
    // new; a tree without them gives none.
    #[test]
    fn untracked_records_are_found_whatever_the_git_settings_say() {
        let dir = crate::tempdir::TempDir::new("stage-records-").unwrap();
        git(&dir.path, &["init", "-q"]);
        git(&dir.path, &["config", "status.showUntrackedFiles", "no"]);
        assert_eq!(uncommitted_records(&dir.path), Vec::<String>::new());
        for rel in [pin::PATH, pin::CONF_D] {
            let path = dir.path.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x\n").unwrap();
        }
        assert_eq!(uncommitted_records(&dir.path), [pin::PATH, pin::CONF_D]);
    }

    fn git(root: &Path, args: &[&str]) {
        let mut full = vec![
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ];
        full.extend_from_slice(args);
        let done = process::git::git_in(root, &full, GIT_TIMEOUT).expect("git");
        assert!(done.success(), "git {args:?}: {}", done.stderr);
    }

    // Which of the records have uncommitted changes. A staged rename from one record to the other (`R  old -> new` in the newline form) touches both: the reader returned
    // the one string `old -> new`, which only matched the old side, so the record it was renamed to was missing. A rename from or to a path outside the records is not
    // a rename under their pathspec (git shows `D` or `A`), and nothing changes there.
    #[test]
    fn a_staged_rename_between_the_records_names_both_of_them() {
        let dir = crate::tempdir::TempDir::new("agents-harness-stage-").unwrap();
        let root = dir.path.canonicalize().unwrap();
        git(&root, &["init", "-q", "."]);
        for rel in [pin::PATH, "other.txt"] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x\n").unwrap();
        }
        git(&root, &["add", "--", pin::PATH, "other.txt"]);
        git(&root, &["commit", "-q", "-m", "one", "--", pin::PATH, "other.txt"]);
        assert!(uncommitted_records(&root).is_empty());
        // Failing example's neighbour: an edit of one record names only that record.
        std::fs::write(root.join(pin::PATH), "y\n").unwrap();
        assert_eq!(uncommitted_records(&root), vec![pin::PATH.to_string()]);
        git(&root, &["checkout", "-q", "--", pin::PATH]);
        // A path outside the records renamed into a record: only that record, because git shows it as `A` under the pathspec.
        std::fs::create_dir_all(root.join(pin::CONF_D).parent().unwrap()).unwrap();
        git(&root, &["mv", "other.txt", pin::CONF_D]);
        assert_eq!(uncommitted_records(&root), vec![pin::CONF_D.to_string()]);
        git(&root, &["reset", "-q", "--", "other.txt", pin::CONF_D]);
        std::fs::remove_file(root.join(pin::CONF_D)).unwrap_or_default();
        git(&root, &["checkout", "-q", "--", "other.txt"]);
        // The rename between the two records names both.
        git(&root, &["mv", pin::PATH, pin::CONF_D]);
        assert_eq!(
            uncommitted_records(&root),
            vec![pin::PATH.to_string(), pin::CONF_D.to_string()]
        );
    }
}
