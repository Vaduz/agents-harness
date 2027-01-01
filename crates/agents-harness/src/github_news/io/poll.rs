//! One read of one repository: conditional requests for the two lists of comments and for the list of pull requests, the reviews of the ones that changed, and one message for what is new.
//!
//! What was read is kept only once the message is sent, so a message that fails is composed again.

use std::path::PathBuf;

use crate::i18n::Lang;
use crate::msg;
use crate::process::{self, timed::run_with_env};

use crate::github_news::core::answer::{self, Answer};
use crate::github_news::core::item::{self, Item, Source};
use crate::github_news::core::notice::{compose, told};
use crate::github_news::core::state::{Cursor, State};

use super::{store::Store, written};

/// The shortest time between two reads of a repository, and the longest after reads that failed.
const EVERY_MS: i64 = 60 * 1000;
const LONGEST_MS: i64 = 15 * EVERY_MS;
const SECONDS: u64 = 30;

/// A page of a list, and the most of them one read follows.
const COMMENTS_A_PAGE: usize = 50;
const PULLS_A_PAGE: usize = 30;
const REVIEWS_A_PAGE: usize = 100;
const PAGES: usize = 10;

/// The repository to read and what it takes.
pub struct Target {
    /// The `gh` to run, and the directory to run it in.
    pub gh: PathBuf,
    pub root: PathBuf,
    pub host: String,
    pub owner: String,
    pub name: String,
    /// The records of the guard.
    pub written: PathBuf,
    /// The language of the message.
    pub lang: Lang,
}

/// What one read found, not yet kept.
struct Found {
    items: Vec<Item>,
    cut: bool,
    poll_ms: i64,
}

/// When an entry of a page last changed.
fn item_changed(item: &Item) -> &str {
    &item.updated
}

fn pull_changed(pull: &(u64, String)) -> &str {
    &pull.1
}

impl Target {
    /// `gh api` for a GET of `endpoint`, with the tag of the last answer.
    fn get(&self, endpoint: &str, etag: Option<&str>) -> Result<Answer, String> {
        let header = etag.map(|tag| format!("If-None-Match: {tag}"));
        let mut args = vec![
            "api",
            "--include",
            "--hostname",
            &self.host,
            "--method",
            "GET",
            endpoint,
        ];
        if let Some(header) = &header {
            args.extend(["-H", header]);
        }
        let env = process::gh::env(&[("GH_PROMPT_DISABLED", "1")]);
        let done = run_with_env(&self.gh, &args, &self.root, SECONDS, &env).map_err(|_| {
            msg!(
                "watch.github_news.gh_no_answer",
                "gh api が {seconds} 秒で終わらないか、起動できない",
                seconds = SECONDS
            )
        })?;
        // `gh` ends with 1 for a 304 as for an error, so the status of the answer decides.
        match answer::parse(&done.stdout) {
            Some(answer) if answer.status == 200 || answer.status == 304 => Ok(answer),
            _ => Err(done
                .stderr
                .trim()
                .lines()
                .next()
                .unwrap_or("gh api")
                .chars()
                .take(200)
                .collect()),
        }
    }

    fn unreadable(&self) -> String {
        msg!("watch.github_news.unreadable", "GitHub の答えを読めない")
    }

    /// The account `gh` writes with.
    fn login(&self) -> Result<String, String> {
        let answer = self.get("user", None)?;
        serde_json::from_str::<serde_json::Value>(&answer.body)
            .ok()
            .and_then(|user| user["login"].as_str().map(str::to_string))
            .ok_or_else(|| self.unreadable())
    }

    /// The pages of a list sorted by the last change, newest first, back to `since`. None when it has not changed since the answer `cursor` holds the tag of.
    /// `read` turns a page into its entries, their times and how many the page had.
    fn pages<T>(
        &self,
        path: &str,
        size: usize,
        cursor: &mut Cursor,
        (first, poll_ms): (bool, &mut i64),
        read: impl Fn(&str) -> Option<(Vec<T>, usize)>,
        changed: fn(&T) -> &str,
    ) -> Result<Option<(Vec<T>, bool)>, String> {
        let since = cursor.watermark.clone();
        let mut all = Vec::new();
        for page in 1..=PAGES {
            let endpoint = format!(
                "repos/{}/{}/{path}sort=updated&direction=desc&per_page={size}&page={page}",
                self.owner, self.name
            );
            let tag = if page == 1 { cursor.etag.as_deref() } else { None };
            let answer = self.get(&endpoint, tag)?;
            if let Some(seconds) = answer.poll_seconds {
                *poll_ms = (*poll_ms).max(i64::try_from(seconds.saturating_mul(1000)).unwrap_or(LONGEST_MS));
            }
            if answer.status == 304 {
                return Ok(None);
            }
            if page == 1 {
                cursor.etag = answer.etag;
            }
            let (entries, count) = read(&answer.body).ok_or_else(|| self.unreadable())?;
            let reached = entries.last().is_none_or(|last| changed(last) < since.as_str());
            all.extend(entries);
            if first || count < size || reached {
                return Ok(Some((all, false)));
            }
        }
        Ok(Some((all, true)))
    }

