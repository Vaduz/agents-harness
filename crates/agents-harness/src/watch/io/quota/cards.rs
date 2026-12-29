//! The **quota cards** on the panel.
//!
//! The Claude figures come from the cache files first. Where something else on the machine refreshes the shared file every few minutes, **the same figure is never
//! fetched twice**, and since `oauth/usage` returns 429 for reasons unrelated to the quota, asking less is the whole point. When the cache is stale the watcher fetches
//! once itself and writes its own file (never the shared one), but only when it is allowed to write: `--once` is an observation and writes nothing.
//!
//! Codex has no such file, so `codex app-server` is asked directly, and only when the cards are read again (the memory lifetime is a minute).

use std::path::PathBuf;

use super::files;
use super::sources::{
    ClaudeUsage, CodexRateLimits, fetch_claude_usage, read_claude_credentials, read_codex_rate_limits,
};
use crate::msg;
use crate::watch::core::quota::cache::{
    CachedClaudeQuota, ClaudeChoice, DEFAULT_RATE_LIMIT_BACKOFF_MS, MEMORY_TTL_MS, choose_claude,
    claude_card_after_failure, claude_card_fresh, claude_windows, codex_card, freshest,
};
use crate::watch::core::quota::credentials::Picked;
use crate::watch::core::types::quota::QuotaCard;

/// Where the token comes from, the usage endpoint, and the Codex app server: replaced in a table by fakes, so no credentials, no network, and no `codex` are needed.
pub struct Sources {
    pub credentials: Box<dyn FnMut() -> Picked + Send>,
    /// Asks the usage endpoint with the token, at `now_ms`.
    pub usage: UsageFn,
    pub codex: Box<dyn FnMut() -> CodexRateLimits + Send>,
}

/// Asks the usage endpoint with a token at a time.
type UsageFn = Box<dyn FnMut(&str, i64) -> ClaudeUsage + Send>;

impl Sources {
    /// The real ones. `client` names this watcher to what it talks to (the user-agent of the usage request, the client of the app server).
    pub fn real(client: &str) -> Sources {
        let for_usage = client.to_string();
        let for_codex = client.to_string();
        Sources {
            credentials: Box::new(read_claude_credentials),
            usage: Box::new(move |token, now_ms| {
                fetch_claude_usage(token, now_ms, DEFAULT_RATE_LIMIT_BACKOFF_MS, &for_usage)
            }),
            codex: Box::new(move || read_codex_rate_limits(&for_codex)),
        }
    }
}

/// What reads the cards, and the little it remembers between reads: the cards of the last read (for a minute), and the time before which nothing is asked because the
/// endpoint said to wait.
pub struct QuotaCards {
    base: PathBuf,
    app_name: String,
    sources: Sources,
    blocked_until_ms: i64,
    memory: Option<(i64, Vec<QuotaCard>)>,
}

impl QuotaCards {
    /// Reads for the application `app_name`, with the cache files under the temp directory.
    pub fn new(app_name: &str) -> QuotaCards {
        QuotaCards::with(
            std::env::temp_dir(),
            app_name,
            Sources::real(&format!("{app_name}-harness-watch")),
        )
    }

    /// The same with the cache directory and the sources given.
    pub fn with(base: PathBuf, app_name: &str, sources: Sources) -> QuotaCards {
        QuotaCards {
            base,
            app_name: app_name.to_string(),
            sources,
            blocked_until_ms: 0,
            memory: None,
        }
    }

    /// Why the cache directory is not used, if it is not (`files::cache_problem`). The figures are then held in this process only.
    pub fn cache_problem(&self) -> Option<String> {
        files::cache_problem(&self.base, &self.app_name)
    }

    /// The cards at `now_ms`. Within a minute of the last read the previous answer is returned as it is. `write_cache` says whether the watcher may write its own cache
    /// file; the loop passes true and `--once` false.
    pub fn read(&mut self, now_ms: i64, write_cache: bool) -> Vec<QuotaCard> {
        if let Some((at_ms, cards)) = &self.memory
            && now_ms - at_ms < MEMORY_TTL_MS
        {
            return cards.clone();
        }
        // The two backends are asked at the same time, so the slower one (Codex's app server can take ten seconds) does not add to the other.
        let codex = &mut self.sources.codex;
        let (claude_sources, state) = (
            (&mut self.sources.credentials, &mut self.sources.usage),
            (&self.base, &self.app_name, &mut self.blocked_until_ms),
        );
        let (claude, codex) = std::thread::scope(|scope| {
            let codex = scope.spawn(move || codex_card_of(codex(), now_ms));
            let claude = claude_card(claude_sources, state, now_ms, write_cache);
            (claude, codex.join().unwrap_or_else(|_| failed_codex(String::new())))
        });
        let cards = vec![claude, codex];
        self.memory = Some((now_ms, cards.clone()));
        cards
    }
}

