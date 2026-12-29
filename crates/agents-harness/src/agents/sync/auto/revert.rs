//! Putting a clone back to its state before the upgrade when the commit could not be made (→
//! docs/decisions/sync.md#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない).
//!
//! Before the upgrading sync runs, `Snapshot::take` keeps the tree of the index (`git write-tree`) and the paths of the whole clone that
//! have uncommitted changes. `revert` puts the paths the upgrade touched (`touched`) back from that tree:
//! - a path that was clean before (the normal case: the files the harness touches were checked to be clean) goes back in both the index and the
//!   working tree; a file the upgrade created and the tree does not have is removed (and the directories it leaves empty);
//! - a path that already had uncommitted changes before the upgrade (a file the new version newly delivers, where the user had a file of
//!   their own) goes back only in the index (undoing the upgrade's `git add`), and its working tree is not touched.
//!
//! The mise installation of the new version is not put back. Every git call shares one budget (`REVERT_LIMIT`), because after a
//! commit that was stopped at the deadline only the time reserved for the installation is left in the hook.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use super::GIT_TIMEOUT;
use super::last_line;
use super::touched::changed;
use crate::{msg, process};

/// Seconds that all the git calls of `revert` share (they run after the deadline, in the time kept for the installation).
pub(super) const REVERT_LIMIT: u64 = 15;

/// What is kept before the upgrading sync runs: the tree of the index, and the paths of the whole clone with uncommitted
/// changes. `tree` is None when the index has no tree (for example unmerged entries); `revert` then reads `HEAD`.
pub(super) struct Snapshot {
    tree: Option<String>,
    dirty: BTreeSet<String>,
}

impl Snapshot {
    pub(super) fn take(root: &Path) -> Snapshot {
        let tree = process::git::git_in(root, &["write-tree"], GIT_TIMEOUT)
            .filter(process::Done::success)
            .map(|done| done.stdout.trim().to_string())
            .filter(|tree| !tree.is_empty());
        let dirty = changed(root, &[".".to_string()]).into_iter().collect();
        Snapshot { tree, dirty }
    }
}

/// How the revert ended.
pub(super) enum Reverted {
    /// The paths the upgrade touched are back. `kept` are the paths that had uncommitted changes before the upgrade, whose working tree was not touched.
    Done { kept: Vec<String> },
    /// Paths still have changes (`left`), and `why` is the last line of the first git call that failed.
    Failed { left: Vec<String>, why: String },
}

/// The remaining seconds of a budget that ends at `end` (1 second at least, so that a call is still made).
fn remaining(end: Instant) -> u64 {
    end.saturating_duration_since(Instant::now()).as_secs().max(1)
}

/// Removes the file the upgrade created, and the directories that this leaves empty (never the root of the clone itself).
fn remove_created(root: &Path, rel: &str) {
    let path = root.join(rel);
    if fs::symlink_metadata(&path).is_err() {
        return;
    }
    let _ = fs::remove_file(&path);
    let mut dir = path.parent();
    while let Some(parent) = dir.filter(|parent| *parent != root && parent.starts_with(root)) {
        if fs::remove_dir(parent).is_err() {
            break;
        }
        dir = parent.parent();
    }
}

