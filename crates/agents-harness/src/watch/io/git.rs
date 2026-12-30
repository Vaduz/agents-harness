//! Running git for the clone group. Nothing here decides anything: which paths may be pulled and which servers to restart is
//! `crates/agents-harness/src/watch/core/plan.rs`.
//!
//! The runner is the crate's one (`process::group::run_capped`), so the output is capped at 64 MiB: a broken repository writing endlessly must not eat the watcher's memory.
//! `fetch` is the one call that is an observation (it writes only the remote-tracking refs under `.git`); the merge is not (`crates/agents-harness/src/watch/io/git_merge.rs`).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::i18n::Lang;
use crate::i18n::language;
use crate::msg;
use crate::process;
use crate::process::group::run_capped;
use crate::process::{Done, Failure};
use crate::watch::core::git_output::{COMMIT_LOG_FORMAT, DiffStat, Incoming, parse_commit_log, parse_shortstat};

/// git's output can be far larger than a default buffer, so take a generous cap.
const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

/// How long an ordinary git call may take, and how long a fetch or a merge may take. A fetch that hangs for want of a network would otherwise take the
/// watch's rhythm with it.
const SHORT: Duration = Duration::from_secs(60);
const FETCH: Duration = Duration::from_secs(120);
pub(super) const MERGE: Duration = Duration::from_secs(300);

/// A git command with `GIT_DIR`, `GIT_INDEX_FILE` and every other `GIT_*` removed. **A process started from a git hook has these set**, and inheriting them would operate on the
/// repository the environment points at rather than the one `cwd` is in. Stripping them means `cwd` alone decides which repository is touched.
fn command(root: &Path, args: &[&str], non_interactive: bool) -> Command {
    let mut command = process::git::command_clean();
    command.args(args).current_dir(root);
    // Set **after** the removal: with no terminal, a prompt for credentials hangs, and the next poll never comes.
    if non_interactive {
        command.env("GIT_TERMINAL_PROMPT", "0");
    }
    command
}

/// The result of a git command that is allowed to fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TryGit {
    pub ok: bool,
    /// stderr and stdout together, for showing a person what happened.
    pub out: String,
    pub stdout: String,
    pub stderr: String,
    /// git's exit code; None when it did not run to an end (it could not start, or ran out of time).
    pub code: Option<i32>,
}

fn finish(result: Result<Done, Failure>, args: &[&str]) -> TryGit {
    match result {
        Ok(done) => TryGit {
            ok: done.success(),
            code: done.code,
            out: format!("{}{}", done.stderr, done.stdout),
            stdout: done.stdout,
            stderr: done.stderr,
        },
        Err(Failure::Spawn(err)) => TryGit {
            ok: false,
            code: None,
            out: err.to_string(),
            stdout: String::new(),
            stderr: err.to_string(),
        },
        Err(Failure::Timeout) => {
            let text = msg!(
                "watch.git.timed_out",
                "git {args} が時間内に終わらなかった",
                args = args.join(" ")
            );
            TryGit {
                ok: false,
                code: None,
                out: text.clone(),
                stdout: String::new(),
                stderr: text,
            }
        }
    }
}

pub(super) fn try_with(root: &Path, args: &[&str], non_interactive: bool, limit: Duration) -> TryGit {
    finish(
        run_capped(&mut command(root, args, non_interactive), limit, MAX_OUTPUT_BYTES),
        args,
    )
}

/// The merge of the pull. A merge that writes a merge commit runs the repository's `commit-msg` hook, which the harness installs and whose words reach the event log, so
/// the harness under it is told to speak English like the rest of the watch
/// (→ docs/decisions/i18n.md#harness-watch-の画面とイベントログは表示の言語に依らず英語にする). Only this command is told: what the watch starts otherwise keeps the language it has.
pub(super) fn try_merge(root: &Path, commit: &str) -> TryGit {
    let args = ["merge", "--no-edit", commit];
    let mut command = command(root, &args, false);
    command.env(language::ENV, Lang::En.code());
    finish(run_capped(&mut command, MERGE, MAX_OUTPUT_BYTES), &args)
}

/// Runs git where failure is an ordinary outcome.
pub(super) fn try_git(root: &Path, args: &[&str]) -> TryGit {
    try_with(root, args, false, SHORT)
}