type ClaudeSources<'a> = (&'a mut Box<dyn FnMut() -> Picked + Send>, &'a mut UsageFn);

/// What the Claude card keeps between reads: where the cache files are, and the time before which nothing is asked.
type ClaudeState<'a> = (&'a PathBuf, &'a String, &'a mut i64);

/// The Claude card: cache first, fetch once when it is stale, and show the old figures marked stale when the fetch fails.
fn claude_card(sources: ClaudeSources<'_>, state: ClaudeState<'_>, now_ms: i64, write_cache: bool) -> QuotaCard {
    let (base, app_name, blocked_until_ms) = state;
    let cached = freshest(files::read_shared(base, app_name), files::read_own(base, app_name));
    match choose_claude(cached.as_ref(), now_ms, *blocked_until_ms) {
        ClaudeChoice::Fresh(card) | ClaudeChoice::Stale(card) => card,
        ClaudeChoice::Fetch => match fetch_claude(sources, blocked_until_ms, now_ms) {
            Ok(fetched) => {
                if write_cache {
                    files::write_own(base, app_name, &fetched);
                }
                claude_card_fresh(&fetched)
            }
            Err(error) => claude_card_after_failure(cached.as_ref(), error),
        },
    }
}

/// Asks the usage endpoint once, or says why there is no figure.
fn fetch_claude(
    sources: ClaudeSources<'_>,
    blocked_until_ms: &mut i64,
    now_ms: i64,
) -> Result<CachedClaudeQuota, String> {
    let (credentials, usage) = sources;
    let credentials = match credentials() {
        Picked::Found { credentials, .. } => credentials,
        Picked::NotFound { tried } => {
            let places = tried.iter().map(|source| source.name()).collect::<Vec<_>>().join(" / ");
            return Err(msg!(
                "watch.quota.error.credentials",
                "credentials を読めない（{places}）",
                places = places
            ));
        }
    };
    match usage(&credentials.token, now_ms) {
        ClaudeUsage::RateLimited { retry_after_ms } => {
            *blocked_until_ms = now_ms + retry_after_ms;
            Err(msg!(
                "watch.quota.error.rate_limited",
                "oauth/usage が HTTP 429（再試行まで待機中）"
            ))
        }
        ClaudeUsage::HttpError(status) => Err(msg!(
            "watch.quota.error.http",
            "oauth/usage が HTTP {status}",
            status = status
        )),
        ClaudeUsage::Failed(message) => Err(msg!(
            "watch.quota.error.failed",
            "oauth/usage の取得に失敗: {message}",
            message = message
        )),
        ClaudeUsage::Ok(rate_limits) => {
            let windows = claude_windows(&rate_limits);
            if windows.is_empty() {
                return Err(msg!(
                    "watch.quota.error.no_quota",
                    "oauth/usage が quota を返さなかった"
                ));
            }
            Ok(CachedClaudeQuota {
                fetched_at_ms: now_ms,
                plan: credentials.plan,
                windows,
            })
        }
    }
}

/// The Codex card out of what the app server said.
fn codex_card_of(answer: CodexRateLimits, now_ms: i64) -> QuotaCard {
    match answer {
        CodexRateLimits::Ok(rate_limits) => codex_card(&rate_limits, now_ms),
        CodexRateLimits::NoRateLimits => {
            failed_codex(msg!("watch.quota.error.no_rate_limits", "応答に rateLimits が無い"))
        }
        CodexRateLimits::TimedOut => failed_codex(msg!(
            "watch.quota.error.codex_timeout",
            "codex app-server がタイムアウトした"
        )),
        CodexRateLimits::Ended => failed_codex(msg!(
            "watch.quota.error.codex_ended",
            "codex app-server が応答する前に終了した"
        )),
        CodexRateLimits::CannotStart(message) => failed_codex(msg!(
            "watch.quota.error.codex_start",
            "codex を起動できない（{message}）",
            message = message
        )),
    }
}

