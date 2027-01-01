//! The one place that reads the working tree for the decisions of this directory (→
//! docs/decisions/guard.md#guard-の判定は-io-を持たず作業ツリーの事実を判定の前に-1-か所で読む).
//!
//! `read()` runs once per Bash call, after the command is split and before any decision, and returns the facts that
//! the decisions of the `git` and `dev_server` modules take from `Guard::facts`. Reading is limited to what the command
//! can reach (`git::wants_sequence`, `git::wants_owner`), the same condition the decisions use to look at a fact. This
//! guard runs at every Bash call, so a fact no decision will look at is not read, and git is started only for a
//! `git checkout` / `git restore` under a `[guard] db_owner_marker`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::common::{Facts, Guard, OwnerMarker, PushFact, Sequence};
use super::publish::{self, Published};
use super::{git, push};
use crate::{config, private_names, process};

const SEQUENCE_MARKERS: &[&str] = &[
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "rebase-merge",
    "rebase-apply",
];

/// Reads the facts the decisions on `segs` (the segments after prefixes are stripped) will ask for.
pub fn read(guard: &Guard, segs: &[Vec<String>], plan: Option<&publish::Plan>, override_ok: bool) -> Facts {
    let mut facts = Facts::default();
    if let Some(plan) = plan {
        facts.set_published(published(plan));
    }
    for seg in segs {
        if git::wants_sequence(guard, seg, override_ok) {
            let dir = git::git_c_dir(seg);
            let state = sequence(&guard.cwd, dir.as_deref());
            facts.set_sequence(dir, state);
        }
        if facts.owner().is_none() && git::wants_owner(guard, seg) {
            facts.set_owner(owner_marker(&guard.text("DB_OWNER_MARKER")));
        }
        if push::wants_push(seg, override_ok) {
            let dir = git::git_c_dir(seg);
            let fact = push_fact(&guard.cwd, dir.as_deref());
            facts.set_push(dir, fact);
        }
    }
    facts
}

/// The list of the machine, and the files whose content the command sends (none without a list).
fn published(plan: &publish::Plan) -> Published {
    let names = private_names::load();
    let files = match names {
        Ok(private_names::List::Names(_)) => plan.files().into_iter().map(|file| {
            let content = content(&file.path);
            (file, content)
        }),
        _ => {
            return Published {
                names,
                files: Vec::new(),
            };
        }
    };
    let files = files.collect();
    Published { names, files }
}

/// The text of a regular file of at most 1 MiB (GitHub refuses a longer body). A pipe or a device is not opened.
fn content(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > 1 << 20 {
        return None;
    }
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Python's `pathlib.Path(text).expanduser().resolve()` (resolves even a nonexistent path; the existing part follows
/// symlinks).
fn resolve_lenient(text: &str) -> Option<PathBuf> {
    let expanded = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            PathBuf::from(format!("{}{rest}", env::var("HOME").unwrap_or_default()))
        }
        _ => PathBuf::from(text),
    };
    config::repo_root::resolve(&expanded)
}

/// The actual .git (it also follows the form where `.git` is a file, pointing to a gitdir).
///
/// If `git -C <dir>` is given, that one is looked at. Only when it is not given is the project used as the base. If
/// the two were not distinguished, the decision would be inverted. If the project is in the middle of a rebase, commits
/// in unrelated repos would pass through, and conversely, even when another clone is in the middle of a merge, a
/// pathspec would be required and the user would be stuck (git itself refuses a partial commit, so that commit could
/// not be made).
///
/// If there is no `-C` either, it walks upward from the cwd of that Bash call (so that `cd <dir> && git commit` or a
/// run from a subdirectory does not go and look at the project's `.git`). If it looked at only one level without
/// walking upward, a commit made while in `web/` would not find `.git`, and the whole decision would pass through.
///
/// git is not started for this (reading the directory is enough).
fn git_dir(cwd: &str, c_dir: Option<&str>) -> Option<PathBuf> {
    let target = c_dir
        .filter(|dir| !dir.is_empty())
        .map(str::to_string)
        .or_else(|| Some(cwd.to_string()).filter(|cwd| !cwd.is_empty()))
        .or_else(|| env::var("CLAUDE_PROJECT_DIR").ok().filter(|dir| !dir.is_empty()))
        .or_else(|| env::current_dir().ok().map(|dir| dir.to_string_lossy().to_string()))?;
    let start = resolve_lenient(&target)?;
    for candidate in start.ancestors() {
        let dot = candidate.join(".git");
        if dot.is_dir() {
            return Some(dot);
        }
        if dot.is_file() {
            let line = fs::read_to_string(&dot).ok()?.trim().to_string();
            return line.strip_prefix("gitdir:").map(|rest| PathBuf::from(rest.trim()));
        }
    }
    None
}

