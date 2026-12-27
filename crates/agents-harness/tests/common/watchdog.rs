//! The watchdog of the decision tables that start a throwaway tmux server (`src/test_watchdog.rs`, which the unit tests of the crate share), and the parts of the decision tables that check what is left after a kill.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::EVENT_LIMIT;

#[path = "../../src/test_watchdog.rs"]
mod shared;
#[allow(unused_imports)]
pub use shared::{Lifeline, Mocks, note_panes, watch};

// --- The decision tables of the leftovers after a kill ---------------------------------------------------------------

// A table that checks the watchdog runs a stand-in for a table that ends midway (an `#[ignore]` test of its own file) as another process, kills it, and judges what is left: with the watchdog the directory and everything in it are gone
// (the passing example), and without it the server and the mocks are still there after 3 seconds (the failing example). The parts below are the same in both files that do it (`tests/stop.rs`, `tests/restart.rs`). What the
// stand-in opens, what counts as "holding the directory" (`holders`: `ps` argv in one, `/proc` argv and HOME in the other), what must remain in the failing example, and how it is killed stay in the file.

/// The name that `--exact` takes for the test `name` written in the module `module_path` (give `module_path!()`): the module path without the leading crate name, which a test name does not have. A table that starts its own stand-in
/// by name gets the name right wherever the stand-in is moved to.
pub fn exact_name(module_path: &str, name: &str) -> String {
    match module_path.split_once("::") {
        Some((_, inner)) => format!("{inner}::{name}"),
        None => name.to_string(),
    }
}

/// Starts the stand-in `filter` (an `exact_name`) of this binary as another process, with the variable `held_env` set to `value` and `bare_env` set (so that the stand-in attaches no watchdog) unless `watched`. Its output goes to `log`;
/// `own_group` puts it in a process group of its own, which a kill of the group then reaches whole.
pub fn spawn_stand_in(
    filter: &str,
    held_env: &str,
    value: &Path,
    bare_env: &str,
    watched: bool,
    log: &Path,
    own_group: bool,
) -> Child {
    let out = fs::File::create(log).unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([filter, "--exact", "--ignored"])
        .env(held_env, value)
        .env_remove(bare_env)
        .stdin(Stdio::null())
        .stdout(out.try_clone().unwrap())
        .stderr(out);
    if own_group {
        command.process_group(0);
    }
    if !watched {
        command.env(bare_env, "1");
    }
    command.spawn().unwrap()
}

/// Waits until `ready` holds, for up to `EVENT_LIMIT`. Fails with `failure()` if the stand-in ends first or the time is up.
pub fn wait_stand_in(held: &mut Child, ready: impl Fn() -> bool, failure: impl Fn() -> String) {
    let deadline = Instant::now() + EVENT_LIMIT;
    while !ready() {
        assert!(
            held.try_wait().unwrap().is_none() && Instant::now() < deadline,
            "{}",
            failure()
        );
        sleep(Duration::from_millis(100));
    }
}

/// Waits until `holders(dir)` is empty and `dir` is gone, for up to `EVENT_LIMIT`. Returns what `holders` found last.
pub fn settle<T>(dir: &Path, holders: impl Fn(&Path) -> Vec<T>) -> Vec<T> {
    let deadline = Instant::now() + EVENT_LIMIT;
    loop {
        let left = holders(dir);
        if (left.is_empty() && !dir.exists()) || Instant::now() > deadline {
            return left;
        }
        sleep(Duration::from_millis(100));
    }
}

/// The passing example: with the watchdog, nothing holds `dir` and it is gone.
pub fn assert_cleaned_by_watchdog<T: std::fmt::Debug>(label: &str, dir: &Path, holders: impl Fn(&Path) -> Vec<T>) {
    let left = settle(dir, holders);
    assert!(
        left.is_empty() && !dir.exists(),
        "{label}: still left after the wait (the directory {}): {left:?}",
        if dir.exists() { "exists" } else { "does not exist" }
    );
}

/// The failing example waits this long after the kill before it looks at what is left.
pub const RESIDUE_WAIT: Duration = Duration::from_secs(3);
