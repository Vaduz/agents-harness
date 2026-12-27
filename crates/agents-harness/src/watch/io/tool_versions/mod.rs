//! The **version of each agent CLI installed here**, and the newest one published upstream.
//!
//! Two reads: what is installed (`<command> --version`, run once) and what is out (GitHub's `releases/latest` of the repository; prereleases and
//! drafts are not in it). The watcher stays up and calls this over and over, so both obey the same rules:
//!
//! - Always a time limit. Something going quiet must not take the watch with it.
//! - Never fail. Failing to read becomes part of the row and the watch carries on: dropping the row would hide that the tool was ever there.
//! - A `latest` that could not be fetched **keeps the previous value**. Resetting it to None would make the next successful read announce a new release
//!   that is not new.
//!
//! How often it reaches out is `ttl_ms`; in between, `rows` returns None (nothing to replace). GitHub allows 60 unauthenticated requests an hour, so a
//! ten-minute interval over two repositories uses a fifth of that.
//!
//! Two layers sit under that, both optional (`with_store`), so that a process which lives for one call (`harness doctor`) and the watcher draw on the same
//! budget:
//!
//! - **The answers and the back-off outlive the process** (→ `releases_cache`). A repository whose answer is younger than `ttl_ms` is not asked about; while a
//!   403 or 429 back-off lasts nothing is asked, whichever process saw it. A failed or held-back read carries the stored version forward, the same rule as
//!   "keep the previous value" above.
//! - **A token is sent when there is one**: `GITHUB_TOKEN`, then `gh auth token`, which raises the limit from 60 to 5000 an hour. It is looked for only when a
//!   request is about to go out, goes into one header of that request, and is not kept in this struct, the cache file, an event, or an error message. It is sent
//!   only to GitHub's own API or to this machine (→ `token_allowed`): `github_api` comes from the repository's settings.

mod latest;
mod row;
mod store;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use self::latest::{TokenSource, real_token};
use self::row::Ask;
pub use self::row::read_installed;
use self::store::{Cache, cache_is_fresh, expire_cache, stored_blocked_until_ms};
use crate::watch::core::types::machine::ToolVersionRow;

/// How long the versions are kept before they are read again: ten minutes.
pub const TTL_MS: i64 = 10 * 60_000;
/// The API the releases come from.
pub const GITHUB_API: &str = "https://api.github.com";

/// One CLI to watch. `command` is what appears on the panel and what is run; `repo` (`owner/name`) is where its releases are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolSpec {
    pub command: String,
    pub repo: String,
    /// Whether the watcher installs a new release itself when one appears.
    pub auto_update: bool,
}

/// The CLIs whose versions are shown. **They update themselves by default**: a watcher that reports a new release for days without installing it is only a
/// reminder.
pub fn default_tools(auto_update: bool) -> Vec<ToolSpec> {
    [("claude", "anthropics/claude-code"), ("codex", "openai/codex")]
        .iter()
        .map(|(command, repo)| ToolSpec {
            command: (*command).to_string(),
            repo: (*repo).to_string(),
            auto_update,
        })
        .collect()
}

/// Set when an update has just run: the installed versions are read again at once. The caller knows the version moved, and waiting out the ten minutes
/// would leave the old one on screen long after the update finished. `latest` is kept, so the rows are aged rather than dropped.
static INSTALLED_STALE: AtomicBool = AtomicBool::new(false);

/// Tells the version reader that the installed versions may have changed.
pub fn mark_installed_stale() {
    INSTALLED_STALE.store(true, Ordering::SeqCst);
}

/// The reader of the version rows. It owns the cache and the back-off, so one of these per `harness watch`.
pub struct ToolVersions {
    tools: Vec<ToolSpec>,
    api: String,
    user_agent: String,
    ttl_ms: i64,
    /// While rate limited nothing is asked. One counter across repositories: it is one API.
    blocked_until_ms: i64,
    cache: Option<Cache>,
    /// The directory of the cache file that outlives the process (None: memory only).
    store: Option<PathBuf>,
    /// Whether the store is written. `harness watch --once` writes nothing, so it only reads the store.
    store_writes: bool,
    /// Where the token comes from. A function, so that a test can stand in for the environment and for `gh`.
    token_source: TokenSource,
}

