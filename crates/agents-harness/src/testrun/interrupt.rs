//! SIGINT, SIGTERM, SIGHUP and SIGPIPE (the reader of the output is gone) while the tests run. The signal is only remembered here; the loops that wait for a child read it and end the child's process group,
//! which a signal from the terminal does not reach (every child runs in a group of its own). SIGKILL cannot be handled: it leaves the children running.

use std::sync::atomic::{AtomicI32, Ordering};

static RECEIVED: AtomicI32 = AtomicI32::new(0);
/// SIGPIPE is among them because `main` leaves it at its default action, which would end this process at its next line and leave the children running.
const SIGNALS: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGPIPE];

extern "C" fn remember(signal: libc::c_int) {
    RECEIVED.store(signal, Ordering::SeqCst);
}

/// Holds the handlers from `new` until drop, which puts the former ones back.
pub struct Guard {
    previous: [libc::sighandler_t; SIGNALS.len()],
}

impl Guard {
    pub fn new() -> Guard {
        RECEIVED.store(0, Ordering::SeqCst);
        let handler = remember as extern "C" fn(libc::c_int) as libc::sighandler_t;
        // SAFETY: the handler only stores into an atomic, which is allowed inside a signal handler.
        let previous = SIGNALS.map(|signal| unsafe { libc::signal(signal, handler) });
        Guard { previous }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        for (signal, previous) in SIGNALS.into_iter().zip(self.previous) {
            // SAFETY: restores the handler that `signal` returned for the same signal.
            unsafe { libc::signal(signal, previous) };
        }
    }
}

/// The signal received since the guard was made.
pub fn received() -> Option<i32> {
    Some(RECEIVED.load(Ordering::SeqCst)).filter(|signal| *signal != 0)
}
