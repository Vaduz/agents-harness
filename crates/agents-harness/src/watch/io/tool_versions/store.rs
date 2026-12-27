//! What the reader remembers between reads: the rows of the last read in memory, and the answers and the back-off that outlive the process.
//!
//! The decisions here take the time as an argument: whether the memory is still young, whether a stored answer is, how far a stored back-off is believed, and whether
//! a request will go out at all. They stay in `io` because they are written in terms of `releases_cache`, the file's own types.

use super::ToolVersions;
use super::row::ReadOne;
use crate::watch::core::types::machine::ToolVersionRow;
use crate::watch::io::releases_cache::{self, Release};

/// The furthest past the last request that a stored back-off is believed: a day (a back-off is set by a request, so it cannot lie further ahead than that
/// request). A file with a wild value (a clock that was wrong when it was written) must not hold the reader off for good.
pub(super) const STORED_BACKOFF_LIMIT_MS: i64 = 24 * 60 * 60_000;

pub(super) struct Cache {
    pub(super) at_ms: i64,
    pub(super) rows: Vec<ToolVersionRow>,
}

/// Makes the cache count as read long ago when an update just ran, so that the next check reads again.
pub(super) fn expire_cache(cache: &mut Option<Cache>, installed_stale: bool) {
    if let (true, Some(cache)) = (installed_stale, cache) {
        cache.at_ms = i64::MIN / 2;
    }
}

/// Whether the cache was read less than `ttl_ms` before `now_ms` (then nothing is read).
pub(super) fn cache_is_fresh(cache: Option<&Cache>, now_ms: i64, ttl_ms: i64) -> bool {
    cache.is_some_and(|cache| now_ms - cache.at_ms < ttl_ms)
}

/// The end of the back-off that the disk records, at most `STORED_BACKOFF_LIMIT_MS` after the last request (a last request time in the future counts as `now_ms`, so the back-off does not outlast the limit).
pub(super) fn stored_blocked_until_ms(stored: &releases_cache::ReleaseCache, now_ms: i64) -> i64 {
    stored.blocked_until_ms.min(
        stored
            .last_asked_at_ms
            .min(now_ms)
            .saturating_add(STORED_BACKOFF_LIMIT_MS),
    )
}

/// The stored answer for `repo` if it is young enough (fetched less than `ttl_ms` ago, and not in the future) to use without asking.
pub(super) fn fresh_release<'a>(
    stored: &'a releases_cache::ReleaseCache,
    repo: &str,
    now_ms: i64,
    ttl_ms: i64,
) -> Option<&'a Release> {
    stored
        .releases
        .get(repo)
        .filter(|release| (0..ttl_ms).contains(&(now_ms - release.fetched_at_ms)))
}

/// Whether a request will go out: no back-off, and some repo has no fresh stored answer.
pub(super) fn will_ask<'a>(
    stored: &releases_cache::ReleaseCache,
    mut repos: impl Iterator<Item = &'a str>,
    blocked: bool,
    now_ms: i64,
    ttl_ms: i64,
) -> bool {
    !blocked && repos.any(|repo| fresh_release(stored, repo, now_ms, ttl_ms).is_none())
}

impl ToolVersions {
    /// What other processes (and this one, earlier) left on disk: answers that are still fresh, and a back-off that has not ended.
    pub(super) fn read_store(&self) -> releases_cache::ReleaseCache {
        self.store
            .as_deref()
            .map_or_default(|dir| releases_cache::read_for(dir, &self.api))
    }

    /// Keeps the latest end of the back-off any CLI's read reported.
    pub(super) fn take_over_backoff(&mut self, read: &[ReadOne]) {
        for one in read {
            if let Some(until) = one.blocked_until_ms {
                self.blocked_until_ms = self.blocked_until_ms.max(until);
            }
        }
    }

