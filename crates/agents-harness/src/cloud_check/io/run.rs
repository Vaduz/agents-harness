//! The runner's side of the machine: the checkout of the commit and the commands (→ docs/decisions/tasks.md#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む). Only a cloud session runs it.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use crate::cloud_check::core::result::{self, Step, Tree};
use crate::process::git::git_in;

/// The same shell as the cloud preparation hook gives `[node] install`, with the two outputs in one stream in the order written.
const SCRIPT: &str = "set -euo pipefail; eval \"$1\"";
/// The options of `setpriv` that drop the two capabilities that let root pass file permissions; with them, the tests that make
/// an unwritable file fail. Root regains what is inheritable or in the bounding set when it starts a program, so both go.
const DROP: &str = "--bounding-set=-dac_override,-dac_read_search --inh-caps=-dac_override,-dac_read_search";

/// How the commands are run as root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    User,
    Dropped,
    NoSetpriv,
}

impl Root {
    pub fn word(self) -> &'static str {
        match self {
            Root::User => "not-root",
            Root::Dropped => "dropped",
            Root::NoSetpriv => "root-without-setpriv",
        }
    }

    pub fn detect() -> Root {
        // SAFETY: getuid takes no arguments and cannot fail.
        if unsafe { libc::getuid() } != 0 {
            Root::User
        } else if can_drop("setpriv") {
            Root::Dropped
        } else {
            Root::NoSetpriv
        }
    }
}

/// The start of a command that runs without the two capabilities. `program` is `setpriv`; a test gives a stand-in.
fn setpriv(program: impl AsRef<OsStr>) -> Command {
    let mut setpriv = Command::new(program);
    setpriv.args(DROP.split(' ')).arg("--");
    setpriv
}

/// Whether this machine runs a command that way. Looking for the program is not enough: the `setpriv` of BusyBox has no
/// `--bounding-set`.
fn can_drop(program: impl AsRef<OsStr>) -> bool {
    setpriv(program)
        .arg("true")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// HEAD and whether the working tree has no change. A git that does not answer gives an empty head and an unclean tree, which no judgement accepts.
pub fn tree(root: &Path) -> Tree {
    let out = |args: &[&str]| {
        git_in(root, args, 60)
            .filter(crate::process::Done::success)
            .map(|done| done.stdout.trim().to_string())
    };
    Tree {
        head: out(&["rev-parse", "HEAD"]).unwrap_or_default(),
        clean: out(&["status", "--porcelain"]).is_some_and(|changes| changes.is_empty()),
    }
}

/// Fetches the head of the pull request and checks out `commit`, detached.
pub fn check_out(root: &Path, pr: u64, commit: &str) {
    let head = format!("pull/{pr}/head");
    let ok = |args: &[&str]| git_in(root, args, 300).is_some_and(|done| done.success());
    // A commit that cannot be had shows in the tree read after this.
    if ok(&["fetch", "--quiet", "origin", &head]) {
        ok(&["checkout", "--quiet", "--detach", commit]);
    }
}

/// `path_first` is put in front of PATH, so that a step that names `harness` starts the one that is running.
pub fn step(root: &Path, command: &str, as_root: Root, path_first: Option<&PathBuf>, scratch: &Path) -> Step {
    let started = Instant::now();
    let mut process = if as_root == Root::Dropped {
        let mut process = setpriv("setpriv");
        process.arg("/bin/bash");
        process
    } else {
        Command::new("/bin/bash")
    };
    process.args(["-c", SCRIPT, "cloud-check", command]).current_dir(root);
    if let Some(first) = path_first {
        let rest = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::iter::once(first.clone()).chain(std::env::split_paths(&rest));
        if let Ok(joined) = std::env::join_paths(paths) {
            process.env("PATH", joined);
        }
    }
    // The output goes to a file, not a pipe: a process the command leaves behind would hold a pipe open.
    let exit = File::create(scratch)
        .and_then(|file| Ok((file.try_clone()?, file)))
        .and_then(|(out, err)| process.stdin(Stdio::null()).stdout(out).stderr(err).status())
        .map_or(127, |status| {
            use std::os::unix::process::ExitStatusExt as _;
            status
                .code()
                .map_or_else(|| 128 + i64::from(status.signal().unwrap_or(0)), i64::from)
        });
    let output = String::from_utf8_lossy(&fs::read(scratch).unwrap_or_default()).into_owned();
    let _ = fs::remove_file(scratch);
    let home = std::env::var("HOME").unwrap_or_default();
    let output = result::redact(&output, &root.display().to_string(), &home);
    Step {
        command: command.to_string(),
        exit,
        seconds: started.elapsed().as_secs(),
        not_run: result::not_run(&output),
        tail: if exit == 0 { Vec::new() } else { result::tail(&output) },
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{DROP, Root, can_drop, step};
    use crate::process::test_exec::write_exec;
    use crate::tempdir::TempDir;

    // Failing examples: a `setpriv` that refuses the options (the one of BusyBox does) and one that is not there are not
    // used. Passing example: one that takes them is started with the options in front of the shell that runs the command.
    #[test]
    fn a_step_of_root_runs_through_setpriv_and_one_that_refuses_the_options_is_not_used() {
        let dir = TempDir::new("agents-harness-cloud-check-setpriv-").expect("temporary directory");
        let stand_in = dir.path.join("setpriv");
        write_exec(
            &stand_in,
            "#!/bin/sh\necho \"$*\" > \"$(dirname \"$0\")/started\"\nshift 3\nexec \"$@\"\n",
        );
        assert!(can_drop(&stand_in));
        // The stand-in is found by name, in the directory put in front of PATH.
        let done = step(
            &dir.path,
            "exit 3",
            Root::Dropped,
            Some(&dir.path),
            &dir.path.join("output"),
        );
        assert_eq!(done.exit, 3);
        let started = fs::read_to_string(dir.path.join("started")).expect("the stand-in ran");
        assert!(started.starts_with(&format!("{DROP} -- /bin/bash -c ")), "{started}");
        write_exec(&stand_in, "#!/bin/sh\nexit 1\n");
        assert!(!can_drop(&stand_in));
        assert!(!can_drop(dir.path.join("absent")));
        assert_eq!(Root::NoSetpriv.word(), "root-without-setpriv");
    }

    #[test]
    fn the_runner_drops_what_the_instructions_for_a_root_machine_drop() {
        let instructions = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/development.md"));
        assert!(instructions.contains(&format!("setpriv {DROP} -- ")));
        for prompt in [
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../src/agents_harness/prompts/worker.md"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../src/agents_harness/locales/en/prompts/worker.md"
            )),
        ] {
            assert!(prompt.contains(&format!("setpriv {DROP} -- ")));
        }
    }
}
