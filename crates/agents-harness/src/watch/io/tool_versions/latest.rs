//! The newest release published upstream, and the token that raises GitHub's limit.
//!
//! One request to `releases/latest` per repository, with a time limit, and a 403 or 429 turned into the end of a back-off rather than a failure to hide. The token
//! is looked for only when a request is about to go out and goes into one header of that request (→ `real_token`, `fetch_latest`).

use std::path::Path;
use std::time::Duration;

use super::ToolVersions;
use super::store::will_ask;
use crate::msg;
use crate::process;
use crate::watch::core::tools::{backoff_until_ms, latest_from_release, pick_token, token_allowed};
use crate::watch::io::http::{self, Failure as HttpFailure};
use crate::watch::io::releases_cache;

/// The limit on one `releases/latest` request.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(6);

/// The limit on `gh auth token` (seconds).
const GH_TOKEN_TIMEOUT_SECONDS: u64 = 5;

/// Why the newest release could not be read, and whether GitHub said to back off.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct LatestFailure {
    pub(super) reason: String,
    /// When asking is allowed again, set on a 403 or 429.
    pub(super) blocked_until_ms: Option<i64>,
}

pub(super) fn failure(reason: String) -> LatestFailure {
    LatestFailure {
        reason,
        blocked_until_ms: None,
    }
}

/// The newest release of `repo`: GET `<api>/repos/<repo>/releases/latest`. A 403 or a 429 sets `blocked_until_ms` (`x-ratelimit-reset`, then
/// `retry-after`, then thirty minutes). A `token`, when there is one, is sent in the `Authorization` header.
pub(super) fn fetch_latest(
    api: &str,
    repo: &str,
    now_ms: i64,
    user_agent: &str,
    token: Option<&str>,
) -> Result<String, LatestFailure> {
    let url = format!("{api}/repos/{repo}/releases/latest");
    let mut headers = vec![("accept", "application/vnd.github+json"), ("user-agent", user_agent)];
    // The token appears here and in the one header it is sent in, nowhere else: not in a message, and `http::get` keeps no header.
    let authorization = token.map(|token| format!("Bearer {token}"));
    if let Some(value) = &authorization {
        headers.push(("authorization", value));
    }
    let response = http::get(&url, &headers, RELEASE_TIMEOUT).map_err(|error| {
        failure(msg!(
            "watch.tools.github_unreachable",
            "GitHub に接続できない（{detail}）",
            detail = match error {
                HttpFailure::Timeout => msg!("watch.tools.github_timeout", "タイムアウト"),
                HttpFailure::Transport(text) => text,
            }
        ))
    })?;
    match response.status {
        403 | 429 => Err(LatestFailure {
            reason: msg!(
                "watch.tools.github_backoff",
                "GitHub HTTP {status}（再試行まで待機する）",
                status = response.status
            ),
            blocked_until_ms: Some(backoff_until_ms(
                response.header("x-ratelimit-reset"),
                response.header("retry-after"),
                now_ms,
            )),
        }),
        200..=299 => latest_from_release(&response.body)
            .ok_or_else(|| failure(msg!("watch.tools.no_tag", "最新の Release に tag が無い"))),
        status => Err(failure(msg!(
            "watch.tools.github_status",
            "GitHub HTTP {status}",
            status = status
        ))),
    }
}

/// What finds the token, called only when a request is about to go out.
pub(super) type TokenSource = Box<dyn Fn() -> Option<String> + Send + Sync>;

/// `GITHUB_TOKEN`, then `gh auth token` (when `gh` is there and gives one).
pub(super) fn real_token() -> Option<String> {
    let from_env = std::env::var("GITHUB_TOKEN").ok();
    pick_token(from_env.as_deref(), || {
        let cwd = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
        // Only stdout of a successful run is taken: a failure says nothing about why, since nothing here may carry a token.
        process::timed::run_with_env(
            Path::new("gh"),
            &["auth", "token"],
            &cwd,
            GH_TOKEN_TIMEOUT_SECONDS,
            &process::gh::env(&[]),
        )
        .ok()
        .filter(crate::process::Done::success)
        .map(|done| done.stdout)
    })
}

impl ToolVersions {
    /// The token is looked for only if a request is going to go out, and only for an API that may have it.
    pub(super) fn find_token(
        &self,
        stored: &releases_cache::ReleaseCache,
        blocked: bool,
        now_ms: i64,
    ) -> Option<String> {
        let repos = self.tools.iter().map(|tool| tool.repo.as_str());
        (will_ask(stored, repos, blocked, now_ms, self.ttl_ms) && token_allowed(&self.api))
            .then(|| (self.token_source)())
            .flatten()
    }
}
