//! Launching the executable in the pinned version's install location from a running one.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

use crate::pin;

/// The result of `launch`: the executable that was launched, and how the child process ended (an error if it could not be
/// started).
pub(crate) struct Launched {
    pub exe: PathBuf,
    pub status: std::io::Result<ExitStatus>,
}

/// Launches the executable in the location `place` with `args`, in the clone `dir`, as a child process (standard input and
/// output are inherited). `announce` receives the name of the location and returns the line written to stderr before the
/// launch. PYTHONPATH is removed, and `CLAUDE_PROJECT_DIR` points at `dir`. `AGENTS_HARNESS_PINNED` is set so that the launched executable does not hand over to the pin. Our own stdout and stderr are flushed first so
/// that the order of the output is kept.
pub(crate) fn launch(dir: &Path, place: &Path, args: &[&str], announce: impl FnOnce(&str) -> String) -> Launched {
    let exe = pin::exe::place_executable(place);
    let name = place
        .file_name()
        .map_or_default(|name| name.to_string_lossy().to_string());
    eprintln!("{}", announce(&name));
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    let status = Command::new(&exe)
        .args(args)
        .current_dir(dir)
        .env_remove("PYTHONPATH")
        .env("CLAUDE_PROJECT_DIR", dir)
        .env(pin::handover::MARKER_ENV, "1")
        // The child's output follows this run's, which has said already that the settings cannot be read.
        .envs(crate::config::notice::child_env())
        .status();
    Launched { exe, status }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn place_with(script: &str) -> (TempDir, PathBuf) {
        let root = TempDir::new("agents-harness-pinned-").expect("temp directory");
        let place = root.path.join("v9.9.9");
        std::fs::create_dir(&place).expect("directory");
        let exe = pin::exe::place_executable(&place);
        crate::process::test_exec::write_exec(&exe, script);
        (root, place)
    }

    #[test]
    fn the_child_gets_the_arguments_and_its_exit_code_comes_back() {
        // Passing example: the arguments reach the child, which sees `dir` as its cwd and as CLAUDE_PROJECT_DIR, and its
        // exit code is returned; the announcement receives the name of the location.
        let (root, place) = place_with(
            "#!/bin/sh\n[ \"$1 $2\" = \"template apply\" ] && [ \"$PWD\" = \"$CLAUDE_PROJECT_DIR\" ] && exit 3\nexit 4\n",
        );
        let dir = root.path.canonicalize().expect("canonicalize");
        let mut seen = String::new();
        let launched = launch(&dir, &place, &["template", "apply"], |name| {
            seen = name.to_string();
            String::new()
        });
        assert_eq!(seen, "v9.9.9");
        assert_eq!(launched.exe, pin::exe::place_executable(&place));
        assert_eq!(launched.status.expect("can be launched").code(), Some(3));
    }

    #[test]
    fn a_missing_executable_comes_back_as_an_error() {
        // Failing example: a location with no executable cannot be launched, which is reported as an error and not a panic.
        let root = TempDir::new("agents-harness-pinned-").expect("temp directory");
        let launched = launch(&root.path, &root.path.join("none"), &[], |_| String::new());
        assert!(launched.status.is_err());
    }
}
