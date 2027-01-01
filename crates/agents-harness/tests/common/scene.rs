//! The core that the decision tables running a throwaway tmux server on their own socket share
//! (`tests/stop.rs`, `tests/workers.rs`, `tests/workers_open.rs`; `tests/start/web.rs` uses only `isolated`).
//!
//! A file keeps its own `Scene` (its fields, its mock agent, its layout, how it opens the session and what it asks of `harness`) and holds a `SceneCore` in it. The core holds only what the four copies had in common: the
//! scratch directory, the PATH, the lifeline of the watchdog, the environment a command of the scene runs in, and the reads of the server and of the processes in its panes. The environment is rebuilt from nothing, so the user's
//! `TMUX` is not inherited, and the file that needs one more variable gives it to `SceneCore::new` (it is applied to every command of the scene, tmux included).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::watchdog::{Lifeline, note_panes};
use super::{EVENT_LIMIT, LANG_ENV, LANG_JA, Scratch, git, git_as, text};

pub struct SceneCore {
    pub scratch: Scratch,
    pub path: String,
    /// The lifeline of the watchdog: when the table ends without going through `Drop` (killed, aborted by a timeout), the watchdog stops the server and what is left in its panes, and removes the directory. None attaches no watchdog.
    pub lifeline: Option<Lifeline>,
    extra_env: Vec<(String, String)>,
}

impl SceneCore {
    pub fn new(scratch: Scratch, path: String, lifeline: Option<Lifeline>, extra_env: &[(&str, &str)]) -> SceneCore {
        // Without default-command, tmux starts the pane shell as a login shell. It reads /etc/profile, and on a machine whose /etc/profile.d prepends the directory of the real `claude` to PATH, the real one is started instead of the mock.
        // With `exec`, the pane process is the shell itself: tmux runs default-command through `sh -c`, and without it the mocks are one level deeper than `agent_pid` looks.
        // It is written to the HOME of the scene, so that a server started by a command of the scene reads it too.
        fs::write(
            scratch.path.join(".tmux.conf"),
            "set -g default-command 'exec /bin/sh'\n",
        )
        .unwrap();
        SceneCore {
            scratch,
            path,
            lifeline,
            extra_env: extra_env
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        }
    }

    pub fn sock(&self) -> PathBuf {
        self.scratch.path.join("sock")
    }

