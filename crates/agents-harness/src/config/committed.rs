//! The `[launch]` values of the settings that are committed in a clone, read from its `HEAD` at the moment of asking (not from the settings the running process loaded when it started).
//! A restart that puts a profile on a Worker (`harness restart --resume`, and the automatic restart of `harness watch`) reads them here, so that the values are the ones the Organizer's clone has committed now:
//! a long-running watch does not keep a value that was in a working tree when it started, a watch started in another clone does not read that clone's settings, and an uncommitted edit is never applied
//! (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).

use std::path::Path;

use super::coerce::coerce_table;
use super::defaults::Defaults;
use super::load::CONFIG_REL;
use super::other::section_of_text;
use super::value::Value;
use crate::pytext;

/// Seconds a git call that reads the committed settings may take (a loaded machine is slow; `session_start` reads them).
const GIT_SECONDS: u64 = 20;

/// The values of the section `launch` in `CONFIG_REL` at `HEAD` of the clone `root`, reduced to the type of `defaults` (a key that is not written takes its default; a clone with no such file at `HEAD` has all defaults).
/// Err is the reason it could not be read or a value has the wrong type: the caller keeps what it has and says why.
pub fn launch_values(root: &Path, defaults: &Defaults) -> Result<Vec<(String, Value)>, String> {
    section_values(root, "launch", defaults)
}

/// The values of the section `section` in `CONFIG_REL` at `HEAD` of the clone `root`, reduced to the type of `defaults`; the reading and the errors are those of `section_at`.
pub fn section_values(root: &Path, section: &str, defaults: &Defaults) -> Result<Vec<(String, Value)>, String> {
    let table = section_at(root, section)?;
    let (values, problems) = coerce_table(&table, defaults, section);
    if problems.is_empty() {
        Ok(values)
    } else {
        Err(problems.join("; "))
    }
}

/// The table of `section` in `CONFIG_REL` at `HEAD` of the clone `root`, as written: the one rule by which every reader of the committed settings (`[tasks]`, `[launch]`, `[phase]`) tells the cases apart.
/// An empty table when nothing is committed: the file is not at `HEAD`, the file has no such section, or the repository has no commit yet. Err is the reason when it cannot be read (a directory that is no repository,
/// a `HEAD` that git cannot resolve while the repository has other refs, git that fails or times out) or when the committed text is not TOML. The cases are told by what git answers (its exit status and whether it printed), never by the
/// words of its messages, which the locale translates.
pub fn section_at(root: &Path, section: &str) -> Result<toml::Table, String> {
    let text = match committed_text(root)? {
        Some(text) => text,
        None => return Ok(toml::Table::new()),
    };
    section_of_text(&text, section, &format!("HEAD:{CONFIG_REL}"))
}

/// Whether `CONFIG_REL` is committed at `HEAD` of the clone `root`. A clone that cannot be read has none.
pub fn has_committed_settings(root: &Path) -> bool {
    committed_text(root).is_ok_and(|text| text.is_some())
}

/// The text of `CONFIG_REL` at `HEAD` of the clone `root`; None when nothing is committed (the file is not at `HEAD`, or the repository has no commit yet).
fn committed_text(root: &Path) -> Result<Option<String>, String> {
    let root_text = root.display().to_string();
    let spec = format!("HEAD:{CONFIG_REL}");
    let unreadable = || {
        crate::msg!(
            "config.committed_unreadable",
            "{root} の HEAD の {path} を読めない",
            root = root_text,
            path = CONFIG_REL
        )
    };
    let git = |args: &[&str]| ask(root, args);
    // Whether the file is at `HEAD` is asked of `ls-tree` (its answer is a line or nothing, and its exit code tells a failure of git): the message of `git show` for a missing file is translated by the locale of the user, and must not decide.
    let Some(listed) = git(&["ls-tree", "--name-only", "HEAD", "--", CONFIG_REL]) else {
        return Err(unreadable());
    };
    if !listed.success() {
        // `ls-tree` fails both for a repository with no commit and for one whose `HEAD` is damaged; git's exit status tells them apart (see `has_no_commit`).
        return if has_no_commit(root) {
            Ok(None)
        } else {
            Err(unreadable())
        };
    }
    if listed.stdout.trim().is_empty() {
        return Ok(None);
    }
    git(&["show", &spec])
        .filter(crate::process::Done::success)
        .map(|done| Some(done.stdout))
        .ok_or_else(unreadable)
}

