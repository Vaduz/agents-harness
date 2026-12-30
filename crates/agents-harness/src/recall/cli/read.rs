//! Reads the kept conversations for the verbs: the sessions of a scope, narrowed by the flags, and the items of each (→ docs/decisions/recall.md#検索は追記だけのファイルを走査し語の部分一致で探す).
//!
//! Nothing here creates or writes anything.

use std::fs;
use std::path::{Path, PathBuf};

use super::args::Narrow;
use crate::clock::{now_ms, utc_offset_minutes};
use crate::clone_place::Here;
use crate::iso;
use crate::message::io::dirs::Dirs;
use crate::period::span_of;
use crate::recall::core::find::{Filter, SessionFilter, Windows, clone_name, prefilter_terms};
use crate::recall::core::item::{Head, Item};
use crate::recall::io::place::{recall_root, repo_dir};
use crate::recall::io::store::{entries, head_of, items};
use crate::stats::core::runs::runs_of;
use crate::tasks::core::forms::parse_issue;
use crate::tasks::io::store::TaskLog;
use crate::worker_clone::clone_dir_name;

/// The repositories a verb reads: the key and the directory of each.
pub fn repos(dirs: &Dirs, here: &Here, all: bool) -> Vec<(String, PathBuf)> {
    if !all {
        return vec![(here.repo.clone(), repo_dir(dirs, &here.repo))];
    }
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(recall_root(dirs))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| (entry.file_name().to_string_lossy().to_string(), entry.path()))
        .collect();
    found.sort();
    found
}

/// One kept session, read.
pub struct Kept {
    pub repo: String,
    pub head: Head,
    pub items: Vec<Item>,
    pub bytes: u64,
}

/// The sessions of `repos` that the filter accepts, with their items (only the items whose line holds the words of `terms`, for a search), oldest write first.
pub fn sessions(repos: &[(String, PathBuf)], filter: &SessionFilter, terms: &[String]) -> Vec<Kept> {
    let words = prefilter_terms(terms);
    let mut found = Vec::new();
    for (repo, dir) in repos {
        for entry in entries(dir) {
            let Some(head) = head_of(&entry.path) else {
                continue;
            };
            if !filter.matches(&head) {
                continue;
            }
            let items = items(&entry.path, &words);
            found.push(Kept {
                repo: repo.clone(),
                head,
                items,
                bytes: fs::metadata(&entry.path).map_or(0, |meta| meta.len()),
            });
        }
    }
    found
}

/// The spans in which the clone that was given the Issue held it, from the tasks log of this repository. The end of a task that is not over is a day after now.
pub fn windows(dirs: &Dirs, here: &Here, issue: &str, now: i64) -> Result<Windows, String> {
    let issue = parse_issue(issue)?;
    // The log under this key may be another repository's.
    let events = if crate::records::io::access::usable(dirs, &here.organizer_root) {
        TaskLog::of(dirs, &here.repo).read().0
    } else {
        Vec::new()
    };
    Ok(runs_of(&events)
        .into_iter()
        .filter(|run| run.issue == issue)
        .map(|run| {
            let end = run.accepted_ms.or(run.withdrawn_ms).unwrap_or(now + iso::DAY_MS);
            (run.clone, run.assigned_ms, end)
        })
        .collect())
}

/// The filters the flags stand for.
pub struct Asked {
    pub items: Filter,
    pub session: SessionFilter,
    pub windows: Option<Windows>,
}

/// Turns the flags into the filters, with `terms` as the words of the items.
pub fn asked(dirs: &Dirs, here: &Here, narrow: &Narrow, terms: &[String]) -> Result<Asked, String> {
    let now = now_ms();
    let span = narrow
        .period
        .as_ref()
        .map(|period| span_of(period, now, utc_offset_minutes(now)));
    Ok(Asked {
        items: Filter {
            terms: terms.to_vec(),
            who: narrow.who.clone(),
            from_ms: span.as_ref().map(|span| span.from_ms),
            to_ms: span.as_ref().map(|span| span.to_ms),
        },
        session: SessionFilter {
            role: narrow.role.clone(),
            clone: narrow
                .clone
                .clone()
                .or_else(|| narrow.worker.map(|number| clone_dir_name(&here.organizer_root, number))),
            agent: narrow.agent.clone(),
            session: narrow.session.clone(),
        },
        windows: narrow
            .issue
            .as_deref()
            .map(|issue| windows(dirs, here, issue, now))
            .transpose()?,
    })
}

/// The name of a clone for the output: the directory name.
pub fn clone_label(head: &Head) -> String {
    clone_name(head)
}

/// Whether the host still has the session's record, so that it can be resumed.
pub fn resumable(head: &Head) -> bool {
    Path::new(&head.host_path).is_file()
}

/// The command that resumes the session in its agent.
pub fn resume_command(head: &Head) -> String {
    if head.agent == crate::launch::CLAUDE {
        format!("claude --resume {}", head.session_id)
    } else {
        format!("codex resume {}", head.session_id)
    }
}