/// Runs git as a step that must succeed. A failure is the message to show.
pub fn run_git(root: &Path, args: &[&str]) -> Result<String, String> {
    let done = try_with(root, args, false, SHORT);
    if done.ok {
        Ok(done.stdout)
    } else {
        Err(msg!(
            "watch.git.failed",
            "git {args} が失敗した: {detail}",
            args = args.join(" "),
            detail = done.out.trim()
        ))
    }
}

/// Whether the checkout is on the expected branch: Ok, or the branch it is on (empty when that could not be read).
pub fn check_branch(root: &Path, branch: &str) -> Result<(), String> {
    let done = try_git(root, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let current = if done.ok {
        done.stdout.trim().to_string()
    } else {
        String::new()
    };
    if current == branch { Ok(()) } else { Err(current) }
}

/// Fetches and reads what has arrived. Err is the message of a fetch (or a read) that failed.
///
/// A fetch counts as observing: it writes only the remote-tracking refs and does not touch the working tree. It cannot raise an authentication prompt.
pub fn fetch_incoming(root: &Path, remote: &str) -> Result<Incoming, String> {
    let (name, branch) = remote.split_once('/').unwrap_or((remote, ""));
    let fetched = try_with(root, &["fetch", "--quiet", name, branch], true, FETCH);
    if !fetched.ok {
        return Err(fetched.out.trim().to_string());
    }
    let sha = run_git(root, &["rev-parse", remote])?.trim().to_string();
    let from_sha = run_git(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let range = format!("HEAD..{remote}");
    let behind = count_behind(root, &range)?;
    if behind == 0 {
        return Ok(Incoming {
            sha,
            from_sha,
            behind,
            paths: Vec::new(),
            commits: Vec::new(),
            stat: DiffStat::default(),
        });
    }
    let triple = format!("HEAD...{remote}");
    let names = run_git(root, &["diff", "--name-only", "-z", &triple])?;
    // No `--no-merges`, to match `rev-list --count`, which counts merge commits too.
    let log = run_git(root, &["log", "--no-show-signature", COMMIT_LOG_FORMAT, &range])?;
    let shortstat = run_git(root, &["diff", "--shortstat", &triple])?;
    Ok(Incoming {
        sha,
        from_sha,
        behind,
        paths: nul_names(&names),
        commits: parse_commit_log(&log),
        stat: parse_shortstat(&shortstat),
    })
}

/// HEAD and how many commits are still to come, read now (so after a pull it is the state after the merge).
pub fn repo_state(root: &Path, remote: &str) -> Result<(String, u32), String> {
    let head = run_git(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let behind = count_behind(root, &format!("HEAD..{remote}"))?;
    Ok((head, behind))
}

/// HEAD as a commit name. Err is the message of the read that failed.
pub fn head(root: &Path) -> Result<String, String> {
    Ok(run_git(root, &["rev-parse", "HEAD"])?.trim().to_string())
}

/// What changed between a commit and HEAD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Since {
    /// The paths whose contents differ (empty when the trees are the same, e.g. after a revert).
    Paths(Vec<String>),
    /// The commit is not in this repository (collected, or the history was rewritten), so nothing can be said about what changed.
    Gone,
    /// git could not answer for another reason.
    Unreadable,
}

/// The paths that differ between `base` and HEAD, **compared as trees**, not walked as a range of commits: a reset, a revert, and a base that is not an ancestor of
/// HEAD all give the answer that matters (what the files are now against what they were when the server was built). Renames are not folded, so both sides of one are listed.
pub fn changed_since(root: &Path, base: &str) -> Since {
    let exists = format!("{base}^{{commit}}");
    if !try_git(root, &["cat-file", "-e", &exists]).ok {
        return Since::Gone;
    }
    match run_git(root, &["diff", "--name-only", "--no-renames", "-z", base, "HEAD"]) {
        Ok(names) => Since::Paths(nul_names(&names)),
        Err(_) => Since::Unreadable,
    }
}

/// The names of `git diff --name-only -z`. Without `-z` git quotes a name that is not ASCII (`core.quotePath`), and a
/// quoted name matches no path of the settings.
fn nul_names(out: &str) -> Vec<String> {
    out.split('\0')
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// How many commits `range` (`HEAD..<remote>`) holds, read as a number.
fn count_behind(root: &Path, range: &str) -> Result<u32, String> {
    run_git(root, &["rev-list", "--count", range])?
        .trim()
        .parse()
        .map_err(|_| msg!("watch.git.count_unreadable", "git rev-list --count の答えが数でない"))
}

#[cfg(test)]
pub mod test_repo {
    //! A throwaway origin (bare) and a clone of it, for the tests that need a real git. Nothing outside the temporary directory is touched.

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use crate::tempdir::TempDir;

    fn run(dir: &Path, args: &[&str]) -> std::process::Output {
        Command::new("git")
            .args(args)
            .current_dir(dir)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.test")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.test")
            .output()
            .expect("git")
    }

    /// Runs git in `dir` with an identity of its own and nothing from the user's configuration, and panics unless it succeeds.
    pub fn git(dir: &Path, args: &[&str]) -> String {
        let done = run(dir, args);
        assert!(
            done.status.success(),
            "git {args:?}: {}{}",
            String::from_utf8_lossy(&done.stderr),
            String::from_utf8_lossy(&done.stdout)
        );
        String::from_utf8_lossy(&done.stdout).into_owned()
    }

    /// Like [`git`], for a command that is expected to stop on a conflict.
    pub fn git_stops(dir: &Path, args: &[&str]) {
        assert!(!run(dir, args).status.success(), "git {args:?} succeeded");
    }

    /// Leaves `dir` in the middle of a merge of its own that conflicted in `mine.txt`, resolved by hand and not committed. The paths are ones nothing pushed by the
    /// tests touches.
    pub fn merge_resolved_by_hand(dir: &Path) {
        prepare_conflict(dir);
        resolve_conflict_by_hand(dir);
    }

    /// The commits of that merge: a branch `side` that conflicts with `main` in `mine.txt`.
    pub fn prepare_conflict(dir: &Path) {
        commit_file(dir, "mine.txt", "base\n", "base of the conflict");
        git(dir, &["switch", "-q", "-c", "side"]);
        commit_file(dir, "mine.txt", "theirs\n", "theirs");
        git(dir, &["switch", "-q", "main"]);
        commit_file(dir, "mine.txt", "ours\n", "ours");
    }

    /// Starts that merge and resolves it by hand, without committing.
    pub fn resolve_conflict_by_hand(dir: &Path) {
        git_stops(dir, &["merge", "side"]);
        fs::write(dir.join("mine.txt"), "resolved by hand\n").expect("write");
    }

    /// Writes `body` to `relative` under `dir`, adds it, and commits it.
    pub fn commit_file(dir: &Path, relative: &str, body: &str, message: &str) {
        let path = dir.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("mkdir");
        }
        fs::write(&path, body).expect("write");
        git(dir, &["add", "--", relative]);
        git(dir, &["commit", "-q", "-m", message]);
    }

    /// A bare origin, a clone of it that watches (`watched`), and a second clone that pushes (`pusher`), on `main`, with one commit.
    pub struct Trio {
        /// Held so that the directory lives as long as the trio does.
        _dir: TempDir,
        pub watched: PathBuf,
        pub pusher: PathBuf,
    }

    pub fn trio() -> Trio {
        let dir = TempDir::new("watch-git-").expect("tempdir");
        let origin = dir.path.join("origin.git");
        fs::create_dir_all(&origin).expect("mkdir");
        git(&origin, &["init", "-q", "--bare", "--initial-branch=main"]);
        let pusher = dir.path.join("pusher");
        fs::create_dir_all(&pusher).expect("mkdir");
        git(&pusher, &["init", "-q", "--initial-branch=main"]);
        git(&pusher, &["remote", "add", "origin", &origin.to_string_lossy()]);
        commit_file(&pusher, "README.md", "first\n", "first");
        git(&pusher, &["push", "-q", "origin", "main"]);
        let watched = dir.path.join("watched");
        git(&dir.path, &["clone", "-q", &origin.to_string_lossy(), "watched"]);
        Trio {
            _dir: dir,
            watched,
            pusher,
        }
    }

    /// Commits `relative` in the pusher and pushes it.
    pub fn push_file(trio: &Trio, relative: &str, body: &str, message: &str) {
        commit_file(&trio.pusher, relative, body, message);
        git(&trio.pusher, &["push", "-q", "origin", "main"]);
    }
}

#[cfg(test)]
mod tests {
    use super::test_repo::{commit_file, git, push_file, trio};
    use super::*;

    #[test]
    fn what_changed_since_a_commit_is_read_as_trees() {
        let repo = trio();
        let base = head(&repo.watched).expect("head");
        assert_eq!(changed_since(&repo.watched, &base), Since::Paths(Vec::new()));
        commit_file(&repo.watched, "app/a.ts", "a\n", "a");
        commit_file(&repo.watched, "docs/b.md", "b\n", "b");
        assert_eq!(
            changed_since(&repo.watched, &base),
            Since::Paths(vec!["app/a.ts".to_string(), "docs/b.md".to_string()])
        );
        // A change that was undone is not a change: the trees are the same, which a walk over the commits would not say.
        git(&repo.watched, &["revert", "--no-edit", "HEAD", "HEAD~1"]);
        assert_eq!(changed_since(&repo.watched, &base), Since::Paths(Vec::new()));
    }

    #[test]
    fn a_commit_the_repository_does_not_have_is_gone() {
        let repo = trio();
        let missing = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(changed_since(&repo.watched, missing), Since::Gone);
        let outside = crate::tempdir::TempDir::new("watch-git-none-").expect("tempdir");
        assert_eq!(
            changed_since(&outside.path, missing),
            Since::Gone,
            "no repository: nothing is known"
        );
    }

    #[test]
    fn nothing_has_arrived_when_the_clone_is_level() {
        let repo = trio();
        let incoming = fetch_incoming(&repo.watched, "origin/main").expect("fetch");
        assert_eq!(incoming.behind, 0);
        assert!(incoming.paths.is_empty() && incoming.commits.is_empty());
        assert_eq!(incoming.sha, incoming.from_sha);
    }

    #[test]
    fn what_arrived_is_read_before_the_merge_and_the_merge_brings_it() {
        let repo = trio();
        push_file(&repo, "web/app.ts", "one\n", "feat: add the app");
        push_file(&repo, "docs/note.md", "note\n", "docs: add a note");
        let incoming = fetch_incoming(&repo.watched, "origin/main").expect("fetch");
        assert_eq!(incoming.behind, 2);
        assert_eq!(incoming.paths, ["docs/note.md", "web/app.ts"]);
        assert_eq!(incoming.commits.len(), 2);
        assert_eq!(incoming.commits[0].subject, "docs: add a note");
        assert_eq!(incoming.stat.files, 2);
        assert_ne!(incoming.sha, incoming.from_sha);
        // The fetch did not touch the working tree; the merge does.
        assert!(!repo.watched.join("web/app.ts").exists());
        git(&repo.watched, &["merge", "-q", "origin/main"]);
        assert!(repo.watched.join("web/app.ts").exists());
        let (head, behind) = repo_state(&repo.watched, "origin/main").expect("state");
        assert_eq!((head, behind), (incoming.sha, 0));
    }

    #[test]
    fn a_fetch_that_fails_is_an_error_with_git_s_message() {
        let repo = trio();
        let err = fetch_incoming(&repo.watched, "nowhere/main").expect_err("no such remote");
        assert!(!err.is_empty());
    }

    #[test]
    fn the_branch_check() {
        let repo = trio();
        assert_eq!(check_branch(&repo.watched, "main"), Ok(()));
        assert_eq!(check_branch(&repo.watched, "develop"), Err("main".to_string()));
    }

    #[test]
    fn git_s_environment_from_a_hook_does_not_redirect_the_call() {
        // GIT_DIR in the inherited environment would make git operate on that repository; the removal removes it, so `cwd` alone decides. The variable is put on the
        // command built here (standing for the inherited one), never on this process.
        let repo = trio();
        let other = trio();
        commit_file(&other.watched, "extra.txt", "x\n", "a commit only the other has");
        let head_of = |removed: bool| {
            let mut command = process::git::command();
            command
                .args(["rev-parse", "HEAD"])
                .current_dir(&repo.watched)
                .env("GIT_DIR", other.watched.join(".git"));
            if removed {
                process::git::remove_git_variables_among(&mut command, ["GIT_DIR".into(), "HOME".into()].into_iter());
            }
            String::from_utf8_lossy(&command.output().expect("git").stdout)
                .trim()
                .to_string()
        };
        let own = git(&repo.watched, &["rev-parse", "HEAD"]).trim().to_string();
        // Failing example: unremoved, it reads the other repository. Passing example: removed, it reads its own.
        assert_ne!(head_of(false), own);
        assert_eq!(head_of(true), own);
    }
}