/// `git args` in `root`; None when git cannot be started or times out (a non-zero exit is still `Some`).
fn ask(root: &Path, args: &[&str]) -> Option<crate::process::Done> {
    crate::process::git::git_in_run(root, args, GIT_SECONDS).ok()
}

/// Whether the repository at `root` has no commit yet: `HEAD` names a branch that does not exist (`rev-parse --verify --quiet HEAD` exits 1, where a directory that is no repository exits 128) **and** the repository has no ref
/// at all. A `HEAD` that names a missing branch while other refs exist is a damaged state (a branch deleted or a `HEAD` pointed elsewhere), not a repository with no commit, so it is not "nothing committed".
fn has_no_commit(root: &Path) -> bool {
    let head_unborn = ask(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_some_and(|done| done.code == Some(1));
    head_unborn
        && ask(root, &["for-each-ref", "--count=1", "--format=x"])
            .is_some_and(|done| done.success() && done.stdout.trim().is_empty())
}

/// If the config file (`CONFIG_REL`) differs from HEAD, the reason. None if it is the same, or if it is absent and not tracked. A file that is untracked or ignored
/// is also counted as "different".
pub fn config_changed(root: &Path) -> Option<String> {
    let args = [
        "status",
        "--porcelain",
        "--untracked-files=all",
        "--ignored=matching",
        "--",
        CONFIG_REL,
    ];
    let unreadable = |why: String| {
        crate::msg!(
            "restart.config_unreadable",
            "git で {path} の状態を読めない（{why}）",
            path = CONFIG_REL,
            why = why
        )
    };
    match crate::process::git::git_in_run(root, &args, 10) {
        Err(err) => Some(unreadable(failure_text(&err))),
        Ok(done) if !done.success() => Some(unreadable(pytext::strip(&done.stderr).chars().take(120).collect())),
        Ok(done) if !pytext::strip(&done.stdout).is_empty() => Some(crate::msg!(
            "restart.config_uncommitted",
            "{path} に commit していない変更がある",
            path = root.join(CONFIG_REL).display()
        )),
        Ok(_) => None,
    }
}

fn failure_text(err: &crate::process::Failure) -> String {
    match err {
        crate::process::Failure::Spawn(err) => err.to_string(),
        crate::process::Failure::Timeout => "Command timed out after 10 seconds".to_string(),
    }
}

#[cfg(test)]
mod tests {
    //! A file that is absent at `HEAD` is told from a repository that cannot be read, by what git answers and not by the words of its message (which the locale translates).
    use super::*;
    use crate::config::defaults;
    use crate::tempdir::TempDir;

    fn git(root: &Path, args: &[&str]) {
        let done = std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    fn commit(root: &Path, args: &[&str]) {
        let mut full = vec![
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "commit",
            "-q",
            "-m",
            "x",
        ];
        full.extend_from_slice(args);
        git(root, &full);
    }

    #[test]
    fn a_file_absent_at_head_has_the_defaults_and_an_unreadable_repository_is_an_error() {
        let launch = defaults::defaults("launch");
        let even = |values: &[(String, Value)]| crate::config::typed::python_text(values, "WORKER_EVEN_MODEL");
        // Passing examples: the file is absent at `HEAD` (the defaults carry no profile), and the file is there (its value is read).
        let repo = TempDir::new("committed-").unwrap();
        git(&repo.path, &["init", "-q", "."]);
        commit(&repo.path, &["--allow-empty"]);
        assert_eq!(
            even(&launch_values(&repo.path, &launch).expect("absent is the defaults")),
            ""
        );
        std::fs::create_dir_all(repo.path.join(".config")).unwrap();
        std::fs::write(repo.path.join(CONFIG_REL), "[launch]\nworker_even_model = \"haiku\"\n").unwrap();
        git(&repo.path, &["add", "--", CONFIG_REL]);
        commit(&repo.path, &["--", CONFIG_REL]);
        assert_eq!(even(&launch_values(&repo.path, &launch).unwrap()), "haiku");
        // A repository with no commit has nothing committed: it reads as the defaults, like a file absent at `HEAD` (told by git's exit status, whatever language git speaks).
        let fresh = TempDir::new("committed-fresh-").unwrap();
        git(&fresh.path, &["init", "-q", "."]);
        assert_eq!(
            even(&launch_values(&fresh.path, &launch).expect("no commit is the defaults")),
            ""
        );
        // Failing examples: a directory that is no repository, a `HEAD` that names a missing branch while the repository has commits (a damaged state that only looks like no commit), and a file with a broken line: each is an error that says it cannot be read.
        let plain = TempDir::new("committed-plain-").unwrap();
        assert!(launch_values(&plain.path, &launch).is_err());
        let damaged = TempDir::new("committed-damaged-").unwrap();
        git(&damaged.path, &["init", "-q", "."]);
        commit(&damaged.path, &["--allow-empty"]);
        git(&damaged.path, &["symbolic-ref", "HEAD", "refs/heads/gone"]);
        assert!(launch_values(&damaged.path, &launch).is_err());
        std::fs::write(repo.path.join(CONFIG_REL), "[launch\nbroken").unwrap();
        git(&repo.path, &["add", "--", CONFIG_REL]);
        commit(&repo.path, &["--", CONFIG_REL]);
        assert!(launch_values(&repo.path, &launch).is_err());
    }

    #[test]
    fn every_reader_of_head_tells_the_same_inputs_apart() {
        // One rule for `[tasks]`, `[launch]` and `[phase]`: the table as written (`section_at`), and the values reduced from it, say the same for each input.
        let tasks = defaults::defaults("tasks");
        let launch = defaults::defaults("launch");
        let says = |root: &Path| {
            (
                section_at(root, "phase").map(|table| table.len()),
                section_values(root, "tasks", &tasks).map(|values| values.len()),
                launch_values(root, &launch).map(|values| values.len()),
            )
        };
        let nothing = |root: &Path| {
            let (table, a, b) = says(root);
            assert_eq!(table, Ok(0), "{root:?}");
            assert!(a.is_ok() && b.is_ok(), "{root:?}");
        };
        let refused = |root: &Path| {
            let (table, a, b) = says(root);
            assert!(table.is_err() && a.is_err() && b.is_err(), "{root:?}");
        };
        // Passing examples: no commit; a commit without the file; a commit with the file but without the section.
        let repo = TempDir::new("committed-same-").unwrap();
        git(&repo.path, &["init", "-q", "."]);
        nothing(&repo.path);
        commit(&repo.path, &["--allow-empty"]);
        nothing(&repo.path);
        std::fs::create_dir_all(repo.path.join(".config")).unwrap();
        std::fs::write(repo.path.join(CONFIG_REL), "[watch]\ntasks = false\n").unwrap();
        git(&repo.path, &["add", "--", CONFIG_REL]);
        commit(&repo.path, &["--", CONFIG_REL]);
        nothing(&repo.path);
        // With the section: the table is read as written.
        std::fs::write(repo.path.join(CONFIG_REL), "[phase]\nx = 1\n").unwrap();
        git(&repo.path, &["add", "--", CONFIG_REL]);
        commit(&repo.path, &["--", CONFIG_REL]);
        assert_eq!(section_at(&repo.path, "phase").unwrap().len(), 1);
        // Failing examples: content that is not TOML; a directory that is no repository; a `HEAD` that names a missing branch while commits exist.
        let broken = TempDir::new("committed-same-broken-").unwrap();
        git(&broken.path, &["init", "-q", "."]);
        std::fs::create_dir_all(broken.path.join(".config")).unwrap();
        std::fs::write(broken.path.join(CONFIG_REL), "[phase\nbroken").unwrap();
        git(&broken.path, &["add", "--", CONFIG_REL]);
        commit(&broken.path, &["--", CONFIG_REL]);
        refused(&broken.path);
        let plain = TempDir::new("committed-same-plain-").unwrap();
        refused(&plain.path);
        git(&repo.path, &["symbolic-ref", "HEAD", "refs/heads/gone"]);
        refused(&repo.path);
    }
}
