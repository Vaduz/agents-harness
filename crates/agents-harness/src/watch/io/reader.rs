//! The reader threads: one per section (or group of sections), each sending its whole snapshot to the screen loop over one `mpsc` channel.
//!
//! A slow fetch must not stop the screen (a synchronous fetch stopped it for about 2 seconds, measured on
//! 2026-08-21). A thread per reader does this without an async runtime: a reader that blocks on a slow command blocks only itself.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::watch::core::section::Update;

/// How often a waiting reader looks at the stop flag.
const STOP_STEP: Duration = Duration::from_millis(50);

/// What one reader is: its name, how often it reads, and the function that reads. The list of these (`crates/agents-harness/src/watch/cli/readers.rs`) is the one place that says
/// what the screen loop watches, and `harness watch --once` runs the same list once each, synchronously, so that a reader added to the list appears in
/// both without the loop being rebuilt.
///
/// **`read` only observes.** It may start a tool, but only to read (`--version`, `ssh-add -l`, `ss -x`, `codex app-server`, a git fetch). It never sends a message, updates,
/// merges, installs, restarts, or writes to HOME, because `--once` runs it too and must not cause any of those. The reader of the clone group is the one that writes into the working tree, under `[watch] log_dir`: it removes the pid file of
/// a detached server whose process is gone, in `--once` too; in the loop it also writes the built marks and the state of the access log rows, and `--once` writes neither.
/// A cache is written only in the loop, to a file of the reader's own, and `--once` writes none. Actions belong to the verbs and the passes the screen loop starts.
/// A git fetch counts as observing: it writes only the remote-tracking refs under `.git` and does not touch the working tree (`--once --dry-run` fetches
/// and shows the difference too). A merge, an install, a restart, a send, and an update are not observing.
pub struct ReaderSpec {
    pub name: &'static str,
    pub interval: Duration,
    pub read: Box<dyn FnMut() -> Vec<Update> + Send>,
}

/// The set of running readers.
#[derive(Default)]
pub struct Readers {
    stop: Arc<AtomicBool>,
    handles: Vec<JoinHandle<()>>,
}

impl Readers {
    pub fn new() -> Readers {
        Readers::default()
    }

    /// Starts a reader named `name`: it calls `read` at once and then every `interval`, and sends what it returns. It ends when `stop` is called or
    /// the receiver is gone. `read` runs on the reader's own thread, so it may block.
    pub fn spawn<F>(&mut self, name: &str, interval: Duration, updates: Sender<Update>, mut read: F)
    where
        F: FnMut() -> Vec<Update> + Send + 'static,
    {
        let stop = Arc::clone(&self.stop);
        let spawned = thread::Builder::new().name(format!("watch-{name}")).spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                for update in read() {
                    if updates.send(update).is_err() {
                        return;
                    }
                }
                let until = Instant::now() + interval;
                while Instant::now() < until && !stop.load(Ordering::SeqCst) {
                    thread::sleep(STOP_STEP.min(until.saturating_duration_since(Instant::now())));
                }
            }
        });
        if let Ok(handle) = spawned {
            self.handles.push(handle);
        }
    }

    /// Starts the reader a `ReaderSpec` describes (`spawn` with its parts).
    pub fn spawn_spec(&mut self, spec: ReaderSpec, updates: Sender<Update>) {
        self.spawn(spec.name, spec.interval, updates, spec.read);
    }

    /// Tells every reader to stop, and waits up to `wait` in total for the ones that are not in the middle of a slow `read`. A reader still busy is left
    /// behind: the process is about to end.
    pub fn stop(self, wait: Duration) {
        self.stop.store(true, Ordering::SeqCst);
        let until = Instant::now() + wait;
        for handle in self.handles {
            while !handle.is_finished() && Instant::now() < until {
                thread::sleep(Duration::from_millis(5));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::section::Section;
    use crate::watch::core::types::{machine::ToolVersionRow, panel::WatchPanel};
    use std::sync::mpsc;

    #[test]
    fn a_reader_sends_snapshots_repeatedly_and_stops_on_request() {
        let (sender, receiver) = mpsc::channel();
        let mut readers = Readers::new();
        let mut round = 0;
        readers.spawn("tools", Duration::from_millis(10), sender, move || {
            round += 1;
            vec![Update::Section(Section::Tools(vec![ToolVersionRow {
                name: "claude".to_string(),
                version: Some(format!("1.0.{round}")),
                error: None,
                latest: None,
                latest_error: None,
            }]))]
        });
        let mut panel = WatchPanel::empty(0, 0, None);
        let mut seen = 0;
        while seen < 3 {
            match receiver
                .recv_timeout(crate::test_support::EVENT_LIMIT)
                .expect("a snapshot")
            {
                Update::Section(section) => {
                    panel.apply(section);
                    seen += 1;
                }
                other => panic!("{other:?}"),
            }
        }
        // The latest snapshot replaced the earlier ones whole.
        assert_eq!(panel.versions.len(), 1);
        assert!(panel.versions[0].version.as_deref().unwrap().starts_with("1.0."));
        readers.stop(crate::test_support::EVENT_LIMIT);
        // After stop the channel is closed (every sender was dropped with its thread).
        while let Ok(_pending) = receiver.recv_timeout(Duration::from_millis(500)) {}
        assert!(matches!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected)));
    }

    #[test]
    fn a_slow_reader_does_not_block_another() {
        let (sender, receiver) = mpsc::channel();
        let mut readers = Readers::new();
        readers.spawn("slow", Duration::from_secs(60), sender.clone(), || {
            thread::sleep(Duration::from_secs(600));
            Vec::new()
        });
        readers.spawn("fast", Duration::from_secs(60), sender, || {
            vec![Update::Section(Section::Sessions(Vec::new()))]
        });
        assert!(matches!(
            receiver.recv_timeout(crate::test_support::EVENT_LIMIT),
            Ok(Update::Section(Section::Sessions(_)))
        ));
        // Not waited for: stop returns with the slow reader still sleeping.
        let started = Instant::now();
        readers.stop(Duration::from_millis(300));
        assert!(started.elapsed() < crate::test_support::EVENT_LIMIT);
    }
}
