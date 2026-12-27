//! What `core::noninteractive` decides from, read from this hook's environment and from `/proc` of the claude above it. Where `/proc` is missing (macOS), no claude is found above the hook, so the argv
//! is empty and the hook waits.

use std::fs;

use crate::message::core::noninteractive::{self, Seen};
use crate::watch::io::processes::proc_cmdline;

/// Whether the claude `pid` (None: none found) that runs this hook is a non-interactive run.
pub fn is_noninteractive(pid: Option<i64>) -> bool {
    let pid = pid.and_then(|pid| u32::try_from(pid).ok());
    let argv = pid.map_or_default(proc_cmdline);
    let entrypoint = std::env::var("CLAUDE_CODE_ENTRYPOINT").ok();
    let attended = std::env::var("CLAUDE_CODE_SESSION_ATTENDED").ok();
    noninteractive::is_noninteractive(&Seen {
        entrypoint: entrypoint.as_deref(),
        attended: attended.as_deref(),
        argv: &argv,
        stdout_terminal: pid.and_then(stdout_terminal),
    })
}

/// Whether the standard output of `pid` is a terminal, from where `/proc/<pid>/fd/1` points. None when the link cannot be read.
fn stdout_terminal(pid: u32) -> Option<bool> {
    let target = fs::read_link(format!("/proc/{pid}/fd/1")).ok()?;
    let target = target.to_string_lossy();
    Some(target.starts_with("/dev/pts/") || target.starts_with("/dev/tty"))
}