fn failed_codex(error: String) -> QuotaCard {
    QuotaCard {
        label: "Codex".to_string(),
        plan: None,
        windows: Vec::new(),
        error: Some(error),
        fetched_at_ms: None,
        stale: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::core::quota::credentials::{ClaudeCredentials, CredentialSource};
    use serde_json::{Map, json};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    /// Not a real token; the table checks that it appears nowhere in what the cards say.
    const FAKE_TOKEN: &str = "not-a-real-token";

    #[derive(Clone, Default)]
    struct Counts {
        credentials: Arc<AtomicUsize>,
        usage: Arc<AtomicUsize>,
        codex: Arc<AtomicUsize>,
        usage_answer: Arc<Mutex<Option<ClaudeUsage>>>,
    }

    fn limits(five_hour_percent: f64) -> Map<String, serde_json::Value> {
        json!({
            "five_hour": {"utilization": five_hour_percent, "resets_at": 1_790_000_000},
            "seven_day": {"utilization": 3, "resets_at": 1_790_500_000},
        })
        .as_object()
        .unwrap()
        .clone()
    }

    fn cards_with(base: &Path, counts: &Counts, credentials: bool) -> QuotaCards {
        let (c, u, x) = (counts.clone(), counts.clone(), counts.clone());
        QuotaCards::with(
            base.to_path_buf(),
            "site",
            Sources {
                credentials: Box::new(move || {
                    c.credentials.fetch_add(1, Ordering::SeqCst);
                    if credentials {
                        Picked::Found {
                            credentials: ClaudeCredentials {
                                token: FAKE_TOKEN.to_string(),
                                plan: Some("Max 5x".to_string()),
                            },
                            from: CredentialSource::File,
                        }
                    } else {
                        Picked::NotFound {
                            tried: vec![CredentialSource::File],
                        }
                    }
                }),
                usage: Box::new(move |token, _now| {
                    assert_eq!(token, FAKE_TOKEN);
                    u.usage.fetch_add(1, Ordering::SeqCst);
                    u.usage_answer
                        .lock()
                        .unwrap()
                        .take()
                        .unwrap_or(ClaudeUsage::Ok(limits(18.0)))
                }),
                codex: Box::new(move || {
                    x.codex.fetch_add(1, Ordering::SeqCst);
                    CodexRateLimits::CannotStart("no codex here".to_string())
                }),
            },
        )
    }

    use std::path::Path;

    fn own_file_exists(base: &Path) -> bool {
        base.join("site-cache").join("next-watch-claude-quota.json").exists()
    }

    fn put_shared(base: &Path, fetched_at_ms: i64) {
        let dir = base.join("site-cache");
        std::fs::create_dir_all(&dir).unwrap();
        let quota = CachedClaudeQuota {
            fetched_at_ms,
            plan: Some("Shared".to_string()),
            windows: claude_windows(&limits(50.0)),
        };
        std::fs::write(dir.join("claude-quota.json"), quota.to_json().to_string()).unwrap();
    }

    const NOW: i64 = 1_790_000_000_000 - 3_000_000;

    #[test]
    fn a_fresh_shared_file_is_used_and_the_endpoint_is_not_asked() {
        let scratch = TempDir::new("harness-quota-cards-shared-").unwrap();
        let base = &scratch.path;
        put_shared(base, NOW - 29 * 60_000);
        let counts = Counts::default();
        let cards = cards_with(base, &counts, true).read(NOW, true);
        assert_eq!(cards[0].plan.as_deref(), Some("Shared"));
        assert_eq!(
            counts.usage.load(Ordering::SeqCst),
            0,
            "asked although the shared figures are fresh"
        );
        assert!(!own_file_exists(base));
        // Failing example: figures 30 minutes old are asked for again.
        put_shared(base, NOW - 30 * 60_000);
        let cards = cards_with(base, &counts, true).read(NOW, false);
        assert_eq!(counts.usage.load(Ordering::SeqCst), 1);
        assert_eq!(cards[0].plan.as_deref(), Some("Max 5x"));
    }

    #[test]
    fn the_watchers_own_file_is_written_in_the_loop_and_never_by_once() {
        let scratch = TempDir::new("harness-quota-cards-own-").unwrap();
        let base = &scratch.path;
        let counts = Counts::default();
        // `--once`: the figures are fetched and shown, and nothing is written (not even the directory).
        let once = cards_with(base, &counts, true).read(NOW, false);
        assert_eq!(once[0].windows.len(), 2);
        assert!(
            !base.join("site-cache").exists(),
            "--once wrote into the cache directory"
        );
        // The loop writes the watcher's own file, and the shared one is never touched.
        let looped = cards_with(base, &counts, true).read(NOW, true);
        assert_eq!(looped[0].windows, once[0].windows);
        assert!(own_file_exists(base));
        assert!(!base.join("site-cache").join("claude-quota.json").exists());
        // And the next read finds it fresh: no second request.
        let asked = counts.usage.load(Ordering::SeqCst);
        cards_with(base, &counts, true).read(NOW + 5 * 60_000, true);
        assert_eq!(counts.usage.load(Ordering::SeqCst), asked);
    }

    #[test]
    fn the_cards_are_kept_for_a_minute() {
        let scratch = TempDir::new("harness-quota-cards-memory-").unwrap();
        let base = &scratch.path;
        let counts = Counts::default();
        let mut cards = cards_with(base, &counts, true);
        cards.read(NOW, false);
        cards.read(NOW + 59_999, false);
        assert_eq!(counts.usage.load(Ordering::SeqCst), 1);
        assert_eq!(
            counts.codex.load(Ordering::SeqCst),
            1,
            "Codex is asked once a minute too"
        );
        // At a minute the sources are asked again (nothing was cached on disk, because `--once` writes nothing).
        cards.read(NOW + 60_000, false);
        assert_eq!(counts.usage.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_429_is_waited_out_with_the_old_figures_shown_stale() {
        let scratch = TempDir::new("harness-quota-cards-limited-").unwrap();
        let base = &scratch.path;
        put_shared(base, NOW - 40 * 60_000);
        let counts = Counts::default();
        *counts.usage_answer.lock().unwrap() = Some(ClaudeUsage::RateLimited {
            retry_after_ms: 5 * 60_000,
        });
        let mut cards = cards_with(base, &counts, true);
        let first = cards.read(NOW, true);
        assert!(first[0].stale && first[0].error.as_deref().is_some_and(|error| error.contains("429")));
        assert_eq!(counts.usage.load(Ordering::SeqCst), 1);
        // Within the wait, a read a minute later shows the old figures stale without asking.
        let second = cards.read(NOW + 61_000, true);
        assert!(second[0].stale && second[0].error.is_none());
        assert_eq!(counts.usage.load(Ordering::SeqCst), 1, "asked while rate limited");
        // After the wait it asks again.
        let third = cards.read(NOW + 5 * 60_000 + 1, true);
        assert!(!third[0].stale);
        assert_eq!(counts.usage.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_failure_is_a_reason_on_the_card_and_never_the_token() {
        let scratch = TempDir::new("harness-quota-cards-fail-").unwrap();
        let base = &scratch.path;
        // No credentials: the reason names where it looked, and the endpoint is not asked.
        let counts = Counts::default();
        let none = cards_with(base, &counts, false).read(NOW, true);
        assert!(
            none[0]
                .error
                .as_deref()
                .is_some_and(|error| error.contains(".credentials.json"))
        );
        assert!(none[0].windows.is_empty());
        assert_eq!(counts.usage.load(Ordering::SeqCst), 0);
        // The other failures: HTTP error, transport failure, an answer with no window. None has a window, and none says the token.
        for answer in [
            ClaudeUsage::HttpError(503),
            ClaudeUsage::Failed("connection refused".to_string()),
            ClaudeUsage::Ok(Map::new()),
        ] {
            let counts = Counts::default();
            *counts.usage_answer.lock().unwrap() = Some(answer);
            let cards = cards_with(base, &counts, true).read(NOW, false);
            assert!(cards[0].error.is_some() && cards[0].windows.is_empty() && !cards[0].stale);
            let shown = serde_json::to_string(&cards.iter().map(QuotaCard::to_json).collect::<Vec<_>>()).unwrap();
            assert!(!shown.contains(FAKE_TOKEN), "{shown}");
        }
        // Codex: each way it can fail is a reason on its card, which keeps its row.
        let cards = cards_with(base, &Counts::default(), true).read(NOW, false);
        assert_eq!(cards[1].label, "Codex");
        assert!(
            cards[1]
                .error
                .as_deref()
                .is_some_and(|error| error.contains("no codex here"))
        );
        for (answer, says) in [
            (CodexRateLimits::TimedOut, "タイムアウト"),
            (CodexRateLimits::Ended, "終了した"),
            (CodexRateLimits::NoRateLimits, "rateLimits"),
        ] {
            assert!(
                codex_card_of(answer, NOW)
                    .error
                    .is_some_and(|error| error.contains(says))
            );
        }
    }

    #[test]
    fn the_codex_card_is_made_from_the_answer() {
        let answer = json!({"planType": "plus", "primary": {"usedPercent": 3, "windowDurationMins": 300, "resetsAt": 1_790_000_000}});
        let card = codex_card_of(CodexRateLimits::Ok(answer.as_object().unwrap().clone()), NOW);
        assert_eq!(
            (card.plan.as_deref(), card.windows.len(), card.fetched_at_ms),
            (Some("Plus"), 1, Some(NOW))
        );
    }
}
