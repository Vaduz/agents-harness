//! Running the rows of a table on a few threads, for the tables that start one process per row and whose rows do not depend on each other.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{Scope, ScopedJoinHandle};

/// The most threads one table starts. The test executables may run at the same time, and several clones check at once, so a table does not take the whole machine.
const THREADS: usize = 8;

/// Runs `check` on every row of a table and returns the lines to report, in the order of the table. `check` returns the lines of one row (none when the row passes). A row that panics does not stop the others: its panic message
/// is its line. The caller fails the test when anything is returned.
pub fn failing_rows<T: Sync>(rows: &[T], check: impl Fn(&T) -> Vec<String> + Sync) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let taken = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(row) = rows.get(index) else {
                return done;
            };
            let lines = catch_unwind(AssertUnwindSafe(|| check(row)))
                .unwrap_or_else(|panic| vec![format!("row {} of the table panicked: {}", index + 1, message(&*panic))]);
            done.push((index, lines));
        }
    };
    let mut done: Vec<(usize, Vec<String>)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS.min(rows.len()))
            .map(|_| spawn_named(scope, taken))
            .collect();
        threads
            .into_iter()
            .flat_map(|thread| thread.join().expect("a thread of the table"))
            .collect()
    });
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().flat_map(|(_, lines)| lines).collect()
}

/// `scope.spawn` under the name of the thread that calls it, which is the test's: what a thread of a test does not run
/// is recorded for the test (→ `not_run`).
pub fn spawn_named<'scope, T: Send + 'scope>(
    scope: &'scope Scope<'scope, '_>,
    work: impl FnOnce() -> T + Send + 'scope,
) -> ScopedJoinHandle<'scope, T> {
    let name = std::thread::current().name().unwrap_or("?").to_string();
    std::thread::Builder::new()
        .name(name)
        .spawn_scoped(scope, work)
        .expect("a thread of the test")
}

/// The text of a panic (`panic!` and the assertion macros give a `String` or a `&str`).
fn message(panic: &(dyn Any + Send)) -> &str {
    panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("a panic with no message")
}