/// Whether a merge / rebase / cherry-pick / revert is in progress in the clone of `git -C <c_dir>` (the cwd of the call
/// without `-C`).
fn sequence(cwd: &str, c_dir: Option<&str>) -> Sequence {
    match git_dir(cwd, c_dir) {
        None => Sequence::Unknown,
        Some(dir) if SEQUENCE_MARKERS.iter().any(|name| dir.join(name).exists()) => Sequence::Mid,
        Some(_) => Sequence::Idle,
    }
}

/// What the clone of `git -C <c_dir>` (the cwd of the call without `-C`) says about a push: whether pushes to its default branch are stopped (its committed `[tasks] flow` is `pr`, and it is a Worker's clone, or the session is a cloud session
/// and the clone has the settings file committed: there a repository is cloned alone and so never counts as a Worker's, and one without the file is in no flow), its branch, and its default branch. Anything that cannot be read leaves the
/// clone unguarded (the guard stops an accident; it is not a boundary).
fn push_fact(cwd: &str, c_dir: Option<&str>) -> PushFact {
    let target = c_dir
        .filter(|dir| !dir.is_empty())
        .map(str::to_string)
        .or_else(|| Some(cwd.to_string()).filter(|cwd| !cwd.is_empty()))
        .or_else(|| env::var("CLAUDE_PROJECT_DIR").ok().filter(|dir| !dir.is_empty()));
    let Some(start) = target.as_deref().and_then(resolve_lenient) else {
        return PushFact::default();
    };
    let Some(top) = process::git::git(&["rev-parse", "--show-toplevel"], &start, 5)
        .filter(process::Done::success)
        .map(|done| PathBuf::from(done.stdout.trim()))
    else {
        return PushFact::default();
    };
    let worker = matches!(
        crate::clone_place::here_of(&top).place,
        crate::worker_clone::Place::Worker { .. }
    );
    let pr = crate::tasks::io::github::committed_setting(&top)
        .is_ok_and(|setting| setting.flow == crate::tasks::core::flow::Flow::Pr);
    let cloud = crate::pin::mise::in_cloud_session();
    PushFact {
        guarded: pr && (worker || (cloud && crate::config::committed::has_committed_settings(&top))),
        cloud,
        branch: crate::tasks::io::github::current_branch(&top),
        default_branch: crate::tasks::io::github::default_branch(&top).ok(),
    }
}

/// The marker is <git-common-dir>/<marker_name>, and it records the working tree it belongs to as `repoRoot` (the
/// location is independent for each clone). `marker_name` is not empty here (`git::wants_owner`).
fn owner_marker(marker_name: &str) -> OwnerMarker {
    let root = config::repo_root::root();
    let Some(done) = process::git::git(&["rev-parse", "--git-common-dir"], root, 5) else {
        return OwnerMarker::GitUnavailable;
    };
    if !done.success() {
        return OwnerMarker::GitFailed;
    }
    let marker = root.join(done.stdout.trim()).join(marker_name);
    if !marker.is_file() {
        return OwnerMarker::Missing;
    }
    let Some(data) = fs::read_to_string(&marker)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return OwnerMarker::Unreadable;
    };
    let Some(object) = data.as_object() else {
        return OwnerMarker::Unreadable;
    };
    let recorded = match object.get("repoRoot") {
        None => String::new(),
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(_) => return OwnerMarker::Unreadable,
    };
    let here = resolve_lenient(&root.to_string_lossy());
    let same_tree = resolve_lenient(&recorded).is_some_and(|recorded| Some(recorded) == here);
    OwnerMarker::Recorded { same_tree }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("worktree-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sequence_reads_the_markers_of_the_tree_walking_upward() {
        let root = temp_dir("sequence");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("web/sub")).unwrap();
        let sub = root.join("web/sub");
        let sub = sub.to_str().unwrap();
        assert_eq!(sequence(sub, None), Sequence::Idle);
        fs::write(root.join(".git/MERGE_HEAD"), "0").unwrap();
        assert_eq!(sequence(sub, None), Sequence::Mid);
        // `-C` wins over the cwd.
        let other = temp_dir("sequence-other");
        fs::create_dir_all(other.join(".git")).unwrap();
        assert_eq!(sequence(sub, other.to_str()), Sequence::Idle);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&other);
    }

    #[test]
    fn sequence_follows_a_gitdir_file() {
        let root = temp_dir("gitfile");
        let real = root.join("real-git");
        fs::create_dir_all(&real).unwrap();
        fs::create_dir_all(root.join("linked")).unwrap();
        fs::write(root.join("linked/.git"), format!("gitdir: {}\n", real.display())).unwrap();
        let linked = root.join("linked");
        assert_eq!(sequence(linked.to_str().unwrap(), None), Sequence::Idle);
        fs::create_dir_all(real.join("rebase-merge")).unwrap();
        assert_eq!(sequence(linked.to_str().unwrap(), None), Sequence::Mid);
        let _ = fs::remove_dir_all(&root);
    }
}