impl ToolVersions {
    pub fn with_api(tools: Vec<ToolSpec>, api: &str, user_agent: &str, ttl_ms: i64) -> ToolVersions {
        ToolVersions {
            tools,
            api: api.trim_end_matches('/').to_string(),
            user_agent: user_agent.to_string(),
            ttl_ms,
            blocked_until_ms: 0,
            cache: None,
            store: None,
            store_writes: false,
            token_source: Box::new(real_token),
        }
    }

    /// Keeps the answers and the back-off in `dir` (see `releases_cache::dir`), so that they outlive this process and are shared with the others.
    /// With `writes` false the store is only read (what `--once` needs, since it writes nothing).
    pub fn with_store(mut self, dir: PathBuf, writes: bool) -> ToolVersions {
        self.store = Some(dir);
        self.store_writes = writes;
        self
    }

    /// Replaces where the token comes from (for tests).
    #[cfg(test)]
    fn with_token_source(mut self, source: impl Fn() -> Option<String> + Send + Sync + 'static) -> ToolVersions {
        self.token_source = Box::new(source);
        self
    }

    /// The rows read at `now_ms`, or None while the previous result is still fresh (the caller keeps what it has).
    pub fn rows(&mut self, now_ms: i64) -> Option<Vec<ToolVersionRow>> {
        self.rows_with(now_ms, INSTALLED_STALE.swap(false, Ordering::SeqCst))
    }

