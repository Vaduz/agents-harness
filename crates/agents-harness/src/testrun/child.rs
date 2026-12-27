//! Waiting for a child that runs in a process group of its own, until it ends, the deadline passes or a signal arrives; in the last two cases the whole group is ended.

use std::process::{Child, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use super::interrupt;
use crate::process::{SIGKILL, SIGTERM, ended_unreaped, signal_group};

/// Between SIGTERM and SIGKILL. Shorter than the grace of the runners that may have started this one, so the children are gone before this process is killed.
const GRACE: Duration = Duration::from_millis(500);
/// How often the loops look at their children.
pub const POLL: Duration = Duration::from_millis(10);

/// Why a run has to end before its children do.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Stop {
    Timeout,
    Signal(i32),
}

pub fn stop_reason(deadline: Instant) -> Option<Stop> {
    if let Some(signal) = interrupt::received() {
        return Some(Stop::Signal(signal));
    }
    (Instant::now() >= deadline).then_some(Stop::Timeout)
}

/// Ends the groups of `children`, none of which may have been reaped (a reaped pid can belong to another process), and reaps them.
pub fn stop_all<'a>(children: impl Iterator<Item = &'a mut Child>) {
    let mut children: Vec<&mut Child> = children.collect();
    for child in &children {
        signal_group(child.id(), SIGTERM);
    }
    let until = Instant::now() + GRACE;
    while Instant::now() < until && children.iter().any(|child| !ended_unreaped(child.id())) {
        thread::sleep(POLL);
    }
    for child in &mut children {
        signal_group(child.id(), SIGKILL);
        let _ = child.wait();
    }
}

/// The exit status of `child`, or why it was ended.
pub fn wait(child: &mut Child, deadline: Instant) -> Result<ExitStatus, Stop> {
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Ok(status);
        }
        if let Some(stop) = stop_reason(deadline) {
            stop_all(std::iter::once(child));
            return Err(stop);
        }
        thread::sleep(POLL);
    }
}
