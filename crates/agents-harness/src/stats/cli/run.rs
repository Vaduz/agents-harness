//! `harness stats`: read the logs, total them up, and print the table (and write the page when asked).

use std::collections::BTreeSet;
use std::path::Path;

use super::args::Options;
use crate::clock::{now_ms, utc_offset_minutes};
use crate::clone_place::here;
use crate::events::io::store::{self, events_root};
use crate::message::io::dirs;
use crate::msg;
use crate::period::span_of;
use crate::stats::core::html;
use crate::stats::core::report::{Input, IssueRun, build};
use crate::stats::core::runs::runs_of;
use crate::stats::core::table;
use crate::stats::io::transcripts::Transcripts;
use crate::tasks::io::store::repos;
use crate::worker_clone::Place;
use crate::worker_clone::{clone_path, clones_parent, repo_name};

/// The clones the report of the repository the command is typed in is about: the Organizer's clone and the Worker clones next to it, as `clone_place` reads them, so the two commands never disagree on what a repository is.
/// A directory that is neither (not a git clone, or one that reads as a Worker of two Organizers) has no repository to speak of: `--all` is the way to ask for the machine.
fn this_repository() -> Result<BTreeSet<String>, String> {
    let here = here();
    if here.place == Place::Outside {
        return Err(msg!(
            "stats.repository_unknown",
            "ここは、Organizer の clone でも Worker の clone でもないので、リポジトリを決められない。マシン全体の報告は --all を付ける"
        ));
    }
    let organizer = repo_name(&here.organizer_root);
    let parent = clones_parent(&here.organizer_root);
    let mut clones = BTreeSet::from([organizer.clone()]);
    for number in &here.numbers {
        if let Some(name) = clone_path(parent, &organizer, number).file_name() {
            clones.insert(name.to_string_lossy().to_string());
        }
    }
    Ok(clones)
}

fn runs_in_logs(dirs: &dirs::Dirs) -> Vec<IssueRun> {
    repos(dirs)
        .into_iter()
        .flat_map(|(_, _, log)| runs_of(&log.read().0))
        .collect()
}

pub fn stats(options: &Options) -> i32 {
    let scope = if options.all {
        None
    } else {
        match this_repository() {
            Ok(clones) => Some(clones),
            Err(message) => {
                eprintln!("{message}");
                return 1;
            }
        }
    };
    let dirs = match dirs::current() {
        Ok(dirs) => dirs,
        Err(message) => {
            eprintln!("{message}");
            return 1;
        }
    };
    let now = now_ms();
    let offset = utc_offset_minutes(now);
    let log = store::read(&events_root(&dirs), None, None);
    let transcripts = Transcripts::of_this_user();
    let tokens = |identifier: &str, from: i64, to: i64| transcripts.tokens(identifier, from, to);
    let report = build(&Input {
        span: span_of(&options.period, now, offset),
        now_ms: now,
        offset_minutes: offset,
        begins_ms: log.begins_ms,
        skipped_lines: log.skipped,
        records: &log.records,
        scope: scope.as_ref(),
        runs: runs_in_logs(&dirs),
        tokens: &tokens,
    });
    let label = if options.all {
        msg!("stats.scope_machine", "マシン全体")
    } else {
        msg!("stats.scope_repository", "このリポジトリ")
    };
    print!("{}", table::render(&report, &label, options.sections));
    if let Some(path) = &options.html {
        let page = html::render(&report, &label, options.sections);
        if let Err(err) = std::fs::write(Path::new(path), page) {
            eprintln!(
                "{}",
                msg!(
                    "stats.html_write_failed",
                    "{path} に書けない: {err}",
                    path = path,
                    err = err
                )
            );
            return 1;
        }
        println!("\n{}", msg!("stats.html_written", "HTML を書いた: {path}", path = path));
    }
    0
}
