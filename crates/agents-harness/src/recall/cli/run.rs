//! The verbs of `harness recall`: search, show, list and sweep (`import` is in `import`).
//!
//! Every verb that reads sweeps the repository it was typed in first (the sessions that ended without a Stop are collected, and the files past their time are removed), so a search does not depend on a hook having run. `--all` widens what is read, not
//! what is swept.

use std::path::PathBuf;

use serde_json::json;

use super::args::{Command, Narrow};
use super::out::{Hit, list_line, note, plain, search_json, search_text, session_json, show_json, show_text};
use super::read::{Kept, asked, repos, sessions};
use crate::clock::now_ms;
use crate::clock::utc_offset_minutes;
use crate::clone_place::{Here, here};
use crate::message::io::dirs::{self, Dirs};
use crate::msg;
use crate::recall::core::find::{SessionFilter, excerpt, in_windows, time_of};
use crate::recall::io::errors;
use crate::recall::io::place::{errors_file, repo_dir};
use crate::recall::io::settings::{self, Settings};
use crate::recall::io::sweep::sweep;
use crate::records::io::access::{Use, access};

/// The most bytes a sweep typed by hand reads in all.
const SWEEP_CAP: u64 = 512 * 1024 * 1024;

/// The repositories to read: without `--all`, none when the records under this repository's key are not its own.
fn own(repos: Vec<(String, PathBuf)>, all: bool, usable: bool) -> Vec<(String, PathBuf)> {
    if all || usable { repos } else { Vec::new() }
}

fn fail(message: String) -> i32 {
    eprintln!("{message}");
    1
}

/// Sweeps this repository, when the setting allows it and the records under its key are its own (a sweep removes what is past its time). A failure is in the errors file, not in the output.
fn refresh(dirs: &Dirs, here: &Here, settings: Settings, writable: bool) {
    if settings.enabled && writable {
        sweep(
            &repo_dir(dirs, &here.repo),
            &errors_file(dirs),
            settings.keep_days,
            now_ms(),
            SWEEP_CAP,
        );
    }
}

pub fn run(command: &Command) -> i32 {
    let dirs = match dirs::current() {
        Ok(dirs) => dirs,
        Err(message) => return fail(message),
    };
    let here = here();
    let settings = settings::read();
    let used = match command {
        Command::Sweep => Use::Write,
        Command::Import { check, .. } => Use::writing(*check),
        Command::Search { .. } | Command::Show { .. } | Command::List { .. } => Use::Read,
    };
    let records = access(&dirs, &here, used);
    records.say();
    let (usable, writable) = (records.usable, records.writable);
    match command {
        // What writes into the records stops; what reads goes on and finds none of them.
        Command::Sweep | Command::Import { .. } if !usable => 1,
        Command::Sweep => sweep_verb(&dirs, &here, settings),
        Command::Import { check, agent, json } => {
            super::import::import(&dirs, &here, settings, *check, agent.as_deref(), *json)
        }
        Command::Search {
            terms,
            narrow,
            width,
            limit,
        } => {
            refresh(&dirs, &here, settings, writable);
            search(&dirs, &here, terms, narrow, *width, *limit, usable)
        }
        Command::Show { session, narrow } => {
            refresh(&dirs, &here, settings, writable);
            show(&dirs, &here, session, narrow, usable)
        }
        Command::List { narrow } => {
            refresh(&dirs, &here, settings, writable);
            list(&dirs, &here, narrow, settings, usable)
        }
    }
}

fn sweep_verb(dirs: &Dirs, here: &Here, settings: Settings) -> i32 {
    if !settings.enabled {
        println!(
            "{}",
            msg!(
                "recall.sweep_off",
                "保管は止めてある（[recall] enabled = false）ので、何もしなかった"
            )
        );
        return 0;
    }
    let swept = sweep(
        &repo_dir(dirs, &here.repo),
        &errors_file(dirs),
        settings.keep_days,
        now_ms(),
        SWEEP_CAP,
    );
    println!(
        "{}",
        msg!(
            "recall.swept",
            "回収した: セッション {sessions} 個・{items} 件。残す期間を過ぎて削除した: {removed} 個。失敗: {failures} 件",
            sessions = swept.sessions,
            items = swept.items,
            removed = swept.removed.len(),
            failures = swept.failures
        )
    );
    0
}

