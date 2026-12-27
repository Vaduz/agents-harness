//! Pointing the command at a clone: `--worker <number>` is the Worker clone next to the Organizer's clone the command was typed in, and no `--worker` is the clone it was typed in.

use std::path::PathBuf;

use crate::clone_place::here;
use crate::msg;
use crate::worker_clone::clone_resolved;

/// The clone that the arguments point at, or the sentence for a Worker that is not there.
pub fn pointed(worker: Option<u32>) -> Result<PathBuf, String> {
    let here = here();
    let Some(number) = worker else {
        return Ok(here.root);
    };
    if !here.numbers.contains(&number) {
        return Err(msg!(
            "tmp_clean.no_such_worker",
            "Worker {number} の clone が、この clone（{name}）の隣に無い",
            number = number,
            name = here.name
        ));
    }
    Ok(clone_resolved(&here.organizer_root, number))
}

/// `harness tmp-clean`: clears the pointed clone, or only says what would go with `check`.
pub fn run_pointed(worker: Option<u32>, check: bool) -> i32 {
    match pointed(worker) {
        Ok(clone) => super::run::run(&clone, -1, !check),
        Err(problem) => {
            eprintln!("{problem}");
            1
        }
    }
}
