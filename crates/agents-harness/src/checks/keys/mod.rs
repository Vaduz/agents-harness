//! The key check: a stage that the runner holds itself, which stops a commit whose added lines look like they hold a
//! key (→ docs/decisions/checks.md#鍵の形をした行は-commit-前の検査の固定の工程が止める).
//!
//! It reads the added lines of what goes into the commit (the index; `GIT_INDEX_FILE`, which git passed to the hook,
//! reaches git as it is). No part of a line is kept or printed, also when the check itself fails: a failure names the
//! git command only.

mod allow;
mod report;
mod rules;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use super::row::{Row, round3};
use super::steps::Step;
use crate::config::{self, value::Value};
use crate::git_diff::{self, Line};
use crate::{msg, process};

use allow::{Entry, Fault, Marker};
use report::Finding;

pub const KEY_ID: &str = "key-check";
const GIT_TIMEOUT: u64 = 300;

/// Whether the settings leave the check on. `[git.pre_commit] enabled = false` ends the run before any stage, so it
/// is not looked at here.
pub fn enabled(values: &[(String, Value)]) -> bool {
    config::typed::truthy(values, "PRE_COMMIT_KEY_CHECK")
}

/// The standard output of `git <args>`. Err names the command only: what git printed can quote a file.
fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = process::git::command();
    command.args(args).current_dir(root).stdin(Stdio::null());
    match process::timed::run_prepared(&mut command, Duration::from_secs(GIT_TIMEOUT)) {
        Ok(done) if done.code == Some(0) => Ok(String::from_utf8_lossy(&done.stdout).into_owned()),
        _ => {
            let verb = args.iter().find(|arg| !arg.starts_with('-') && !arg.contains('='));
            Err(msg!(
                "check.keys.git_failed",
                "`git {verb}` が失敗し、追加した行に API キーや秘密鍵があるかを確認できないので、commit を止めた",
                verb = verb.copied().unwrap_or_default()
            ))
        }
    }
}

/// The added lines of the index against `base` (HEAD when None) that a rule matches, as (path, line number) → the
/// line. The others are not kept: a commit can add millions of lines.
fn added(root: &Path, base: Option<&str>) -> Result<BTreeMap<(String, u32), String>, String> {
    let mut args = git_diff::CONFIG.to_vec();
    // `--text`: a log with a NUL byte, and a file that an attribute marks as binary, are read too.
    args.extend(["diff", "--cached", "--no-renames", "--text", "-U0"]);
    args.extend(git_diff::FORM);
    args.extend(base);
    let diff = git(root, &args)?;
    let (mut path, mut lines) = (String::new(), BTreeMap::new());
    git_diff::read(&diff, |line| match line {
        Line::File(name) => path = name.to_string(),
        Line::Added { number, text } if !rules::find(text).is_empty() => {
            lines.insert((path.clone(), number), text.to_string());
        }
        Line::Added { .. } => {}
        Line::Outside(_) => {}
    });
    Ok(lines)
}

/// The other parents of the merge that the commit concludes, if it concludes one.
fn merge_heads(root: &Path) -> Result<Vec<String>, String> {
    let file = git(root, &["rev-parse", "--git-path", "MERGE_HEAD"])?;
    match std::fs::read_to_string(root.join(file.trim_end())) {
        Ok(heads) => Ok(heads.lines().map(str::to_string).collect()),
        Err(_) => Ok(Vec::new()),
    }
}

/// The lines the commit adds that a rule matches. In a merge, only those that no parent has: what a branch brings in was committed there.
fn new_lines(root: &Path) -> Result<BTreeMap<(String, u32), String>, String> {
    let mut lines = added(root, None)?;
    if lines.is_empty() {
        return Ok(lines);
    }
    for head in merge_heads(root)? {
        let against = added(root, Some(&head))?;
        lines.retain(|place, _| against.contains_key(place));
    }
    Ok(lines)
}

/// The files of the index.
fn tracked(root: &Path) -> Result<BTreeSet<String>, String> {
    Ok(git(root, &["ls-files", "-z"])?
        .split('\0')
        .map(str::to_string)
        .collect())
}

/// The entries of `key_check_allow` as the commit has them, and the text for the ones that cannot be used. Read from
/// the index, so that an entry takes effect only where a reviewer sees it.
fn exceptions(root: &Path) -> Result<(Vec<Entry>, Vec<String>), String> {
    let files = tracked(root)?;
    let settings = config::load::CONFIG_REL;
    if !files.contains(settings) {
        return Ok((Vec::new(), Vec::new()));
    }
    let text = git(root, &["cat-file", "blob", &format!(":{settings}")])?;
    let written = allow::entries(&text).map_err(|()| {
        msg!(
            "check.keys.settings_unreadable",
            "commit に入る {path} の [git.pre_commit] key_check_allow を読み取れないので、commit を止めた。TOML の形式で、配列を書く",
            path = settings
        )
    })?;
    let (mut entries, mut faults) = (Vec::new(), Vec::new());
    for (index, entry) in written.into_iter().enumerate() {
        match entry {
            Ok(entry) if files.contains(&entry.path) => entries.push(entry),
            Ok(_) => faults.push(report::entry(index + 1, Fault::NoFile)),
            Err(fault) => faults.push(report::entry(index + 1, fault)),
        }
    }
    Ok((entries, faults))
}

/// The findings of one added line.
fn judge(path: &str, number: u32, line: &str, entries: &[Entry]) -> Vec<Finding> {
    let found: BTreeSet<&'static str> = rules::find(line).into_iter().map(|(rule, _)| rule).collect();
    if found.is_empty() {
        return Vec::new();
    }
    let markers = allow::markers(line);
    let fault = markers.iter().find_map(|marker| match marker {
        Marker::UnknownRule => Some(Fault::UnknownRule),
        Marker::NoReason(_) => Some(Fault::NoReason),
        Marker::Allows(_) => None,
    });
    found
        .into_iter()
        .filter(|rule| !markers.contains(&Marker::Allows(rule)))
        .filter(|rule| !entries.iter().any(|entry| entry.path == path && entry.rule == *rule))
        .map(|rule| Finding {
            path: path.to_string(),
            line: number,
            rule,
            marker: fault,
        })
        .collect()
}

/// What the stage says when it stops the commit; empty when it passes.
fn problems(root: &Path) -> Result<String, String> {
    let lines = new_lines(root)?;
    let (entries, faults) = exceptions(root)?;
    let findings: Vec<Finding> = lines
        .iter()
        .flat_map(|((path, number), line)| judge(path, *number, line, &entries))
        .collect();
    Ok(report::text(&findings, &faults))
}

/// Runs the stage and returns a result in the same form as the other stages.
pub fn step(root: &Path, fixed_lane: &str) -> Row {
    let started = Instant::now();
    let (code, output) = match problems(root) {
        Ok(output) => (i32::from(!output.is_empty()), output),
        Err(why) => (1, why),
    };
    let stage = Step {
        id: KEY_ID.to_string(),
        cmd: msg!("check.keys.cmd", "固定のステップ（追加した行のキーの確認）"),
        lane: fixed_lane.to_string(),
        docs_only: false,
        git_env: false,
    };
    Row::ran(&stage, code, round3(started.elapsed().as_secs_f64()), output)
}
