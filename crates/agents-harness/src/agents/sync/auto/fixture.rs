//! The committed git clone that the unit tests of the automatic upgrade share (compiled only for tests).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use std::time::{Duration, Instant};

use super::stop::STOP_GRACE;
use super::{GIT_TIMEOUT, Synced};
use crate::{config, pin, process};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A committed git clone that is deleted on drop (cut off from the user's git hooks and signing).
pub(super) struct Repo {
    pub(super) root: PathBuf,
}

impl Repo {
    pub(super) fn new() -> Repo {
        let base = env::temp_dir().join(format!(
            "agents-harness-auto-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("tree")).unwrap();
        fs::create_dir_all(base.join("hooks")).unwrap();
        let root = base.join("tree").canonicalize().unwrap();
        let repo = Repo { root };
        let hooks = base.join("hooks").display().to_string();
        for args in [
            vec!["init", "-q", "."],
            vec!["config", "user.name", "probe"],
            vec!["config", "user.email", "probe@example.invalid"],
            vec!["config", "commit.gpgsign", "false"],
            vec!["config", "core.hooksPath", hooks.as_str()],
        ] {
            repo.git(&args);
        }
        repo.write(pin::PATH, "delivered = [\n  \".agents/hooks.json\",\n]\n");
        // The derived repository has repository written (init writes it).
        repo.write(config::load::CONFIG_REL, "[language]\nrepository = \"ja\"\n");
        repo.write(
            pin::CONF_D,
            "[tools]\n\"github:Vaduz/agents-harness\" = \"v0.0.1-probe\"\n",
        );
        repo.write(".agents/hooks.json", "{}\n");
        repo.write("README.md", "# probe\n");
        repo.git(&["add", "--", "."]);
        repo.git(&["commit", "-q", "-m", "組む"]);
        repo
    }

    pub(super) fn write(&self, rel: &str, body: &str) {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    pub(super) fn git(&self, args: &[&str]) -> String {
        let done = process::git::git_in(&self.root, args, GIT_TIMEOUT).expect("git");
        assert!(done.success(), "git {args:?}: {}", done.stderr);
        done.stdout.trim().to_string()
    }

    /// A stand-in for the upgrading sync (rewrites conf.d and ends with 0).
    pub(super) fn bump(root: &Path, latest: &str) -> Synced {
        fs::write(
            root.join(pin::CONF_D),
            format!("[tools]\n\"github:Vaduz/agents-harness\" = \"{latest}\"\n"),
        )
        .unwrap();
        Synced::Exited(0, String::new())
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.root.parent().unwrap());
    }
}

impl Repo {
    /// Gives this clone an origin (a bare repository beside it) that holds its `main`, and returns the path of the origin. The
    /// remote-tracking `origin/main` and `origin/HEAD` are set, as after a clone.
    pub(super) fn with_origin(&self) -> PathBuf {
        let origin = self.root.parent().unwrap().join("origin.git");
        let shown = origin.display().to_string();
        let done = process::git::git(&["init", "-q", "--bare", shown.as_str()], &self.root, GIT_TIMEOUT).expect("git");
        assert!(done.success(), "{}", done.stderr);
        for args in [
            vec!["branch", "-M", "main"],
            vec!["remote", "add", "origin", shown.as_str()],
            vec!["push", "-q", "origin", "main"],
            vec!["remote", "set-head", "origin", "main"],
        ] {
            self.git(&args);
        }
        origin
    }

    /// Commits a pin of `version` to the `main` of the origin from another clone (this clone does not fetch, so its
    /// `origin/main` stays at the old pin until it fetches).
    pub(super) fn advance_origin_pin(&self, origin: &Path, version: &str) {
        let other = self.root.parent().unwrap().join("other");
        let _ = fs::remove_dir_all(&other);
        let (origin_text, other_text) = (origin.display().to_string(), other.display().to_string());
        let git = |args: &[&str], cwd: &Path| {
            let done = process::git::git(args, cwd, GIT_TIMEOUT).expect("git");
            assert!(done.success(), "git {args:?}: {}", done.stderr);
        };
        git(
            &["clone", "-q", "-b", "main", origin_text.as_str(), other_text.as_str()],
            &self.root,
        );
        fs::write(
            other.join(pin::CONF_D),
            format!("[tools]\n\"github:Vaduz/agents-harness\" = \"{version}\"\n"),
        )
        .unwrap();
        git(&["add", "--", pin::CONF_D], &other);
        git(
            &[
                "-c",
                "user.name=other",
                "-c",
                "user.email=other@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "origin の固定を上げる",
            ],
            &other,
        );
        git(&["push", "-q", "origin", "main"], &other);
    }
}

/// The path of the record from the root of the clone (the answer of `git rev-parse --git-path`).
pub(super) const SHOWN: &str = ".git/agents-harness-auto-update.log";

impl Repo {
    /// Put a pre-commit in the location that core.hooksPath points to (a child process does the writing;
    /// `process::test_exec`).
    pub(super) fn pre_commit(&self, body: &str) {
        let path = self.root.parent().unwrap().join("hooks/pre-commit");
        process::test_exec::write_exec(&path, &format!("#!/bin/sh\n{body}\n"));
    }

    /// Put a copy of sleep under a name used only by this clone (launched as a child of pre-commit; whether any
    /// remain is looked up by the name). The copying is done by a child process (`process::test_exec`).
    pub(super) fn marked_sleep(&self, name: &str) -> PathBuf {
        let placed = self
            .root
            .parent()
            .unwrap()
            .join(format!("{name}-{}", std::process::id()));
        process::test_exec::copy_sleep(&placed);
        placed
    }

    /// The content of the record of a commit that could not be made. None if there is none.
    pub(super) fn record(&self) -> Option<String> {
        fs::read_to_string(self.root.join(SHOWN)).ok()
    }
}

/// A deadline that does not hit the limit.
pub(super) fn far() -> Instant {
    Instant::now() + Duration::from_secs(600)
}

/// A deadline at which the commit's limit becomes `seconds` seconds (the grace for stopping is added, and a margin
/// of 0.9 seconds is kept against truncation to whole seconds. If the git calls and the sync stand-in before the
/// limit is decided do not exceed 0.9 seconds, the limit is exactly `seconds`).
pub(super) fn limited(seconds: u64) -> Instant {
    limited_with_grace(STOP_GRACE, seconds)
}

/// `limited` for a commit stopped with a grace of `grace` seconds (`Upgrade::grace`).
pub(super) fn limited_with_grace(grace: u64, seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(grace + seconds) + Duration::from_millis(900)
}

/// `text` with the limit that `limited(seconds)` was meant to give, read as it is stated when the machine is loaded. The limit
/// is the remaining time truncated to whole seconds, so when more than the 0.9 seconds of margin pass between making the deadline and
/// the start of the commit, the sentence says `seconds - 1`. The sentence is the limit that was really applied, so the
/// tests compare against `seconds` after this reading, and do not depend on the load. This covers every case only when `seconds` is
/// 2, because `run_limit` never gives less than 1 second (for a larger `seconds`, a longer stall gives `seconds - 2` or less).
pub(super) fn as_limited(text: &str, seconds: u64) -> String {
    text.replacen(
        &format!("commit が {} 秒（上限）", seconds - 1),
        &format!("commit が {seconds} 秒（上限）"),
        1,
    )
}
