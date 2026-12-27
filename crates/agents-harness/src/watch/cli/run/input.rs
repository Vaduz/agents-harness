//! The keyboard of the watch: raw mode and the key reader.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

use crate::watch::core::section::Update;
use crate::watch::io::terminal::{self, RawMode};

/// Raw mode and the key reader, which are taken and given back together: a child that asks a question (`ssh-add`) has to read the keyboard itself, and the
/// terminal is always restored on every way out (leaving raw mode set makes the shell afterwards look broken).
pub(super) struct Input {
    enabled: bool,
    raw: Option<RawMode>,
    keys: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}

impl Input {
    /// Only on a terminal; elsewhere no key is read.
    pub(super) fn new(enabled: bool) -> Input {
        Input {
            enabled,
            raw: None,
            keys: None,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(super) fn start(&mut self, updates: &Sender<Update>) {
        if !self.enabled || self.raw.is_some() {
            return;
        }
        self.raw = RawMode::enter();
        if self.raw.is_some() {
            self.stop = Arc::new(AtomicBool::new(false));
            self.keys = terminal::spawn_key_reader(updates.clone(), Arc::clone(&self.stop));
        }
    }

    /// Ends the key reader first, so nothing else is reading when the terminal goes back, and then restores the terminal.
    pub(super) fn suspend(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(keys) = self.keys.take() {
            let _ = keys.join();
        }
        self.raw = None;
    }
}