    /// `rows`, with the answer to "was an update just run" given by the caller.
    ///
    /// The steps, in order: forget the cache when an update just ran, stop while the cache is still young, read what the disk holds, decide
    /// whether a back-off is in force, look for the token, read every CLI, take over the back-off, write the disk, and keep the rows.
    fn rows_with(&mut self, now_ms: i64, installed_stale: bool) -> Option<Vec<ToolVersionRow>> {
        expire_cache(&mut self.cache, installed_stale);
        if cache_is_fresh(self.cache.as_ref(), now_ms, self.ttl_ms) {
            return None;
        }
        let stored = self.read_store();
        let blocked = now_ms < self.blocked_until_ms.max(stored_blocked_until_ms(&stored, now_ms));
        let token = self.find_token(&stored, blocked, now_ms);
        let read = self.read_all(
            &stored,
            &Ask {
                api: self.api.as_str(),
                now_ms,
                user_agent: self.user_agent.as_str(),
                token: token.as_deref(),
                blocked,
            },
        );
        self.take_over_backoff(&read);
        self.write_store(&read, now_ms);
        let rows: Vec<ToolVersionRow> = read.into_iter().map(|one| one.row).collect();
        self.cache = Some(Cache {
            at_ms: now_ms,
            rows: rows.clone(),
        });
        Some(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::store::STORED_BACKOFF_LIMIT_MS;
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::io::releases_cache::{self, Release};
    use crate::watch::io::test_scripts::serve;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    fn reply(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
            body.len()
        )
    }

    /// A script that prints `output` for `--version`.
    fn fake_cli(dir: &Path, name: &str, output: &str) -> String {
        let path = dir.join(name);
        crate::process::test_exec::write_exec(&path, &format!("#!/bin/sh\necho '{output}'\n"));
        path.display().to_string()
    }

    fn spec(command: &str) -> ToolSpec {
        ToolSpec {
            command: command.to_string(),
            repo: "owner/name".to_string(),
            auto_update: true,
        }
    }

    #[test]
    fn the_installed_version_and_the_latest_release_fill_the_row() {
        let scratch = TempDir::new("agents-harness-tools-row-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "2.1.236 (Claude Code)");
        let (api, seen) = serve(vec![reply("200 OK", "", r#"{"tag_name":"v2.1.237"}"#)]);
        let mut tools = ToolVersions::with_api(vec![spec(&claude)], &api, "agents-harness-test", TTL_MS);
        let rows = tools.rows_with(1_000, false).expect("the first read");
        assert_eq!(
            rows,
            [ToolVersionRow {
                name: claude.clone(),
                version: Some("2.1.236".to_string()),
                error: None,
                latest: Some("2.1.237".to_string()),
                latest_error: None,
            }]
        );
        let request = seen.lock().unwrap()[0].to_ascii_lowercase();
        assert!(
            request.starts_with("get /repos/owner/name/releases/latest http/1.1"),
            "{request}"
        );
        assert!(request.contains("accept: application/vnd.github+json"), "{request}");
        assert!(request.contains("user-agent: agents-harness-test"), "{request}");
        // Within the ten minutes nothing is read and there is nothing to replace; after them it is read again.
        assert_eq!(tools.rows_with(1_000 + TTL_MS - 1, false), None);
    }

    #[test]
    fn a_missing_cli_keeps_its_row_with_the_reason_and_still_gets_a_latest() {
        let scratch = TempDir::new("agents-harness-tools-missing-").unwrap();
        let dir = &scratch.path;
        let ghost = dir.join("ghost").display().to_string();
        let (api, _seen) = serve(vec![reply("200 OK", "", r#"{"tag_name":"rust-v0.148.0"}"#)]);
        let mut tools = ToolVersions::with_api(vec![spec(&ghost)], &api, "ua", TTL_MS);
        let rows = tools.rows_with(0, false).unwrap();
        assert_eq!(rows[0].version, None);
        assert!(rows[0].error.is_some());
        assert_eq!(rows[0].latest.as_deref(), Some("0.148.0"));
        // Failing example: a CLI whose output holds no version gets the reason, not a guess.
        let odd = fake_cli(dir, "odd", "no numbers at all");
        let (api, _seen) = serve(vec![reply("200 OK", "", r#"{"tag_name":"v1.0.0"}"#)]);
        let mut tools = ToolVersions::with_api(vec![spec(&odd)], &api, "ua", TTL_MS);
        let rows = tools.rows_with(0, false).unwrap();
        assert_eq!((rows[0].version.clone(), rows[0].error.is_some()), (None, true));
    }

    #[test]
    fn a_failed_latest_keeps_the_previous_one() {
        let scratch = TempDir::new("agents-harness-tools-keep-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let (api, _seen) = serve(vec![
            reply("200 OK", "", r#"{"tag_name":"v1.1.0"}"#),
            reply("500 Internal Server Error", "", "oops"),
        ]);
        let mut tools = ToolVersions::with_api(vec![spec(&claude)], &api, "ua", 10);
        assert_eq!(tools.rows_with(0, false).unwrap()[0].latest.as_deref(), Some("1.1.0"));
        let second = tools.rows_with(100, false).unwrap();
        // The failure is on the row, and the value it carried is still there: no "new release" is announced when the next read succeeds.
        assert_eq!(second[0].latest.as_deref(), Some("1.1.0"));
        assert!(
            second[0].latest_error.as_deref().unwrap().contains("500"),
            "{:?}",
            second[0]
        );
    }

    /// The `blocked_until_ms` that a reply of `status` with `headers` produces at `now_ms`, and the number of requests that reached the server.
    fn backoff_after(status: &str, headers: &str, now_ms: i64) -> (i64, usize, Vec<ToolVersionRow>) {
        let scratch = TempDir::new(&format!("agents-harness-tools-backoff-{}-", status.replace(' ', ""))).unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let (api, seen) = serve(vec![
            reply(status, headers, "{}"),
            reply("200 OK", "", r#"{"tag_name":"v9.9.9"}"#),
        ]);
        let mut tools = ToolVersions::with_api(vec![spec(&claude)], &api, "ua", 10);
        let first = tools.rows_with(now_ms, false).unwrap();
        let until = tools.blocked_until_ms;
        if until > 0 {
            // While blocked, the next read asks nothing and says it is backing off.
            let during = tools.rows_with(now_ms + 100, false).unwrap();
            assert!(
                during[0].latest_error.is_some() && during[0].latest.is_none(),
                "{during:?}"
            );
        }
        let asked = seen.lock().unwrap().len();
        (until, asked, first)
    }

    #[test]
    fn a_403_or_429_backs_off_until_the_reset_then_the_retry_after_then_thirty_minutes() {
        let now = 1_900_000_000_000_i64;
        let reset = format!("x-ratelimit-reset: {}\r\n", now / 1000 + 600);
        // The four forms share nothing (each has its own scratch directory and its own server), so they are read at the
        // same time and then checked in order.
        let (form1, form2, form3, not_found) = std::thread::scope(|scope| {
            let form1 = scope.spawn(|| backoff_after("403 Forbidden", &reset, now));
            let form2 = scope.spawn(|| backoff_after("429 Too Many Requests", "retry-after: 90\r\n", now));
            let form3 = scope.spawn(|| backoff_after("429 Too Many Requests", "", now));
            let not_found = scope.spawn(|| backoff_after("404 Not Found", "", now));
            (
                form1.join().unwrap(),
                form2.join().unwrap(),
                form3.join().unwrap(),
                not_found.join().unwrap(),
            )
        });
        // Form 1: the reset time in the headers (a 403 as GitHub sends it for the unauthenticated limit).
        let (until, asked, first) = form1;
        assert_eq!((until, asked), (now + 600_000, 1));
        assert!(first[0].latest_error.as_deref().unwrap().contains("403"), "{first:?}");
        // Form 2: only retry-after (a 429).
        let (until, asked, first) = form2;
        assert_eq!((until, asked), (now + 90_000, 1));
        assert!(first[0].latest_error.as_deref().unwrap().contains("429"), "{first:?}");
        // Form 3: neither header, thirty minutes.
        let (until, asked, _first) = form3;
        assert_eq!((until, asked), (now + 1_800_000, 1));
        // A 404 is not a back-off: only the 403 and the 429 are.
        let (until, _asked, first) = not_found;
        assert_eq!(until, 0);
        assert!(first[0].latest_error.as_deref().unwrap().contains("404"));
    }

    #[test]
    fn the_back_off_ends_and_the_next_read_asks_again() {
        let now = 1_900_000_000_000_i64;
        let scratch = TempDir::new("agents-harness-tools-resume-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let (api, seen) = serve(vec![
            reply("429 Too Many Requests", "retry-after: 60\r\n", "{}"),
            reply("200 OK", "", r#"{"tag_name":"v2.0.0"}"#),
        ]);
        let mut tools = ToolVersions::with_api(vec![spec(&claude)], &api, "ua", 10);
        tools.rows_with(now, false).unwrap();
        let after = tools.rows_with(now + 60_001, false).unwrap();
        assert_eq!(after[0].latest.as_deref(), Some("2.0.0"));
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    // --- The cache that outlives the process, and the token ---------------------------------------------------------------

    /// A new `ToolVersions` on the same store: what a new process (a later `harness doctor`) is.
    fn another_process(spec: &ToolSpec, api: &str, store: &Path) -> ToolVersions {
        ToolVersions::with_api(vec![spec.clone()], api, "ua", TTL_MS)
            .with_store(store.to_path_buf(), true)
            .with_token_source(|| None)
    }

    #[test]
    fn a_second_process_within_the_ttl_is_answered_from_the_file_and_asks_nothing() {
        let scratch = TempDir::new("agents-harness-tools-store-fresh-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let store = dir.join("cache");
        let (api, seen) = serve(vec![reply("200 OK", "", r#"{"tag_name":"v1.1.0"}"#)]);
        let now = 1_900_000_000_000_i64;
        let first = another_process(&spec(&claude), &api, &store)
            .rows_with(now, false)
            .unwrap();
        assert_eq!(first[0].latest.as_deref(), Some("1.1.0"));
        // Passing example: later, still inside the ten minutes, another process gets the same answer and the server sees no second request.
        let second = another_process(&spec(&claude), &api, &store)
            .rows_with(now + TTL_MS - 1, false)
            .unwrap();
        assert_eq!(second, first);
        assert_eq!(seen.lock().unwrap().len(), 1);
        let kept = releases_cache::read(&store);
        assert_eq!(kept.last_asked_at_ms, now);
        assert_eq!(kept.releases["owner/name"].latest, "1.1.0");
        // Failing example: once the ten minutes have passed the file's answer is too old, and the server is asked again.
        let (api2, seen2) = serve(vec![reply("200 OK", "", r#"{"tag_name":"v1.2.0"}"#)]);
        let third = another_process(&spec(&claude), &api2, &store)
            .rows_with(now + TTL_MS, false)
            .unwrap();
        assert_eq!(third[0].latest.as_deref(), Some("1.2.0"));
        assert_eq!(seen2.lock().unwrap().len(), 1);
        assert_eq!(releases_cache::read(&store).last_asked_at_ms, now + TTL_MS);
    }

    #[test]
    fn a_back_off_that_one_process_saw_holds_the_others_back_until_it_ends() {
        let scratch = TempDir::new("agents-harness-tools-store-backoff-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let store = dir.join("cache");
        let now = 1_900_000_000_000_i64;
        let (api, seen) = serve(vec![
            reply("403 Forbidden", "retry-after: 120\r\n", "{}"),
            reply("200 OK", "", r#"{"tag_name":"v3.0.0"}"#),
        ]);
        let first = another_process(&spec(&claude), &api, &store)
            .rows_with(now, false)
            .unwrap();
        assert!(first[0].latest_error.as_deref().unwrap().contains("403"), "{first:?}");
        assert_eq!(releases_cache::read(&store).blocked_until_ms, now + 120_000);
        // Passing example: another process, inside the back-off, asks nothing (and says it is waiting).
        let during = another_process(&spec(&claude), &api, &store)
            .rows_with(now + 119_999, false)
            .unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert!(
            during[0].latest_error.is_some() && during[0].latest.is_none(),
            "{during:?}"
        );
        // Failing example: at the end of the back-off the next process asks again and gets the answer.
        let after = another_process(&spec(&claude), &api, &store)
            .rows_with(now + 120_000, false)
            .unwrap();
        assert_eq!(after[0].latest.as_deref(), Some("3.0.0"));
        assert_eq!(seen.lock().unwrap().len(), 2);
        // A stored back-off that lies a year ahead is not believed beyond a day.
        releases_cache::update_for(&store, &api, |cache| {
            cache.blocked_until_ms = now + 365 * 24 * 60 * 60_000;
        });
        let (api3, seen3) = serve(vec![reply("200 OK", "", r#"{"tag_name":"v3.1.0"}"#)]);
        let later = another_process(&spec(&claude), &api3, &store)
            .rows_with(now + STORED_BACKOFF_LIMIT_MS + TTL_MS, false)
            .unwrap();
        assert_eq!(later[0].latest.as_deref(), Some("3.1.0"));
        assert_eq!(seen3.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_store_that_is_not_written_is_still_read() {
        let scratch = TempDir::new("agents-harness-tools-store-read-only-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let store = dir.join("cache");
        let now = 1_900_000_000_000_i64;
        let (api, seen) = serve(vec![reply("200 OK", "", r#"{"tag_name":"v1.1.0"}"#)]);
        // Failing example: a reader that may not write asks, gets the answer, and leaves no file behind (what `--once` promises).
        let mut reader = ToolVersions::with_api(vec![spec(&claude)], &api, "ua", TTL_MS)
            .with_store(store.clone(), false)
            .with_token_source(|| None);
        assert_eq!(
            reader.rows_with(now, false).unwrap()[0].latest.as_deref(),
            Some("1.1.0")
        );
        assert!(!store.exists());
        // Passing example: what another process wrote is used all the same, with no request.
        releases_cache::update_for(&store, &api, |cache| {
            cache.releases.insert(
                "owner/name".to_string(),
                Release {
                    latest: "1.2.0".to_string(),
                    fetched_at_ms: now,
                },
            );
        });
        let mut reader = ToolVersions::with_api(vec![spec(&claude)], &api, "ua", TTL_MS)
            .with_store(store.clone(), false)
            .with_token_source(|| None);
        assert_eq!(
            reader.rows_with(now + 1, false).unwrap()[0].latest.as_deref(),
            Some("1.2.0")
        );
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_read_that_fails_carries_the_stored_version_over_from_another_process() {
        let scratch = TempDir::new("agents-harness-tools-store-carry-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let store = dir.join("cache");
        let now = 1_900_000_000_000_i64;
        let (api, _seen) = serve(vec![
            reply("200 OK", "", r#"{"tag_name":"v1.1.0"}"#),
            reply("500 Internal Server Error", "", "oops"),
        ]);
        another_process(&spec(&claude), &api, &store)
            .rows_with(now, false)
            .unwrap();
        let later = another_process(&spec(&claude), &api, &store)
            .rows_with(now + TTL_MS, false)
            .unwrap();
        // The failure is on the row, the version the file held is still there, and the stale answer is not written back as if it were new.
        assert_eq!(later[0].latest.as_deref(), Some("1.1.0"));
        assert!(later[0].latest_error.as_deref().unwrap().contains("500"), "{later:?}");
        assert_eq!(releases_cache::read(&store).releases["owner/name"].fetched_at_ms, now);
    }

    /// The raw request that reached the server when `token` was on offer to `ToolVersions` for the API at `api`.
    fn request_with_token(api_of: impl Fn(&str) -> String, token: Option<&str>, store: Option<&Path>) -> Vec<String> {
        let scratch = TempDir::new("agents-harness-tools-token-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let (api, seen) = serve(vec![reply("200 OK", "", r#"{"tag_name":"v1.1.0"}"#)]);
        let token = token.map(str::to_string);
        let mut tools = ToolVersions::with_api(vec![spec(&claude)], &api_of(&api), "ua", TTL_MS)
            .with_token_source(move || token.clone());
        if let Some(store) = store {
            tools = tools.with_store(store.to_path_buf(), true);
        }
        tools.rows_with(1_900_000_000_000, false).unwrap();
        seen.lock().unwrap().clone()
    }

    #[test]
    fn the_token_is_sent_as_a_bearer_header_when_there_is_one_and_not_otherwise() {
        let with = request_with_token(std::string::ToString::to_string, Some("fake-token-1"), None);
        assert!(
            with[0]
                .to_ascii_lowercase()
                .contains("authorization: bearer fake-token-1"),
            "{with:?}"
        );
        // Failing example: no token, no header; and a token that is only blanks was already dropped by the source, so nothing is sent.
        let without = request_with_token(std::string::ToString::to_string, None, None);
        assert!(
            !without[0].to_ascii_lowercase().contains("authorization"),
            "{without:?}"
        );
    }

    #[test]
    fn the_token_is_not_looked_for_or_sent_to_an_api_that_is_not_github_or_this_machine() {
        // The server is on this machine, but it is named `localhost`, which is not one of the addresses a token may go to: no header, and the source is not even asked.
        let named = request_with_token(|api| api.replace("127.0.0.1", "localhost"), Some("fake-token-2"), None);
        assert!(!named[0].to_ascii_lowercase().contains("authorization"), "{named:?}");
    }

    #[test]
    fn the_token_is_looked_for_only_when_a_request_goes_out_and_is_kept_nowhere() {
        let scratch = TempDir::new("agents-harness-tools-token-kept-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let store = dir.join("cache");
        let now = 1_900_000_000_000_i64;
        let (api, seen) = serve(vec![reply("403 Forbidden", "retry-after: 60\r\n", "{}")]);
        let looked = Arc::new(Mutex::new(0_usize));
        let counter = Arc::clone(&looked);
        let mut tools = ToolVersions::with_api(vec![spec(&claude)], &api, "ua", TTL_MS)
            .with_store(store.clone(), true)
            .with_token_source(move || {
                *counter.lock().unwrap() += 1;
                Some("fake-token-3".to_string())
            });
        let rows = tools.rows_with(now, false).unwrap();
        assert!(seen.lock().unwrap()[0].contains("fake-token-3"));
        // Neither the row (including the reason of the failure), nor the file, nor the debug form of the failure holds it.
        assert!(!format!("{rows:?}").contains("fake-token-3"));
        assert!(
            !std::fs::read_to_string(store.join("github-releases.json"))
                .unwrap()
                .contains("fake-token-3")
        );
        // Inside the back-off nothing goes out, so the source is not asked again.
        tools.cache = None;
        tools.rows_with(now + 1, false).unwrap();
        assert_eq!(*looked.lock().unwrap(), 1);
    }

    #[test]
    fn an_update_that_just_ran_makes_the_versions_be_read_again_at_once() {
        let scratch = TempDir::new("agents-harness-tools-stale-").unwrap();
        let dir = &scratch.path;
        let claude = fake_cli(dir, "claude", "1.0.0");
        let (api, _seen) = serve(vec![
            reply("200 OK", "", r#"{"tag_name":"v1.0.0"}"#),
            reply("200 OK", "", r#"{"tag_name":"v1.0.0"}"#),
        ]);
        let mut tools = ToolVersions::with_api(vec![spec(&claude)], &api, "ua", TTL_MS);
        assert!(tools.rows_with(0, false).is_some());
        assert_eq!(tools.rows_with(1, false), None);
        // An update just ran: read again at once, and keep the row for the latest release it already had.
        assert!(tools.rows_with(2, true).is_some());
    }
}
