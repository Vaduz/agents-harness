//! What a phase leaves outside the clone: the lock that keeps two phases from running in one clone, and the full output of each command (→ docs/decisions/phases.md#コマンドに渡す変数と出力は決まった形にする).
//!
//! The place is `<state>/agents-harness/phases/<repository key>/`, beside the messages, the tasks and the schedule, readable by the owner only. The newest `KEEP` outputs stay; older ones are deleted when a new one is written.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::message::core::ids::file_safe;
use crate::message::io::dirs::{Dirs, current, ensure_private};
use crate::message::io::lock::{self, Lock};
use crate::phases::core::plan::{Context, Ended};
use crate::phases::core::spec::Row;
use crate::worker_clone::repo_key;

/// How many outputs stay.
pub const KEEP: usize = 20;

/// The directory of the phases of the repository whose Organizer's clone is `settings_root`. Err is the reason when the state directory cannot be decided.
fn directory(dirs: &Dirs, settings_root: &Path) -> PathBuf {
    dirs.beside("phases").join(repo_key(settings_root))
}

/// Takes the lock of the clone, without waiting. None when another phase holds it (or the place cannot be made: then nothing runs rather than running without the lock).
pub fn take(context: &Context) -> Option<Lock> {
    let dirs = current().ok()?;
    let dir = directory(&dirs, &context.settings_root);
    ensure_private(&dir).ok()?;
    let name = context
        .clone
        .file_name()
        .map_or_else(|| "clone".to_string(), |name| name.to_string_lossy().to_string());
    lock::acquire(&dir.join(format!("{}.lock", file_safe(&name))), Duration::ZERO).ok()
}

/// Writes the full output of a command and returns where, after deleting the outputs older than the newest `KEEP`. None when it cannot be written (the output is then only what was shown).
pub fn write_output(context: &Context, row: &Row, ended: &Ended, output: &str) -> Option<PathBuf> {
    let dirs = current().ok()?;
    let dir = directory(&dirs, &context.settings_root);
    ensure_private(&dir).ok()?;
    prune(&dir, KEEP.saturating_sub(1));
    let name = format!(
        "{:013}-{}-{}.log",
        crate::clock::now_ms(),
        context.phase.name(),
        file_safe(&row.label)
    );
    let path = dir.join(name);
    let head = format!(
        "# {} {} ({}) in {}\n# {}\n\n",
        row.command,
        row.args.join(" "),
        context.phase.name(),
        context.clone.display(),
        ended.text()
    );
    fs::write(&path, format!("{head}{output}")).ok()?;
    Some(path)
}

/// Deletes the oldest outputs in `dir` until `keep` stay (the file names start with the time, so the name order is the time order).
fn prune(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut logs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "log"))
        .collect();
    logs.sort();
    let extra = logs.len().saturating_sub(keep);
    for old in &logs[..extra] {
        let _ = fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests;
