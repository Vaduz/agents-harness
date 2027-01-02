//! The `World` of the real machine: the settings at HEAD, the sessions `harness sessions` reads, a lock in the state directory, a command, and the file the output goes to.

use std::path::{Path, PathBuf};

use super::execute::{Flow, Level, World, execute};
use crate::message::io::lock::Lock;
use crate::phases::core::guard::Seen;
use crate::phases::core::plan::Context;
use crate::phases::core::spec::{Row, Settings};
use crate::phases::io::{log, read, run, sessions};

/// Holds the lock of the clone for as long as the phase runs.
#[derive(Default)]
pub struct Real {
    held: Option<Lock>,
}

impl World for Real {
    fn settings(&self, root: &Path) -> Result<Settings, String> {
        read::read(root)
    }

    fn sessions(&self, clone: &Path) -> Vec<Seen> {
        sessions::seen_in(clone)
    }

    fn lock(&mut self, context: &Context) -> bool {
        self.held = log::take(context);
        self.held.is_some()
    }

    fn run(&mut self, context: &Context, row: &Row) -> run::Ran {
        run::run_row(context, row)
    }

    fn keep(&mut self, context: &Context, row: &Row, ran: &run::Ran) -> Option<PathBuf> {
        log::write_output(context, row, &ran.ended, &ran.output)
    }
}

/// Runs the phase of `context` for the operation that calls it, printing what happens (a line each on standard output, and a warning on standard error). `checking` is `--check`.
pub fn run_phase(context: &Context, checking: bool) -> Flow {
    run_with(context, checking, &mut |level, text| match level {
        Level::Info => println!("{text}"),
        Level::Warn => eprintln!("{text}"),
        Level::ByHand => {}
    })
}

/// The same, with the lines handed to `say` (a hook writes nothing of its own on standard output, which the host reads as JSON).
pub fn run_with(context: &Context, checking: bool, say: &mut dyn FnMut(Level, String)) -> Flow {
    execute(context, checking, &mut Real::default(), say)
}