/// Puts `touched` back (see the head of this file). Returns how it ended; `Failed` means the caller keeps the old
/// behavior (leave the files staged, record it, and say so).
pub(super) fn revert(root: &Path, touched: &[String], snapshot: &Snapshot) -> Reverted {
    let end = Instant::now() + Duration::from_secs(REVERT_LIMIT);
    let source = snapshot.tree.as_deref().unwrap_or("HEAD");
    let mut first_failure: Option<String> = None;
    let mut run = |args: &[&str]| -> bool {
        let mut full = vec!["--literal-pathspecs"];
        full.extend_from_slice(args);
        match process::git::git_in(root, &full, remaining(end)) {
            Some(done) if done.success() => true,
            Some(done) => {
                first_failure.get_or_insert_with(|| last_line(&format!("{}{}", done.stdout, done.stderr)));
                false
            }
            None => {
                first_failure.get_or_insert_with(|| msg!("sync.auto.unknown", "不明"));
                false
            }
        }
    };
    // The paths the source (the saved tree) has. A path it does not have is a file the upgrade created.
    let mut listing = vec![
        "--literal-pathspecs",
        "ls-tree",
        "-r",
        "-z",
        "--name-only",
        source,
        "--",
    ];
    listing.extend(touched.iter().map(String::as_str));
    let known: Option<BTreeSet<String>> = process::git::git_in(root, &listing, remaining(end))
        .filter(process::Done::success)
        .map(|done| {
            done.stdout
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_string)
                .collect()
        });
    let Some(known) = known else {
        return Reverted::Failed {
            left: touched.to_vec(),
            why: msg!("sync.auto.revert_listing", "git ls-tree できなかった"),
        };
    };
    let part = |in_source: bool, kept: bool| -> Vec<&str> {
        touched
            .iter()
            .filter(|path| known.contains(*path) == in_source && snapshot.dirty.contains(*path) == kept)
            .map(String::as_str)
            .collect()
    };
    let source_arg = format!("--source={source}");
    for (paths, scope) in [(part(true, false), "--worktree"), (part(true, true), "")] {
        if paths.is_empty() {
            continue;
        }
        let mut args = vec!["restore", source_arg.as_str(), "--staged"];
        if !scope.is_empty() {
            args.push(scope);
        }
        args.push("--");
        args.extend(paths);
        run(&args);
    }
    let (created_mine, created_kept) = (part(false, false), part(false, true));
    let unstage: Vec<&str> = created_mine.iter().chain(&created_kept).copied().collect();
    if !unstage.is_empty() {
        let mut args = vec!["rm", "-q", "-f", "--cached", "--ignore-unmatch", "--"];
        args.extend(unstage);
        run(&args);
    }
    for path in &created_mine {
        remove_created(root, path);
    }
    let kept: Vec<String> = touched
        .iter()
        .filter(|path| snapshot.dirty.contains(*path))
        .cloned()
        .collect();
    let mine: Vec<String> = touched.iter().filter(|path| !kept.contains(path)).cloned().collect();
    let left = changed(root, &mine);
    if left.is_empty() {
        Reverted::Done { kept }
    } else {
        Reverted::Failed {
            left,
            why: first_failure.unwrap_or_else(|| msg!("sync.auto.revert_left", "戻した後も変更が残った")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::auto::fixture::{Repo, SHOWN, far};
    use crate::agents::sync::auto::update::{update, upgrade_unless_origin_is_newer};
    use crate::agents::sync::auto::{Synced, Upgrade};
    use crate::i18n::Lang;
    use crate::pin;

    /// The file the upgrade stand-in newly delivers (listed in the record of what was delivered).
    const NEW_FILE: &str = ".agents/harness/docs/new.md";

    /// The upgrading sync stand-in that does what a real upgrade does to the files: it rewrites the pin, deletes a delivered file, delivers
    /// a new one under a new directory, and lists them in the record. With `own` the new file is left as it is (the user had a file there).
    fn upgrade_files(own: bool) -> impl Fn(&Path, &str) -> Synced {
        move |root, latest| {
            Repo::bump(root, latest);
            let _ = fs::remove_file(root.join(".agents/hooks.json"));
            if !own {
                fs::create_dir_all(root.join(".agents/harness/docs")).unwrap();
                fs::write(root.join(NEW_FILE), "届けた\n").unwrap();
            }
            fs::write(root.join(pin::PATH), format!("delivered = [\n  \"{NEW_FILE}\",\n]\n")).unwrap();
            Synced::Exited(0, String::new())
        }
    }

    /// Everything a person can see of the state of a clone: the status with untracked files, the unstaged diff, and the staged diff.
    fn state(repo: &Repo) -> (String, String, String) {
        (
            repo.git(&["status", "--porcelain", "-z", "--untracked-files=all"]),
            repo.git(&["diff"]),
            repo.git(&["diff", "--cached"]),
        )
    }

    /// The user's own work: a staged change that is edited again after staging, and an untracked file.
    fn user_work(repo: &Repo) {
        repo.write("README.md", "# ステージした変更\n");
        repo.git(&["add", "--", "README.md"]);
        repo.write("README.md", "# ステージした変更\nステージしていない編集\n");
        repo.write("notes.txt", "追跡していないファイル\n");
    }

    fn upgrade(repo: &Repo, sync: &dyn Fn(&Path, &str) -> Synced) -> (String, String) {
        update(
            &Upgrade::new(&repo.root, "v0.0.1-probe", "v0.0.2-probe", Lang::Ja),
            true,
            sync,
            far(),
        )
    }

    // The failing example (the check before the commit fails) and the passing example (it passes) are a pair. After the failure
    // the status, the unstaged diff and the staged diff are the same as before the sync, byte for byte (including the user's staged
    // change, the edit made after staging it, and an untracked file), the file the upgrade created is gone together with the directory it
    // made, and the file it deleted is back. After a success only the paths the upgrade touched are in the commit, and the user's work stays.
    #[test]
    fn put_back_leaves_the_clone_as_it_was_and_a_success_leaves_the_user_work() {
        let repo = Repo::new();
        user_work(&repo);
        let before = state(&repo);
        repo.pre_commit("echo 検査が落ちた >&2\nexit 1");
        let (context, _) = upgrade(&repo, &upgrade_files(false));
        assert!(context.contains("ステージごと戻した"), "{context}");
        assert_eq!(
            state(&repo),
            before,
            "a state different from before remains after the revert"
        );
        assert!(
            !repo.root.join(".agents/harness/docs").exists(),
            "the directory of a created file remains"
        );
        assert!(
            repo.root.join(pin::PATH).exists(),
            "deleted even a directory that existed before the upgrade"
        );

        assert_eq!(
            fs::read_to_string(repo.root.join(".agents/hooks.json")).unwrap(),
            "{}\n"
        );

        repo.pre_commit("exit 0");
        let (context, _) = upgrade(&repo, &upgrade_files(false));
        assert!(
            context.starts_with("ハーネスを v0.0.2-probe にバージョンアップして commit した"),
            "{context}"
        );
        let mut committed: Vec<String> = repo
            .git(&["show", "--name-only", "--format=", "HEAD"])
            .lines()
            .map(str::to_string)
            .collect();
        committed.sort();
        let mut expected = vec![
            ".agents/hooks.json".to_string(),
            NEW_FILE.to_string(),
            pin::CONF_D.to_string(),
            pin::PATH.to_string(),
        ];
        expected.sort();
        assert_eq!(committed, expected);
        assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "README.md");
        assert_eq!(repo.git(&["diff", "--name-only"]), "README.md");
        assert!(repo.root.join("notes.txt").exists());
        assert_eq!(repo.record(), None, "the record remains although the commit succeeded");
    }

    // A path that already had uncommitted changes before the upgrade is not put back in the working tree: here the user has their own file where
    // the new version newly delivers one (the check before the commit fails). It is not staged, its content stays, and the notice says so. The
    // paths the upgrade touched without the user's change (the pin) are put back.
    #[test]
    fn a_path_with_changes_from_before_the_upgrade_is_not_touched_in_the_working_tree() {
        let repo = Repo::new();
        repo.write(NEW_FILE, "ユーザ自身のファイル\n");
        repo.pre_commit("exit 1");
        let (context, _) = upgrade(&repo, &upgrade_files(true));
        assert_eq!(
            repo.git(&["status", "--porcelain", "--untracked-files=all"]),
            format!("?? {NEW_FILE}"),
            "{context}"
        );
        assert_eq!(
            fs::read_to_string(repo.root.join(NEW_FILE)).unwrap(),
            "ユーザ自身のファイル\n"
        );
        assert!(
            context.contains(&format!(
                "。バージョンアップの前から変更があった {NEW_FILE} は、ワーキングツリーには触れていない（ステージだけを戻した）"
            )),
            "{context}"
        );
    }

    // Same version: the second session tells and does not raise (the sync stand-in must not run, and the check before the commit is not
    // run again); a newer Release is another step, so it is tried again; a success deletes the record, and the same version is tried
    // again only when it is a different step (here: a new pin).
    #[test]
    fn the_same_version_is_not_tried_again_and_a_newer_one_is() {
        let repo = Repo::new();
        let calls = repo.root.parent().unwrap().join("hooks/pre-commit.calls");
        let count = || fs::read_to_string(&calls).map_or(0, |text| text.lines().count());
        repo.pre_commit("echo x >> \"$0.calls\"\nexit 1");
        let session = |latest: &str, sync: &dyn Fn(&Path, &str) -> Synced| {
            upgrade_unless_origin_is_newer(
                &Upgrade::new(&repo.root, "v0.0.1-probe", latest, Lang::Ja),
                true,
                sync,
                far(),
            )
        };
        let never = |_: &Path, _: &str| -> Synced { panic!("upgraded to the same version again") };
        assert!(session("v0.0.2-probe", &Repo::bump).0.contains("ステージごと戻した"));
        assert_eq!(count(), 1);
        for _ in 0..2 {
            let (context, _) = session("v0.0.2-probe", &never);
            assert!(context.contains("同じバージョンは自動では試さない"), "{context}");
            assert_eq!(count(), 1, "ran the pre-commit check again for the same version");
        }
        assert_eq!(repo.git(&["status", "--porcelain", "--untracked-files=all"]), "");
        let (context, _) = session("v0.0.3-probe", &Repo::bump);
        assert!(context.contains("ステージごと戻した"), "{context}");
        assert_eq!(count(), 2, "did not try the new Release");
        assert!(
            repo.record()
                .unwrap()
                .contains("バージョンアップ: v0.0.1-probe → v0.0.3-probe\n")
        );
        // An old record for the older version does not stop the newer one, and a success deletes the record.
        repo.pre_commit("exit 0");
        let (context, _) = session("v0.0.4-probe", &Repo::bump);
        assert!(
            context.starts_with("ハーネスを v0.0.4-probe にバージョンアップして commit した"),
            "{context}"
        );
        assert_eq!(repo.record(), None);
        assert!(SHOWN.starts_with(".git/"));
    }
}
