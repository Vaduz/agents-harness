//! A part that places executables that unit tests start (also used from the unit tests of sync::auto; → docs/decisions/devtools.md#判定表が置く実行ファイルは子プロセスに書かせる). Writing the content is
//! done by child processes (`cp`, `sh`), and this process does not open the file to place for writing.
//!
//! Unit tests run in parallel within one process, and every thread starts children. An fd that this process opened for writing is
//! inherited, until it is closed, by a child started by another thread, and stays until that child execs (O_CLOEXEC closes it
//! at exec). If that file is exec'd in the meantime, it cannot be started because of ETXTBSY (Text file busy), and sh exits with 126 (the full reason is in `copy_exec` of
//! tests/common). If the writing is left to a child process, the fd exists only in that child and disappears when
//! the child ends.

use std::fs;
use std::io::Write;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::tempdir::TempDir;

/// Places a copy of sleep at `to` (`to` remains in the started argv, so /proc cmdline can be searched for whether it remains).
pub(crate) fn copy_sleep(to: &Path) {
    let sleep = ["/usr/bin/sleep", "/bin/sleep"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .expect("sleep");
    let mut command = Command::new("cp");
    command.arg(sleep).arg(to);
    place(to, &mut command, b"");
}

/// Places an executable whose content is `body` at `path`.
pub(crate) fn write_exec(path: &Path, body: &str) {
    let mut command = Command::new("sh");
    command.args(["-c", "cat > \"$1\"", "sh"]).arg(path);
    place(path, &mut command, body.as_bytes());
}

/// Has `command` (passing `input` on stdin) write `path` and gives it execute permission. A file that already exists is removed first (the destination of the copy becomes
/// a new file and does not rewrite the previous file that is running).
fn place(path: &Path, command: &mut Command, input: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    if fs::symlink_metadata(path).is_ok() {
        fs::remove_file(path).expect("cannot remove the file that was already there");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start the writing child");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input)
        .expect("cannot write to stdin");
    let done = child.wait_with_output().expect("cannot wait for the end");
    assert!(
        done.status.success(),
        "cannot write {}: {}",
        path.display(),
        String::from_utf8_lossy(&done.stderr)
    );
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("executable permission");
}

/// Makes the child of `command` start with SIGTERM at its default action, whatever this process inherited. A signal set to be ignored is passed on through exec and
/// a shell cannot reset it with `trap`, so a test that expects "SIGTERM stops the child" (and a test that makes a child ignore it with `trap '' TERM`, which
/// is the other way round) must not depend on how the test run was started.
pub(crate) fn term_default(command: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    // SAFETY: the closure runs between fork and exec and calls only `signal`, which is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            libc::signal(libc::SIGTERM, libc::SIG_DFL);
            Ok(())
        });
    }
    command
}

/// Starts `command` as the leader of a new process group, so that `kill_group` can stop what the child starts as well. (A `flock <file> sleep` forks, and killing only `flock` leaves the `sleep`.)
pub(crate) fn own_group(command: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    command.process_group(0)
}

/// Kills the process group that `own_group` made for `child`, then reaps `child`.
pub(crate) fn kill_group(child: &mut std::process::Child) {
    // The child is not reaped yet, so its pid is still the group's number and no other group can have taken it.
    super::signal_group(child.id(), super::SIGKILL);
    let _ = child.wait();
}

/// The directory of `scratch_with_sleeper`: used as a path, and removed with its contents when this value is dropped
/// (also when the test fails). Keep the value for as long as the directory is needed: `let (_, sleeper) = …` removes it at once.
pub(crate) struct ScratchDir(TempDir);

impl Deref for ScratchDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0.path
    }
}

impl AsRef<Path> for ScratchDir {
    fn as_ref(&self) -> &Path {
        self
    }
}

/// A fresh scratch directory with a copy of sleep in it (see `alive`).
pub(crate) fn scratch_with_sleeper(name: &str) -> (ScratchDir, PathBuf) {
    let base = ScratchDir(TempDir::new(&format!("agents-harness-{name}-")).expect("temporary directory"));
    let sleeper = base.join(format!("{name}-sleeper"));
    copy_sleep(&sleeper);
    (base, sleeper)
}

/// Whether `/proc/<pid>` exists.
pub(crate) fn exists(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// The directory goes with the value, so a test that ends, passed or failed, leaves nothing in the temporary directory.
#[test]
fn the_directory_of_a_sleeper_is_removed_when_it_is_dropped() {
    let (base, sleeper) = scratch_with_sleeper("dropped");
    let path = base.to_path_buf();
    assert!(sleeper.is_file());
    drop(base);
    assert!(!path.exists());
}
