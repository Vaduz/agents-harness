//! What the clone group asks of a dev server, whichever way it is run. The policy lives in `cli/tree`.
//!
//! The three ways a server is held are an npm script spawned as a child of the watch (`script_server`), one that outlives the watch (`detached_server`), and
//! one the harness does not spawn at all (`command_server`: argv lists for start, stop, and probe). The code above this trait does not know which it got.

use crate::msg;
use crate::watch::core::types::{clone::WatchServerRow, event::Mark};
use crate::watch::io::stream_command::Emit;

/// One server. Every method takes `&self`: the observer reads `row` once a second while another thread is in the middle of `start` or `stop`, so the state is behind the
/// implementation's own locks, held only briefly (never across a wait).
pub trait Server: Send + Sync {
    /// The panel row. **Reads little**: it is called every second, and the answer is already held (a detached server's pid file is read; a command server's probe is cached).
    fn row(&self) -> WatchServerRow;

    /// Starts it and returns once there is an answer (an address printed, an exit, or the timeout); true when it is running. Never panics.
    fn start(&self, emit: &Emit) -> bool;

    /// Stops it **and everything under it**, and says whether the port was actually given up.
    fn stop(&self, emit: &Emit) -> bool;

    /// Called when the watch exits: signals what must not outlive it, **without waiting** (a child spawned by the watch; a server that outlives the watch is left running).
    fn leave(&self) {}
}

/// Said by a `start` whose process could not be spawned (the program is not installed, the directory is gone). An ordinary mistake that belongs in the event log, not in a stack trace.
pub fn report_not_started(id: &str, error: impl std::fmt::Display, emit: &Emit) {
    emit(
        Mark::Error,
        msg!(
            "watch.server.not_started",
            "{id} を起動できなかった: {error}",
            id = id,
            error = error
        ),
        None,
    );
}
