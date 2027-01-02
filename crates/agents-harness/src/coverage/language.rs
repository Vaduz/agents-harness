//! The flow for one language: read what the commit adds, get the report (measured or given with `--lcov`), count, judge, and
//! say it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::launch::{MISSING, measure_report};
use super::report::{print_notes, print_verdict, report_unreadable};
use super::run::Options;
use super::{diff, judge, lcov, measure, scope};
use crate::languages::{self, coverage::Coverage};
use crate::{git_diff, msg, process};

/// The upper limit of reading git (seconds).
const GIT_TIMEOUT: u64 = 60;

/// File → the lines the commit adds to it.
type Changed = BTreeMap<String, BTreeSet<u32>>;

/// The lines each changed file adds in the commit being made, and the files whose working tree differs from the index
/// (their line numbers do not match what the tests ran). None when git cannot be read.
fn staged_changes(root: &Path, spec: &Coverage) -> Option<(Changed, BTreeSet<String>)> {
    let patterns: Vec<String> = spec.extensions.iter().map(|ext| format!("*{ext}")).collect();
    // What the settings of the user could change is fixed: the form (`git_diff::FORM`), whether a moved file counts as
    // all new (`diff.renames`), and whether a source is read at all (`--text`: an attribute can call it binary).
    let mut staged = git_diff::CONFIG.to_vec();
    staged.extend(["diff", "--cached", "-U0"]);
    staged.extend(git_diff::FORM);
    staged.extend(["--find-renames", "--text", "--diff-filter=ACMR", "--"]);
    staged.extend(patterns.iter().map(String::as_str));
    let done = process::git::git(&staged, root, GIT_TIMEOUT).filter(process::Done::success)?;
    let changed = diff::added_lines(&done.stdout);
    let mut worktree = git_diff::CONFIG.to_vec();
    worktree.extend(["diff", "--name-only", "--"]);
    worktree.extend(patterns.iter().map(String::as_str));
    let differs = process::git::git(&worktree, root, GIT_TIMEOUT).filter(process::Done::success)?;
    let unstaged = differs.stdout.lines().map(str::to_string).collect();
    Some((changed, unstaged))
}

pub(super) fn run_language(root: &Path, spec: &Coverage, options: &Options, scope: &scope::Scope) -> i32 {
    let strict_exit = i32::from(options.strict);
    // Installing comes first: a CI that only installs the tools (`--install` with no staged change) must get them.
    if options.install && options.lcov.is_none() && languages::coverage::install_enabled() {
        for line in measure::install(root, spec, languages::tools::INSTALL_TIMEOUT) {
            println!("{}", line.unwrap_or_else(|failed| failed));
        }
    }
    let Some((mut changed, unstaged)) = staged_changes(root, spec) else {
        println!(
            "— {}",
            msg!(
                "coverage.git_failed",
                "{language}: commit の差分を読めないので、カバレッジを判定していない",
                language = spec.name
            )
        );
        return strict_exit;
    };
    changed.retain(|_, lines| !lines.is_empty());
    if changed.is_empty() && !options.always && options.lcov.is_none() {
        println!(
            "· {}",
            msg!(
                "coverage.nothing_changed",
                "{language}: 変えた {extensions} のファイルが無いので、カバレッジを測っていない",
                language = spec.name,
                extensions = spec.extensions.join(&msg!("coverage.list_separator", "・"))
            )
        );
        return 0;
    }
    let skipped: Vec<String> = changed
        .keys()
        .filter(|file| unstaged.contains(*file))
        .cloned()
        .collect();
    changed.retain(|file, _| !unstaged.contains(file));
    let report = match options.lcov.as_deref() {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => lcov::parse(&text, root),
            Err(_) => return report_unreadable(spec, path),
        },
        None => match measure_report(root, spec, options.parallel, options.always) {
            Ok(report) => report,
            Err(code) => return if code == MISSING { strict_exit } else { code },
        },
    };
    let (counted, unclosed) = scope::counted(&report, root, spec.name, scope);
    let verdict = judge::judge(&changed, &counted);
    let decision = judge::decide(
        &verdict,
        languages::coverage::min_changed(),
        languages::coverage::min_lines(),
    );
    print_notes(spec, &skipped, &unclosed);
    print_verdict(spec, &verdict, &decision);
    i32::from(decision == judge::Decision::Stop)
}
