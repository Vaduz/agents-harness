//! `harness stats`: read the logs, total them up, and print the table (and write the page when asked).

use std::path::Path;

use super::args::Options;
use crate::clock::{now_ms, utc_offset_minutes};
use crate::clone_place::{Here, here};
use crate::events::io::store::{self, events_root};
use crate::message::io::dirs;
use crate::msg;
use crate::period::span_of;
use crate::stats::core::html;
use crate::stats::core::report::{Input, build};
use crate::stats::core::table;
use crate::stats::io::repository::{every_one, resolve_cwds, this_one};
use crate::stats::io::transcripts::Transcripts;
use crate::worker_clone::Place;

/// Where the command is typed, when it has a repository to speak of. A directory that is neither an Organizer's nor a Worker's clone (not a git clone, or one that reads as a Worker of two Organizers) has none: `--all` is the way to ask for the machine.
fn this_clone() -> Result<Here, String> {
    let here = here();
    if here.place == Place::Outside {
        return Err(msg!(
            "stats.repository_unknown",
            "ここは、Organizer の clone でも Worker の clone でもないので、リポジトリを決められない。マシン全体の報告は --all を付ける"
        ));
    }
    Ok(here)
}

pub fn stats(options: &Options) -> i32 {
    let here = if options.all {
        None
    } else {
        match this_clone() {
            Ok(here) => Some(here),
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
    let (scope, logs, foreign) = match &here {
        Some(here) => {
            let (log, foreign) = this_one(&dirs, here);
            (Some(log.repository.clone()), vec![log], foreign)
        }
        None => (None, every_one(&dirs), None),
    };
    let now = now_ms();
    let offset = utc_offset_minutes(now);
    let mut log = store::read(&events_root(&dirs), None, None);
    resolve_cwds(&mut log.records);
    let transcripts = Transcripts::of_this_user();
    let tokens = |identifier: &str, from: i64, to: i64| transcripts.tokens(identifier, from, to);
    let mut report = build(&Input {
        span: span_of(&options.period, now, offset),
        now_ms: now,
        offset_minutes: offset,
        begins_ms: log.begins_ms,
        skipped_lines: log.skipped,
        records: &log.records,
        scope: scope.as_ref(),
        logs,
        tokens: &tokens,
    });
    report.foreign = foreign;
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
