//! Preparing the Worker clones for the launch: making the missing ones from origin, giving the uncommitted harness files to the ones made by this run, and warning about them.

use std::io::Write;

use super::Setup;
use super::uncommitted;
use crate::clone_prepare::prepare;
use crate::msg;

/// Prepares the Worker clones, gives the uncommitted harness files to each clone made by this run, and warns about them. Err(exit code) when it stops.
pub(super) fn prepare_all(setup: &Setup, clones: &[&std::path::PathBuf], origin: &str) -> Result<(), i32> {
    // The harness's files that are not committed yet (right after `harness init`) are given to each clone made by this run, so that a Worker has its role prompt and the wiring of the guard; and they are
    // always warned about (→ `uncommitted`).
    let (changed, new) = uncommitted::changed(setup.root);
    let mut given: Vec<&std::path::Path> = Vec::new();
    for worker in clones {
        let created = !worker.is_dir();
        if let Err(problem) = prepare(worker, origin, setup.root) {
            eprintln!("{problem}");
            return Err(1);
        }
        if created && !new.is_empty() {
            if let Err(err) = uncommitted::give(setup.root, worker, &new) {
                eprintln!(
                    "{}",
                    msg!(
                        "start.give_failed",
                        "Worker の clone {path} にハーネスのファイルをコピーできない: {err}",
                        path = worker.display(),
                        err = err
                    )
                );
                return Err(1);
            }
            given.push(worker.as_path());
        }
    }
    if !changed.is_empty() {
        let _ = std::io::stdout().flush();
        eprintln!("{}", uncommitted::warning(&changed, &given));
    }
    Ok(())
}