    /// The new entries of one list of comments.
    fn comments(
        &self,
        source: Source,
        cursor: &mut Cursor,
        (first, poll_ms): (bool, &mut i64),
        found: &mut Found,
    ) -> Result<(), String> {
        let path = match source {
            Source::Lines => "pulls/comments?",
            _ => "issues/comments?",
        };
        let read = |body: &str| item::page(source, body);
        let Some((mut items, cut)) = self.pages(path, COMMENTS_A_PAGE, cursor, (first, poll_ms), read, item_changed)?
        else {
            return Ok(());
        };
        found.cut |= cut;
        items.reverse();
        for item in items {
            let new = !first && cursor.is_new(&item);
            cursor.see(&item);
            if new {
                found.items.push(item);
            }
        }
        if first {
            cursor.floor.clone_from(&cursor.watermark);
        }
        Ok(())
    }

    /// The new reviews: of the pull requests that changed since the last read.
    fn reviews(&self, state: &mut State, first: bool, found: &mut Found) -> Result<(), String> {
        let since = state.pulls.watermark.clone();
        let mut poll_ms = found.poll_ms;
        let list = self.pages(
            "pulls?state=all&",
            PULLS_A_PAGE,
            &mut state.pulls,
            (first, &mut poll_ms),
            item::pulls,
            pull_changed,
        )?;
        found.poll_ms = poll_ms;
        let Some((pulls, cut)) = list else {
            return Ok(());
        };
        found.cut |= cut;
        if let Some(newest) = pulls.iter().map(|pull| &pull.1).max()
            && *newest > state.pulls.watermark
        {
            state.pulls.watermark.clone_from(newest);
        }
        if first {
            // A review that is there now was submitted no later than the newest change.
            state.reviews.floor.clone_from(&state.pulls.watermark);
            return Ok(());
        }
        for (number, _) in pulls.iter().filter(|pull| pull.1 >= since) {
            for page in 1..=PAGES {
                let endpoint = format!(
                    "repos/{}/{}/pulls/{number}/reviews?per_page={REVIEWS_A_PAGE}&page={page}",
                    self.owner, self.name
                );
                let answer = self.get(&endpoint, None)?;
                let (items, count) = item::page(Source::Reviews, &answer.body).ok_or_else(|| self.unreadable())?;
                for item in items {
                    if item.created > state.reviews.floor && state.reviews.is_new(&item) {
                        state.reviews.see(&item);
                        found.items.push(item);
                    }
                }
                if count < REVIEWS_A_PAGE {
                    break;
                }
            }
        }
        Ok(())
    }

    fn read(&self, state: &mut State) -> Result<Found, String> {
        let first = !state.read;
        let mut found = Found {
            items: Vec::new(),
            cut: false,
            poll_ms: EVERY_MS,
        };
        let mut poll_ms = found.poll_ms;
        self.comments(Source::Comments, &mut state.comments, (first, &mut poll_ms), &mut found)?;
        self.comments(Source::Lines, &mut state.lines, (first, &mut poll_ms), &mut found)?;
        found.poll_ms = poll_ms;
        self.reviews(state, first, &mut found)?;
        state.read = true;
        Ok(found)
    }
}

/// What one call did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It is not due yet, or another watch reads the repository: nothing is known of how a read would go.
    NotRead,
    Read {
        sent: bool,
    },
}

/// Reads the repository when it is due, and hands `send` the message about what is new. `login` keeps the account of `gh` between calls.
/// Err is the reason a read or the sending failed: the next attempt keeps its distance.
pub fn run(
    target: &Target,
    store: &Store,
    now_ms: i64,
    login: &mut Option<String>,
    send: &mut dyn FnMut(String) -> Result<(), String>,
) -> Result<Outcome, String> {
    let Some(_held) = store.hold() else {
        return Ok(Outcome::NotRead);
    };
    let kept = store.load();
    if now_ms < kept.next_ms {
        return Ok(Outcome::NotRead);
    }
    match attempt(target, &kept, now_ms, login, send) {
        Ok((state, used, sent)) => {
            store.save(&state)?;
            for record in used {
                written::remove(&target.written, &record);
            }
            Ok(Outcome::Read { sent })
        }
        Err(why) => {
            let mut state = kept;
            state.failures = state.failures.saturating_add(1);
            state.next_ms = now_ms + (EVERY_MS << state.failures.min(4)).min(LONGEST_MS);
            store.save(&state)?;
            Err(why)
        }
    }
}

type Attempt = (State, Vec<written::Record>, bool);

fn attempt(
    target: &Target,
    kept: &State,
    now_ms: i64,
    login: &mut Option<String>,
    send: &mut dyn FnMut(String) -> Result<(), String>,
) -> Result<Attempt, String> {
    let mut state = kept.clone();
    let found = target.read(&mut state)?;
    state.failures = 0;
    state.next_ms = now_ms + found.poll_ms;
    let mut records = written::read(&target.written);
    let mut left = records.clone();
    let mut new = Vec::new();
    if !found.items.is_empty() {
        let login = match login {
            Some(login) => login.clone(),
            None => login.insert(target.login()?).clone(),
        };
        new = found
            .items
            .into_iter()
            .filter(|item| told(item, &login, &mut left))
            .collect();
    }
    records.retain(|record| !left.contains(record));
    let repo = format!("{}/{}", target.owner, target.name);
    let base = format!("https://{}/{repo}", target.host);
    let message = compose(&mut state, (&repo, &base), &new, found.cut, now_ms, target.lang);
    let sent = message.is_some();
    if let Some(message) = message {
        send(message)?;
    }
    Ok((state, records, sent))
}
