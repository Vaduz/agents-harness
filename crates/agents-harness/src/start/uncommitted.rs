//! The harness's files that are not committed yet, and giving them to the Worker clones that `start` has just made (→ docs/decisions/restart.md#harness-start-は-init-していないリポジトリで端末なら-init-を聞き端末でなければ止まる).
//!
//! Right after `harness init` the files it placed are staged but neither committed nor pushed, and a Worker clone is made from origin, so it would have none of them: no role prompt, no wiring of the guard.
//! The files in question are those init places: the delivered list of `harness-pin.toml`, the seeds recorded in `.config/agent-harness-template.toml`, and the few files that name the pin and the settings.
//! The ones absent from HEAD are copied to the same paths in each clone made by this run (a symlink stays a symlink), and the paths are written to the clone's `.git/info/exclude`. With the exclude, a later
//! `git pull --ff-only` in that clone, after the Organizer has committed and pushed, replaces the files without a stop and the clone's `git status` does not offer them for a commit (measured: untracked files
//! stop the pull, and staged ones stop it when their content differs). A warning is printed whenever any of these files differs from HEAD. `start` commits and pushes nothing, and touches no clone that existed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::delivery::required::CLAUDE_SETTINGS;
use crate::delivery::template_ledger::record;
use crate::{git_status, msg, pin, process};

/// The time one `git status` may take (seconds). A git that does not answer gives the same answer as a git that cannot be read: nothing differs from HEAD, and nothing is untracked.
const GIT_TIMEOUT: u64 = 20;

/// The files that name the pin and the settings, which init places and neither list has.
const FIXED: [&str; 4] = [pin::PATH, record::RECORD, pin::CONF_D, CLAUDE_SETTINGS];

/// The strings of a TOML array of `table[key]`, or the keys of the table `table[key]`: what the two lists are made of. Empty when the file cannot be read.
fn names(file: &Path, key: &str, keys_of_table: bool) -> Vec<String> {
    let Some(table) = fs::read_to_string(file)
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
    else {
        return Vec::new();
    };
    match table.get(key) {
        Some(toml::Value::Array(items)) if !keys_of_table => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        Some(toml::Value::Table(rows)) if keys_of_table => rows.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// The harness's files of `root`, as paths from its root: the delivered list, the seeds of the record, and the fixed few.
fn harness_files(root: &Path) -> BTreeSet<String> {
    let mut all: BTreeSet<String> = FIXED.iter().map(|path| (*path).to_string()).collect();
    all.extend(names(&root.join(FIXED[0]), crate::pin::DELIVERED, false));
    all.extend(names(&root.join(FIXED[1]), "files", true));
    all
}

/// What differs from HEAD among the harness's files of `root`: (all of them, those that are not in HEAD at all). Only the paths that exist in the working tree. Empty outside a git work tree.
pub(super) fn changed(root: &Path) -> (Vec<String>, Vec<String>) {
    let files: Vec<String> = harness_files(root)
        .into_iter()
        .filter(|path| root.join(path).symlink_metadata().is_ok())
        .collect();
    if files.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut args = vec![
        "status",
        "--porcelain=v1",
        "-z",
        "--no-renames",
        "--untracked-files=all",
        "--",
    ];
    args.extend(files.iter().map(String::as_str));
    let Some(done) = process::git::git(&args, root, GIT_TIMEOUT).filter(process::Done::success) else {
        return (Vec::new(), Vec::new());
    };
    let (mut all, mut new) = (Vec::new(), Vec::new());
    for entry in git_status::parse_nul(&done.stdout) {
        if entry.is_added() || entry.is_untracked() {
            new.push(entry.path.clone());
        }
        all.push(entry.path);
    }
    (all, new)
}

/// The line of `.git/info/exclude` that ignores exactly `path` (anchored at the root, with the characters that a pattern reads escaped).
fn exclude_line(path: &str) -> String {
    let mut line = String::from("/");
    for (index, ch) in path.chars().enumerate() {
        if matches!(ch, '*' | '?' | '[' | ']' | '\\') || (index == 0 && matches!(ch, '#' | '!')) {
            line.push('\\');
        }
        line.push(ch);
    }
    line
}

/// Copies `paths` (relative to `from`) to the same paths under `to`, and writes them to the exclude file of the clone `to`. A path that already exists in `to` is left as it is. Returns how many were copied.
pub(super) fn give(from: &Path, to: &Path, paths: &[String]) -> std::io::Result<usize> {
    let mut copied = Vec::new();
    for path in paths {
        let (source, target) = (from.join(path), to.join(path));
        if target.symlink_metadata().is_ok() {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        if source.symlink_metadata()?.file_type().is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&source)?, &target)?;
        } else {
            fs::copy(&source, &target)?;
        }
        copied.push(path.clone());
    }
    if !copied.is_empty() {
        let exclude: PathBuf = to.join(".git/info/exclude");
        if let Some(parent) = exclude.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut text = fs::read_to_string(&exclude).unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        for path in &copied {
            text.push_str(&exclude_line(path));
            text.push('\n');
        }
        fs::write(&exclude, text)?;
        // A path the exclude cannot hide is taken back: the clone's own `.gitignore` (itself one of the copies) can re-include it with a `!` line, which wins over `.git/info/exclude`, and an untracked file
        // would stop the later pull (measured with the `log/.gitkeep` of the seed `.gitignore`). The file is a placeholder or the like, and the Organizer's commit brings it.
        let shown = visible(to, &copied);
        for path in &shown {
            fs::remove_file(to.join(path))?;
        }
        copied.retain(|path| !shown.contains(path));
    }
    Ok(copied.len())
}

/// Which of `paths` the clone `to` still shows as untracked (git status lists them), as paths from its root.
fn visible(to: &Path, paths: &[String]) -> Vec<String> {
    let mut args = vec!["status", "--porcelain=v1", "-z", "--untracked-files=all", "--"];
    args.extend(paths.iter().map(String::as_str));
    let Some(done) = process::git::git(&args, to, GIT_TIMEOUT) else {
        return Vec::new();
    };
    git_status::parse_nul(&done.stdout)
        .into_iter()
        .filter(git_status::Entry::is_untracked)
        .map(|entry| entry.path)
        .collect()
}

/// The separator of a list in the display language.
pub(super) fn list_separator() -> String {
    msg!("start.list_separator", "、")
}

/// The warning: some of the harness's files differ from HEAD, so origin and the clones that exist do not have them. `given` names the clones that this run made and gave the files to.
pub(super) fn warning(changed: &[String], given: &[&Path]) -> String {
    let examples: Vec<&str> = changed.iter().take(3).map(String::as_str).collect();
    let mut line = msg!(
        "start.uncommitted",
        "ハーネスのファイル {count} 件が commit されていない（{examples}{more}）。commit して push するまで、origin と既にある clone には無い",
        count = changed.len(),
        examples = examples.join(&list_separator()),
        more = if changed.len() > examples.len() {
            format!("{}…", list_separator())
        } else {
            String::new()
        }
    );
    if !given.is_empty() {
        let names: Vec<String> = given.iter().map(|path| path.display().to_string()).collect();
        line.push_str(&msg!(
            "start.uncommitted_given",
            "。この実行で作った Worker の clone（{names}）には、それをコピーした（.git/info/exclude に書いたので git は追跡しない。commit して push した後、その clone で `git pull --ff-only` を実行すると追跡される）",
            names = names.join(&list_separator())
        ));
    }
    line
}

#[cfg(test)]
mod tests;
