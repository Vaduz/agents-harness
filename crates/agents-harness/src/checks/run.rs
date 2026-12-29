//! Running the stages: a lane in series, the lanes in parallel, the wiring stage before them, and the record of the elapsed
//! time.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use super::keys;
use super::launch::run_step;
use super::plan::{at_once, lane_parallel};
use super::progress::{Progress, plan_lines};
use super::row::Row;
use super::steps::Step;
use super::wiring;
use crate::clock;
use crate::config::value::Value;
use crate::pyjson::{self, value::Json};

const LOG_DIR: &str = "log/test";

/// Runs one lane in series. When one fails, the following ones of that lane are not started (failFast).
fn run_lane(root: &Path, steps: &[Step], progress: &Progress) -> Vec<Row> {
    let mut rows = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let row = run_step(root, step, progress);
        let failed = row.failed();
        rows.push(row);
        if failed {
            for skipped in &steps[index + 1..] {
                let row = Row::not_started(skipped);
                progress.finished(&row);
                rows.push(row);
            }
            break;
        }
    }
    rows
}

/// Runs lanes `parallel` at a time. The results are in lane order, whatever order the lanes finish in.
fn run_lanes(root: &Path, lanes: &[(String, Vec<Step>)], parallel: usize, progress: &Progress) -> Vec<Row> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Vec<Row>>>> = Mutex::new((0..lanes.len()).map(|_| None).collect());
    thread::scope(|scope| {
        for _ in 0..at_once(parallel, lanes.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some((_, steps)) = lanes.get(index) else { break };
                    let rows = run_lane(root, steps, progress);
                    results.lock().expect("result slots")[index] = Some(rows);
                }
            });
        }
    });
    results
        .into_inner()
        .expect("result slots")
        .into_iter()
        .flatten()
        .flatten()
        .collect()
}

/// Appends the elapsed time to JSONL (C30). Even if it cannot be written, the result of the checks does not change.
fn record(root: &Path, mode: &str, rows: &[Row]) {
    let directory = root.join(LOG_DIR);
    if fs::create_dir_all(&directory).is_err() {
        return;
    }
    let stamp = clock::local(clock::now(), 'T');
    let Ok(mut handle) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join(format!("times-{mode}.jsonl")))
    else {
        return;
    };
    for row in rows {
        let line = Json::object(vec![
            ("ts", Json::str(&stamp)),
            ("mode", Json::str(mode)),
            ("step", Json::str(&row.id)),
            ("lane", Json::str(&row.lane)),
            ("wall", Json::Float(row.wall)),
            ("ok", Json::Bool(row.passed())),
            ("skipped", Json::Bool(row.is_not_started())),
        ]);
        let _ = writeln!(handle, "{}", pyjson::dump::dumps_with(&line, None, false));
    }
}

/// Runs the lanes while a second thread redraws the live region every second, so that the time of a running stage moves.
/// Without the live region, the thread has nothing to do and is not started.
fn run_with_ticker(root: &Path, lanes: &[(String, Vec<Step>)], parallel: usize, progress: &Progress) -> Vec<Row> {
    if !progress.has_screen() {
        return run_lanes(root, lanes, parallel, progress);
    }
    let over = AtomicBool::new(false);
    thread::scope(|scope| {
        let ticker = scope.spawn(|| {
            let mut waited = 0;
            while !over.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(100));
                waited += 1;
                if waited == 10 {
                    waited = 0;
                    progress.tick();
                }
            }
        });
        let rows = run_lanes(root, lanes, parallel, progress);
        over.store(true, Ordering::SeqCst);
        let _ = ticker.join();
        rows
    })
}

/// The stages that the runner holds itself, in the order they run.
pub(super) fn fixed_ids(values: &[(String, Value)]) -> Vec<&'static str> {
    let mut ids = vec![wiring::WIRING_ID];
    if keys::enabled(values) {
        ids.push(keys::KEY_ID);
    }
    ids
}

/// Runs the stages and returns the results in the order of `--json`: the stages the runner holds itself, then the
/// lanes.
///
/// The stages the runner holds itself (`fixed_ids`) run even if steps is empty. A finding of the key check starts no
/// lane: a linter or a test could print the line. The elapsed time record is written only when a step ran.
pub(super) fn run_stages(
    root: &Path,
    mode: &str,
    lanes: &[(String, Vec<Step>)],
    values: &[(String, Value)],
    progress: &Progress,
) -> Vec<Row> {
    let parallel = lane_parallel(values, lanes.len());
    for line in plan_lines(mode, lanes, &fixed_ids(values), parallel) {
        progress.line(&line);
    }
    progress.started(wiring::WIRING_LANE, wiring::WIRING_ID);
    let wiring = wiring::step(root);
    progress.finished(&wiring);
    let mut results = vec![wiring];
    if keys::enabled(values) {
        progress.started(wiring::WIRING_LANE, keys::KEY_ID);
        let found = keys::step(root, wiring::WIRING_LANE);
        progress.finished(&found);
        let stopped = found.failed();
        results.push(found);
        if stopped {
            for step in lanes.iter().flat_map(|(_, steps)| steps) {
                let row = Row::not_started(step);
                progress.finished(&row);
                results.push(row);
            }
            progress.end();
            return results;
        }
    }
    if !lanes.is_empty() {
        let rows = run_with_ticker(root, lanes, parallel, progress);
        progress.end();
        record(root, mode, &rows);
        results.extend(rows);
    }
    results
}