fn search(
    dirs: &Dirs,
    here: &Here,
    terms: &[String],
    narrow: &Narrow,
    width: usize,
    limit: usize,
    usable: bool,
) -> i32 {
    let want = match asked(dirs, here, narrow, terms) {
        Ok(want) => want,
        Err(message) => return fail(message),
    };
    let kept = sessions(
        &own(repos(dirs, here, narrow.all), narrow.all, usable),
        &want.session,
        terms,
    );
    let mut found: Vec<(i64, &Kept, &crate::recall::core::item::Item)> = Vec::new();
    for session in &kept {
        for item in &session.items {
            let in_span = want
                .windows
                .as_ref()
                .is_none_or(|windows| in_windows(windows, &session.head, item));
            if in_span && want.items.matches(item) {
                found.push((time_of(item).unwrap_or(0), session, item));
            }
        }
    }
    // The newest first; among equal times the order they were read in stays.
    found.sort_by_key(|(at, _, _)| std::cmp::Reverse(*at));
    let total = found.len();
    let hits: Vec<Hit> = found
        .into_iter()
        .take(limit)
        .map(|(_, kept, item)| Hit {
            kept,
            item,
            excerpt: excerpt(&item.text, terms, width),
        })
        .collect();
    if narrow.json {
        println!("{}", search_json(&hits, total));
    } else {
        println!(
            "{}",
            search_text(&hits, total, utc_offset_minutes(now_ms()), narrow.all)
        );
    }
    0
}

fn show(dirs: &Dirs, here: &Here, session: &str, narrow: &Narrow, usable: bool) -> i32 {
    let mut narrow = narrow.clone();
    narrow.session = Some(session.to_string());
    let want = match asked(dirs, here, &narrow, &[]) {
        Ok(want) => want,
        Err(message) => return fail(message),
    };
    let mut kept = sessions(
        &own(repos(dirs, here, narrow.all), narrow.all, usable),
        &want.session,
        &[],
    );
    let chosen = match kept.len() {
        0 => {
            return fail(msg!(
                "recall.show_none",
                "当たるセッションが無い（harness recall list で探す）"
            ));
        }
        1 => kept.remove(0),
        count => {
            let list: Vec<String> = kept.iter().map(|session| session.head.ident.clone()).collect();
            return fail(msg!(
                "recall.show_ambiguous",
                "{count} 個のセッションが当たる: {list}。識別子を長くして、もう一度実行する",
                count = count,
                list = list.join(&msg!("recall.list_separator", "、"))
            ));
        }
    };
    let items: Vec<&crate::recall::core::item::Item> = chosen
        .items
        .iter()
        .filter(|item| {
            want.items.matches(item)
                && want
                    .windows
                    .as_ref()
                    .is_none_or(|windows| in_windows(windows, &chosen.head, item))
        })
        .collect();
    if narrow.json {
        println!("{}", show_json(&chosen, &items));
    } else {
        println!("{}", show_text(&chosen, &items, utc_offset_minutes(now_ms())));
    }
    0
}

fn list(dirs: &Dirs, here: &Here, narrow: &Narrow, settings: Settings, usable: bool) -> i32 {
    let want = match asked(dirs, here, narrow, &[]) {
        Ok(want) => want,
        Err(message) => return fail(message),
    };
    let mut kept = sessions(
        &own(repos(dirs, here, narrow.all), narrow.all, usable),
        &SessionFilter { ..want.session },
        &[],
    );
    kept.reverse();
    let bytes: u64 = kept.iter().map(|session| session.bytes).sum();
    let (count, last) = errors::summary(&errors_file(dirs));
    if narrow.json {
        let rows: Vec<_> = kept
            .iter()
            .map(|session| {
                let mut row = session_json(session);
                row["first"] = json!(session.items.first().map(|item| item.time.clone()));
                row["last"] = json!(session.items.last().map(|item| item.time.clone()));
                row["items"] = json!(session.items.len());
                row["bytes"] = json!(session.bytes);
                row
            })
            .collect();
        println!(
            "{}",
            json!({
                "note": note(),
                "state": {"enabled": settings.enabled, "keep_days": settings.keep_days, "sessions": kept.len(), "bytes": bytes,
                    "failures": {"count": count, "last": last.map(|(time, ident, reason)| json!({"time": time, "ident": ident, "reason": reason}))}},
                "sessions": rows,
            })
        );
        return 0;
    }
    let state = if settings.enabled {
        msg!("recall.state_on", "有効")
    } else {
        msg!("recall.state_off", "止めてある（[recall] enabled = false）")
    };
    let days = if settings.keep_days == 0 {
        msg!("recall.keep_forever", "削除しない")
    } else {
        msg!("recall.keep_days", "{days} 日", days = settings.keep_days)
    };
    println!("{}", note());
    println!(
        "{}",
        msg!(
            "recall.list_state",
            "保管: {state}・残す期間: {days}（最後の書き込みから）・セッション {sessions} 個・{bytes} バイト・失敗 {failures} 件",
            state = state,
            days = days,
            sessions = kept.len(),
            bytes = bytes,
            failures = count
        )
    );
    if let Some((time, ident, reason)) = last {
        println!(
            "{}",
            msg!(
                "recall.last_failure",
                "最後の失敗: {time} {ident} {reason}",
                time = plain(&time),
                ident = plain(&ident),
                reason = plain(&reason)
            )
        );
    }
    let offset = utc_offset_minutes(now_ms());
    for session in &kept {
        println!("{}", list_line(session, offset));
    }
    0
}
