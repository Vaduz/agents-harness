//! Reading from child processes and git.
//!
//! Content (blobs, files, and the result of `git merge-file`) is handled as bytes and never converted to strings. The list
//! of paths is read as UTF-8, and unreadable bytes are replaced.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::{process, pytext};

/// Time to wait for a git read (seconds).
const GIT_TIMEOUT: u64 = 120;

// --- Child processes -------------------------------------------------------------------

/// Result of a child process (output stays as bytes).
pub struct Done {
    /// Exit code. None when the process ended by a signal.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
}

/// Starts `command` and gives up after `timeout` seconds. Returns None if it cannot be started or times out.
/// Standard output is received as bytes, and standard error is read and discarded (read to the end so the pipe does not
/// fill up). How standard input is handled is up to the caller.
pub fn run(mut command: Command, timeout: u64) -> Option<Done> {
    let raw = process::timed::run_prepared(&mut command, Duration::from_secs(timeout)).ok()?;
    Some(Done {
        code: raw.code,
        stdout: raw.stdout,
    })
}

// --- git -------------------------------------------------------------------------------
//
// --- git --------------------------------------------------------------------------------

/// Starts git in `root` and returns its standard output as bytes. Returns None if it cannot be started or fails.
pub fn git_bytes(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut command = process::git::command();
    command.arg("-C").arg(root).args(args).stdin(Stdio::null());
    match run(command, GIT_TIMEOUT) {
        Some(done) if done.code == Some(0) => Some(done.stdout),
        _ => None,
    }
}

/// The blobs each path took in the history of HEAD of `repo`. Newest first per path, each blob only once.
///
/// All paths are looked up with a single `git log --raw`. Versions that were deleted (a run of 0s) are not counted. Paths
/// are received in their original spelling, with `core.quotePath` turned off.
pub fn history_blobs(repo: &Path, pathspecs: &[String]) -> BTreeMap<String, Vec<String>> {
    history_blobs_at(repo, "HEAD", pathspecs)
}

/// `history_blobs()` with the end point of the history set to `rev` (the import of the template ledger reads the history up
/// to a chosen commit).
fn history_blobs_at(repo: &Path, rev: &str, pathspecs: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut table: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if pathspecs.is_empty() {
        return table;
    }
    let mut args = vec![
        "-c",
        "core.quotePath=false",
        "-c",
        "log.showRoot=true",
        "log",
        "--topo-order",
        "--no-renames",
        "--format=",
        "--raw",
        "--no-abbrev",
        rev,
        "--",
    ];
    args.extend(pathspecs.iter().map(String::as_str));
    let out = git_bytes(repo, &args).unwrap_or_default();
    let text = String::from_utf8_lossy(&out);
    for line in pytext::splitlines(&text) {
        if !line.starts_with(':') {
            continue;
        }
        let Some((meta, path)) = line.split_once('\t') else {
            continue;
        };
        let fields: Vec<&str> = meta.split_whitespace().collect();
        if fields.len() < 4 || fields[3].trim_matches('0').is_empty() {
            continue;
        }
        let seen = table.entry(path.to_string()).or_default();
        if !seen.iter().any(|oid| oid == fields[3]) {
            seen.push(fields[3].to_string());
        }
    }
    table
}

/// The blob of each path recorded in the index of `repo`.
pub fn index_blobs(repo: &Path, paths: &[String]) -> BTreeMap<String, String> {
    let mut table = BTreeMap::new();
    if paths.is_empty() {
        return table;
    }
    let pathspecs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let text =
        process::git::ls_files(repo, &["-s"], &pathspecs, GIT_TIMEOUT).map_or_else(String::new, |done| done.stdout);
    for line in pytext::splitlines(&text) {
        if let Some((meta, path)) = line.split_once('\t') {
            let fields: Vec<&str> = meta.split_whitespace().collect();
            if fields.len() >= 2 {
                table.insert(path.to_string(), fields[1].to_string());
            }
        }
    }
    table
}
