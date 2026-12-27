//! Starting a command of a language's toolchain, and asking it a question (shared by the coverage measurement and the
//! size measurement).

use std::path::Path;
use std::process::{Command, Stdio};

use crate::{pin, process};

/// How long probing the toolchain may take (seconds).
const PROBE_TIMEOUT: u64 = 60;

/// `program` run under mise when mise exists, so that the toolchain and the tools declared for the clone are the ones
/// found; otherwise `program` itself.
pub fn toolchain(program: &str) -> Command {
    match pin::exe::which("mise") {
        Some(mise) => {
            let mut command = Command::new(mise);
            command.args(["exec", "--", program]);
            command
        }
        None => Command::new(program),
    }
}

/// The standard output of `command` started from `root`. None when it cannot be started, does not finish in time, or exits
/// with other than 0.
pub fn output_of(root: &Path, mut command: Command) -> Option<String> {
    command.current_dir(root).stdin(Stdio::null());
    let raw = process::timed::run_prepared(&mut command, std::time::Duration::from_secs(PROBE_TIMEOUT)).ok()?;
    (raw.code == Some(0)).then(|| String::from_utf8_lossy(&raw.stdout).into_owned())
}
