//! Running a command on a pseudo terminal of its own until it ends or a time limit passes, for a program that does not work without a terminal.

use std::fs::File;
use std::io::Read as _;
use std::os::fd::{FromRawFd as _, OwnedFd};
use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::{Failure, STOP_GRACE, stop_group, wait_until};

/// The time the rest of the output is waited for after the command ended, when something it started still holds the terminal.
const DRAIN: Duration = Duration::from_millis(500);
/// Wide enough that an address is not broken over two lines.
const COLUMNS: u16 = 1000;

/// What the command wrote to the terminal, and its exit code (None when a signal ended it).
pub struct Terminal {
    pub code: Option<i32>,
    pub output: String,
}

/// The two ends of a new pseudo terminal.
fn open() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let (mut master, mut slave) = (0, 0);
    let size = libc::winsize {
        ws_row: 50,
        ws_col: COLUMNS,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: the two pointers are to integers of this frame, the name and the terminal settings are not asked for, and the size is only read.
    let failed = unsafe {
        libc::openpty(
            &raw mut master,
            &raw mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::from_ref(&size).cast_mut(),
        )
    } != 0;
    if failed {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: openpty succeeded, so both are open descriptors that nothing else owns.
    let ends = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    for fd in [master, slave] {
        // SAFETY: an open descriptor. A child gets the slave only as its standard streams, never the master.
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    Ok(ends)
}

/// Runs `command` with the terminal as its standard streams and as its controlling terminal, and cuts its process group off after `timeout`. Nothing is typed into the terminal. The caller sets the program, the arguments, the directory and the environment.
///
/// # Errors
/// The terminal or the command cannot be started, or the time limit passed (what was written until then comes with it).
pub fn run_on_terminal(mut command: Command, timeout: Duration) -> Result<Terminal, (Failure, String)> {
    let spawn = |err| (Failure::Spawn(err), String::new());
    let (master, slave) = open().map_err(spawn)?;
    command
        .stdin(Stdio::from(slave.try_clone().map_err(spawn)?))
        .stdout(Stdio::from(slave.try_clone().map_err(spawn)?))
        .stderr(Stdio::from(slave));
    // SAFETY: only async-signal-safe calls between fork and exec. The child leads a new session, and standard input is the terminal.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(spawn)?;
    // The command holds the slave end until it is dropped; the read of the master ends only when no one holds it.
    drop(command);
    let (send, receive) = mpsc::channel();
    let mut reader = File::from(master);
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        // An error is the end too: Linux gives EIO once the last holder of the slave closed it.
        while let Ok(count @ 1..) = reader.read(&mut buffer) {
            if send.send(buffer[..count].to_vec()).is_err() {
                break;
            }
        }
    });
    let status = wait_until(&mut child, timeout);
    if status.is_none() {
        stop_group(child.id(), STOP_GRACE);
        let _ = child.wait();
    }
    let mut bytes = Vec::new();
    while let Ok(chunk) = receive.recv_timeout(DRAIN) {
        bytes.extend(chunk);
    }
    let output = String::from_utf8_lossy(&bytes).into_owned();
    match status {
        Some(status) => Ok(Terminal {
            code: status.code(),
            output,
        }),
        None => Err((Failure::Timeout, output)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EVENT_LIMIT;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn the_command_has_a_terminal_and_its_output_and_exit_code_come_back() {
        let done = run_on_terminal(
            sh("[ -t 0 ] && [ -t 1 ] && echo terminal; echo err >&2; : </dev/tty && echo tty; exit 3"),
            EVENT_LIMIT,
        )
        .ok()
        .expect("started");
        assert_eq!(done.code, Some(3));
        for word in ["terminal", "err", "tty"] {
            assert!(done.output.contains(word), "{word}: {:?}", done.output);
        }
    }

    #[test]
    fn a_command_that_does_not_end_is_cut_off_with_what_it_wrote() {
        // Failing example; the passing one is above.
        let Err((failure, output)) = run_on_terminal(sh("echo asked; sleep 600"), Duration::from_secs(2)) else {
            panic!("it ended");
        };
        assert!(matches!(failure, Failure::Timeout));
        assert!(output.contains("asked"), "{output:?}");
    }
}
