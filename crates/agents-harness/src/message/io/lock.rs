//! The one lock: an exclusive `flock` on a file, waited for up to a limit.
//!
//! Two kinds of work take it: appending to the log (and trimming it), and typing a notice into one target's pane (so that two senders cannot type into the same pane at once, and a message is not notified
//! twice). The lock goes when the file is closed, including when the process dies, so a crashed holder cannot leave it held.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::msg;

/// A held lock. It is released when this is dropped.
pub struct Lock {
    _file: File,
}

/// Takes the lock on `path` (made with mode 0600 when missing), waiting up to `wait`. The reason if it is not taken.
pub fn acquire(path: &Path, wait: Duration) -> Result<Lock, String> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(path)
        .map_err(|err| {
            msg!(
                "message.lock_open",
                "lock のファイル {path} を開けない: {err}",
                path = path.display(),
                err = err
            )
        })?;
    let start = Instant::now();
    loop {
        // SAFETY: the descriptor is open for as long as `file` lives.
        let taken = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
        if taken {
            return Ok(Lock { _file: file });
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(libc::EWOULDBLOCK) {
            return Err(msg!("message.lock_failed", "lock を取れない: {err}", err = err));
        }
        if start.elapsed() >= wait {
            return Err(msg!(
                "message.lock_timeout",
                "別の harness message が lock（{path}）を持っていて、{seconds} 秒待っても取れない。少し待って、もう一度実行する",
                path = path.display(),
                seconds = wait.as_secs()
            ));
        }
        sleep(Duration::from_millis(20));
    }
}

/// Whether another open file description holds the lock on `path` now. The lock is taken for an instant and let go, so a holder is not disturbed; a file that is missing or cannot be opened is not held.
pub fn is_held(path: &Path) -> bool {
    let Ok(file) = OpenOptions::new().read(true).open(path) else {
        return false;
    };
    // SAFETY: the descriptor is open for as long as `file` lives.
    let taken = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    !taken && io::Error::last_os_error().raw_os_error() == Some(libc::EWOULDBLOCK)
}

/// The limit for a take that must succeed. A take that succeeds returns at once, so the limit costs nothing then; it only has to outlast a child that another test thread forked while the lock was open and that has not
/// execed yet, because such a child holds the lock after the holder dropped it. Measured 2026-11-13 with 128 busy loops on 32 cores (a load average of about 70 from other work as well): starting and ending `/bin/true`
/// took 10 ms at the median, 33 ms at the 99th percentile and 91 ms at most over 1500 runs, so this is more than 300 times the worst start seen, and the earlier 50 and 100 ms were inside that tail.
#[cfg(test)]
pub const PATIENT: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    #[test]
    fn a_held_lock_blocks_a_second_taker_until_it_is_dropped() {
        // A taker that must fail is given a short limit: it cannot succeed while `first` is held, however slow the machine is. A taker that must succeed is given `PATIENT`.
        let scratch = TempDir::new("message-lock-").unwrap();
        let path = scratch.path.join("x.lock");
        let first = acquire(&path, PATIENT).unwrap();
        let blocked = acquire(&path, Duration::from_millis(50));
        assert!(blocked.is_err());
        drop(first);
        assert!(acquire(&path, PATIENT).is_ok());
        // A lock on another file is independent.
        let _held = acquire(&path, PATIENT).unwrap();
        assert!(acquire(&scratch.path.join("y.lock"), PATIENT).is_ok());
    }

    #[test]
    fn a_child_forked_while_the_lock_was_open_keeps_it_held_until_it_execs() {
        // Failing: a take with a limit shorter than the child's stay, made after the holder dropped the lock (the child stays until the test lets it go, so no clock decides this). Passing: a take after the child has execed.
        let scratch = TempDir::new("message-lock-").unwrap();
        let path = scratch.path.join("c.lock");
        let first = acquire(&path, PATIENT).unwrap();
        let (ready_read, ready_write) = pipe();
        let (release_read, release_write) = pipe();
        let mut command = Command::new("true");
        // SAFETY: the closure runs in the child between fork and exec and only calls `write` and `read`, which are async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                let byte = 1u8;
                libc::write(ready_write, std::ptr::from_ref(&byte).cast(), 1);
                let mut got = 0u8;
                libc::read(release_read, std::ptr::from_mut(&mut got).cast(), 1);
                Ok(())
            })
        };
        // `spawn` returns only after the exec, which waits for the release, so it runs on its own thread.
        let child = std::thread::spawn(move || command.status());
        let mut got = 0u8;
        // SAFETY: `ready_read` is an open descriptor and `got` is one byte.
        assert_eq!(
            unsafe { libc::read(ready_read, std::ptr::from_mut(&mut got).cast(), 1) },
            1
        );
        drop(first);
        assert!(
            acquire(&path, Duration::from_millis(20)).is_err(),
            "the forked child holds the lock after the holder dropped it"
        );
        let byte = 1u8;
        // SAFETY: `release_write` is an open descriptor and `byte` is one byte.
        assert_eq!(
            unsafe { libc::write(release_write, std::ptr::from_ref(&byte).cast(), 1) },
            1
        );
        assert!(child.join().unwrap().unwrap().success());
        assert!(acquire(&path, PATIENT).is_ok());
        for fd in [ready_read, ready_write, release_read, release_write] {
            // SAFETY: each descriptor was opened by `pipe` above and is closed once.
            unsafe { libc::close(fd) };
        }
    }

    /// A pipe whose two ends close on exec: (read end, write end).
    fn pipe() -> (i32, i32) {
        let mut ends = [0i32; 2];
        // `pipe2` makes the ends close-on-exec in one step, which is what keeps another test's forked child from holding them. macOS has no `pipe2`, so there the flag is set right after (a window the tests there accept).
        #[cfg(target_os = "linux")]
        // SAFETY: `ends` holds the two descriptors `pipe2` fills in.
        assert_eq!(unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) }, 0);
        #[cfg(not(target_os = "linux"))]
        {
            // SAFETY: `ends` holds the two descriptors `pipe` fills in, and `fcntl` only sets a flag on them.
            unsafe {
                assert_eq!(libc::pipe(ends.as_mut_ptr()), 0);
                for end in ends {
                    assert_eq!(libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC), 0);
                }
            }
        }
        (ends[0], ends[1])
    }

    #[test]
    fn a_lock_is_seen_as_held_only_while_someone_holds_it() {
        // Failing: a lock that is held, seen from another open file description. Passing: a lock nobody holds, a file that is missing, and the same lock after the holder let go (the probe itself leaves nothing held).
        let scratch = TempDir::new("message-lock-").unwrap();
        let path = scratch.path.join("w.lock");
        assert!(!is_held(&path));
        let first = acquire(&path, PATIENT).unwrap();
        assert!(is_held(&path));
        assert!(is_held(&path), "looking does not take it");
        drop(first);
        // A process another test thread forks at this instant holds the descriptor until it execs, so the release is waited for, up to `PATIENT`.
        let step = Duration::from_millis(20);
        let released = (0..PATIENT.as_millis() / step.as_millis()).any(|_| {
            let free = !is_held(&path);
            if !free {
                sleep(step);
            }
            free
        });
        assert!(released);
        assert!(acquire(&path, PATIENT).is_ok(), "the probe did not keep it");
    }
}