    /// A command aimed only at this scene: the environment is rebuilt, so the user's `TMUX` is not inherited.
    pub fn command(&self, program: &Path, cwd: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(cwd)
            .env_clear()
            .envs(crate::common::profile_env())
            .env("PATH", &self.path)
            .env("HOME", &self.scratch.path)
            // The panes run /bin/sh. A zsh without the user's rc asks which settings to create when it first runs, and takes the first characters typed into the pane.
            .env("SHELL", "/bin/sh")
            .env("TMUX_TMPDIR", &self.scratch.path)
            .env("MOCK_DIR", &self.scratch.path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env(LANG_ENV, LANG_JA)
            .stdin(Stdio::null());
        for (key, value) in &self.extra_env {
            command.env(key, value);
        }
        command
    }

    /// Runs `tmux -S <sock> <args>` in this scene. Returns whether it succeeded and its standard output.
    pub fn tmux(&self, args: &[&str]) -> (bool, String) {
        // The server no longer lists a pane that was closed, so it is noted first: what it leaves running is ended with the rest.
        if matches!(
            args.first(),
            Some(&("kill-pane" | "kill-window" | "kill-session" | "respawn-pane"))
        ) {
            note_panes(&self.sock(), &self.scratch.path);
        }
        let done = self
            .command(Path::new("tmux"), &self.scratch.path)
            .arg("-S")
            .arg(self.sock())
            .args(args)
            .output()
            .expect("tmux");
        (done.status.success(), text(&done.stdout))
    }

    /// The pid of the mock agent below `pane`, found by its argv[0] (`claude`), which it takes only once the mock has exec'd. Waits for up to `EVENT_LIMIT`.
    pub fn agent_pid(&self, pane: &str) -> String {
        let deadline = Instant::now() + EVENT_LIMIT;
        loop {
            let (_, shell) = self.tmux(&["display-message", "-p", "-t", pane, "#{pane_pid}"]);
            let found = Command::new("pgrep")
                .args(["-P", shell.trim()])
                .output()
                .expect("pgrep");
            for pid in text(&found.stdout).lines().map(str::trim) {
                let argv = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
                if argv.split(|byte| *byte == 0).next() == Some(b"claude") {
                    return pid.to_string();
                }
            }
            assert!(Instant::now() < deadline, "claude does not appear under pane {pane}");
            sleep(Duration::from_millis(100));
        }
    }
}

/// The start time of the process `pid` in clock ticks (the 22nd field of `/proc/<pid>/stat`), which the record of a session carries as `procStart`.
pub fn proc_start_ticks(pid: impl std::fmt::Display) -> String {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
    stat.rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap()
        .to_string()
}

/// Whether every tool in `names` answers `--version`. Each one that does not is said (`what` is what is then not run).
pub fn have_tools(names: &[&str], what: &str) -> bool {
    let found: Vec<(&str, bool)> = names
        .iter()
        .map(|name| {
            let answers = Command::new(name)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok();
            (*name, answers)
        })
        .collect();
    crate::common::not_run::have(&found, what)
}

/// The PATH of a scene whose mocks are in `<base>/bin`, with the real PATH after it (tmuxp lives next to the mise shims or in the user's PATH).
pub fn path_with_mocks(base: &Path) -> String {
    format!(
        "{}:{}",
        base.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

/// A bare origin `<base>/origin.git` and the Organizer's clone of it, `<base>/wk`. Returns (origin, clone).
pub fn origin_and_clone(base: &Path) -> (PathBuf, PathBuf) {
    let origin = base.join("origin.git");
    git(
        base,
        &["init", "-q", "--bare", "-b", "main", &origin.display().to_string()],
    );
    let org = base.join("wk");
    git(
        base,
        &["clone", "-q", &origin.display().to_string(), &org.display().to_string()],
    );
    (origin, org)
}

/// A clone of `origin` at `dest`.
pub fn clone_to(base: &Path, origin: &Path, dest: &Path) {
    git(
        base,
        &[
            "clone",
            "-q",
            &origin.display().to_string(),
            &dest.display().to_string(),
        ],
    );
}

/// Commits everything in the Organizer's clone `org` (also the ignored files) on `main` and pushes it to origin, as the scenes do before they open the session.
pub fn publish(org: &Path) {
    git(org, &["checkout", "-q", "-b", "main"]);
    git(org, &["add", "-f", "--", "."]);
    git_as(org, "probe", &["commit", "-q", "-m", "init", "--", "."]);
    git(org, &["push", "-q", "-u", "origin", "main"]);
}

/// A command with only the base of a scene's environment: the environment rebuilt from nothing, with the PATH, a HOME, and `TMUX_TMPDIR` (so that tmux uses the default socket under it). No other variable is set; a scene that needs more adds it.
pub fn isolated(program: &str, cwd: &Path, path: &str, home: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(cwd)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", path)
        .env("HOME", home)
        .env("TMUX_TMPDIR", home);
    command
}

impl Drop for SceneCore {
    /// Closes the lifeline, and the watchdog stops the server and what is left in its panes. A scene without a watchdog only stops the server (the directory is removed by `Scratch`, which is dropped after this).
    fn drop(&mut self) {
        if self.lifeline.take().is_none() {
            let _ = self
                .command(Path::new("tmux"), &self.scratch.path)
                .arg("-S")
                .arg(self.sock())
                .arg("kill-server")
                .output();
        }
    }
}
