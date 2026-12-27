//! A live process that stands for a Claude Code session: the start time of a process as a record of the host writes it, a process that sleeps (killed when dropped), and the start of a script that retries while the file is busy.

use std::fs;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

/// The start time of a process (the 22nd field of `/proc/<pid>/stat`).
pub fn start_ticks(pid: u32) -> String {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap()
        .to_string()
}

pub struct Sleeper(pub Child);

/// Starts the script, trying again while another test's fork holds the file it has just written open ("text file busy"), and returns once its command line and environment can be read (`wait_for_environment`).
pub fn spawn_retrying(path: &Path) -> Child {
    let started = std::time::Instant::now();
    while started.elapsed() < super::EVENT_LIMIT {
        if let Ok(child) = Command::new(path).spawn() {
            super::wait_for_environment(child.id());
            return child;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the script did not start: {}", path.display());
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