    /// Writes what this read learned to the store (nothing when the store is absent, is read-only, or no request went out).
    pub(super) fn write_store(&self, read: &[ReadOne], now_ms: i64) {
        let (Some(dir), true) = (&self.store, self.store_writes) else {
            return;
        };
        if !read.iter().any(|one| one.asked) {
            return;
        }
        let fetched: Vec<(&str, &String)> = self
            .tools
            .iter()
            .zip(read)
            .filter_map(|(tool, one)| Some((tool.repo.as_str(), one.fetched.as_ref()?)))
            .collect();
        let until = read.iter().filter_map(|one| one.blocked_until_ms).max();
        releases_cache::update_for(dir, &self.api, |cache| {
            cache.last_asked_at_ms = now_ms;
            for (repo, latest) in fetched {
                cache.releases.insert(
                    repo.to_string(),
                    Release {
                        latest: latest.clone(),
                        fetched_at_ms: now_ms,
                    },
                );
            }
            if let Some(until) = until {
                cache.blocked_until_ms = cache.blocked_until_ms.max(until);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored_with(repo: &str, fetched_at_ms: i64) -> releases_cache::ReleaseCache {
        let mut stored = releases_cache::ReleaseCache::default();
        stored.releases.insert(
            repo.to_string(),
            Release {
                latest: "1.0.0".to_string(),
                fetched_at_ms,
            },
        );
        stored
    }

    #[test]
    fn the_cache_is_fresh_only_inside_the_ttl_and_an_update_that_just_ran_ends_that() {
        let cache = || {
            Some(Cache {
                at_ms: 1_000,
                rows: Vec::new(),
            })
        };
        assert!(cache_is_fresh(cache().as_ref(), 1_000 + 9, 10));
        // Failing examples: exactly the ttl later, no cache at all, and a cache that an update expired.
        assert!(!cache_is_fresh(cache().as_ref(), 1_000 + 10, 10));
        assert!(!cache_is_fresh(None, 1_000, 10));
        let mut expired = cache();
        expire_cache(&mut expired, true);
        assert!(!cache_is_fresh(expired.as_ref(), 1_000, 10));
        let mut kept = cache();
        expire_cache(&mut kept, false);
        assert!(cache_is_fresh(kept.as_ref(), 1_000, 10));
        expire_cache(&mut None, true);
    }

    #[test]
    fn a_stored_answer_is_fresh_inside_the_ttl_and_not_when_old_or_from_the_future() {
        let stored = stored_with("owner/name", 1_000);
        assert!(fresh_release(&stored, "owner/name", 1_009, 10).is_some());
        assert!(fresh_release(&stored, "owner/name", 1_000, 10).is_some());
        // Failing examples: ttl reached, fetched after `now_ms`, and another repo.
        assert!(fresh_release(&stored, "owner/name", 1_010, 10).is_none());
        assert!(fresh_release(&stored, "owner/name", 999, 10).is_none());
        assert!(fresh_release(&stored, "owner/other", 1_000, 10).is_none());
    }

    #[test]
    fn the_stored_back_off_is_cut_to_the_limit_after_the_last_request() {
        let mut stored = releases_cache::ReleaseCache {
            blocked_until_ms: 5_000,
            last_asked_at_ms: 1_000,
            ..Default::default()
        };
        assert_eq!(stored_blocked_until_ms(&stored, 2_000), 5_000);
        // Failing examples: a back-off far beyond the limit is cut, and a last request in the future counts as now.
        stored.blocked_until_ms = i64::MAX;
        assert_eq!(stored_blocked_until_ms(&stored, 2_000), 1_000 + STORED_BACKOFF_LIMIT_MS);
        stored.last_asked_at_ms = 9_000_000;
        assert_eq!(stored_blocked_until_ms(&stored, 2_000), 2_000 + STORED_BACKOFF_LIMIT_MS);
        assert_eq!(
            stored_blocked_until_ms(&releases_cache::ReleaseCache::default(), 2_000),
            0
        );
    }

    #[test]
    fn a_request_goes_out_only_without_a_back_off_and_with_a_repo_that_has_no_fresh_answer() {
        let stored = stored_with("owner/name", 1_000);
        let repos = |list: &'static [&'static str]| list.iter().copied();
        assert!(will_ask(
            &stored,
            repos(&["owner/name", "owner/other"]),
            false,
            1_005,
            10
        ));
        // Failing examples: every repo is fresh, a back-off is in force, and no repo at all.
        assert!(!will_ask(&stored, repos(&["owner/name"]), false, 1_005, 10));
        assert!(!will_ask(&stored, repos(&["owner/other"]), true, 1_005, 10));
        assert!(!will_ask(&stored, repos(&[]), false, 1_005, 10));
    }
}
