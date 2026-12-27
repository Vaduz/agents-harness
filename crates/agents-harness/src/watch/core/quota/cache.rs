//! The last quota figures that were fetched successfully, as the cache files hold them, and what a card is made of. Pure: the files are read and written by `io`.
//!
//! `oauth/usage` returns 429 for reasons that have nothing to do with how much quota is left, so the fewer times it is asked the better. Anything else on the machine
//! that reads the same quota (an admin page, say) can write the shared file, and the watcher reads it rather than asking again.
//!
//! **The watcher only reads the shared file.** What it fetches itself goes to a file of its own, so it never overwrites another program's copy.

use serde_json::{Map, Value, json};

use super::value::{as_record, find_weekly_model_limit, quota_number, to_epoch_ms};
use super::window::{FABLE_NAME, FIVE_HOUR_NAME, WEEKLY_NAME, WithDuration, classify};
use crate::watch::core::types::quota::{QuotaCard, QuotaWindowView};

/// How old a shared figure may be before the watcher fetches for itself. Kept **above** the caller's memory lifetime (a minute), so where the shared cache exists the
/// endpoint is never asked twice.
const SHARED_CACHE_FRESH_MS: i64 = 30 * 60_000;

/// How long to wait after a 429 whose `Retry-After` could not be read.
pub const DEFAULT_RATE_LIMIT_BACKOFF_MS: i64 = 10 * 60_000;

/// How long the cards are kept in memory before the next read.
pub const MEMORY_TTL_MS: i64 = 60_000;

/// A name that is safe in a directory name: anything outside letters, digits, `.`, `_`, and `-` becomes `-`, leading `-` and `.` and trailing `-` go, and an empty
/// result is `harness-watch`. The directory of the cache files is named after it, so two applications watching on one machine do not read each other's figures.
pub fn safe_app_name(name: &str) -> String {
    let mut replaced = String::new();
    let mut in_run = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            replaced.push(ch);
            in_run = false;
        } else if !in_run {
            replaced.push('-');
            in_run = true;
        }
    }
    let cleaned = replaced.trim_start_matches(['-', '.']).trim_end_matches('-');
    if cleaned.is_empty() {
        "harness-watch".to_string()
    } else {
        cleaned.to_string()
    }
}

/// What the cache files hold: when the figures were measured, the plan, and the windows (`reset` in epoch milliseconds).
#[derive(Clone, Debug, PartialEq)]
pub struct CachedClaudeQuota {
    pub fetched_at_ms: i64,
    pub plan: Option<String>,
    pub windows: Vec<QuotaWindowView>,
}

impl CachedClaudeQuota {
    /// The JSON the file holds. The keys are the agreement with the other programs that share the file.
    pub fn to_json(&self) -> Value {
        json!({
            "fetchedAtMs": self.fetched_at_ms,
            "plan": self.plan,
            "windows": self.windows.iter().map(|window| json!({
                "name": window.name,
                "usedPercent": window.used_percent,
                "resetsAtMs": window.resets_at_ms,
            })).collect::<Vec<_>>(),
        })
    }
}

/// Lets through only what can be read. A file with **no** window at all counts as no value: a card with no windows is a heading with nothing under it. A file in an
/// older or broken shape reads as nothing, which just means the caller fetches for itself.
pub fn parse_cached_quota(value: &Value) -> Option<CachedClaudeQuota> {
    let record = value.as_object()?;
    let fetched_at_ms = quota_number(record.get("fetchedAtMs"))?;
    let windows: Vec<QuotaWindowView> = record
        .get("windows")?
        .as_array()?
        .iter()
        .filter_map(|window| {
            let window = window.as_object()?;
            Some(QuotaWindowView {
                name: window.get("name")?.as_str()?.to_string(),
                used_percent: quota_number(window.get("usedPercent"))?,
                resets_at_ms: quota_number(window.get("resetsAtMs")).map(|ms| ms as i64),
            })
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    Some(CachedClaudeQuota {
        fetched_at_ms: fetched_at_ms as i64,
        plan: record.get("plan").and_then(Value::as_str).map(str::to_string),
        windows,
    })
}

/// Whichever cached copy is newer, or None when there is none.
pub fn freshest(shared: Option<CachedClaudeQuota>, own: Option<CachedClaudeQuota>) -> Option<CachedClaudeQuota> {
    match (shared, own) {
        (Some(shared), Some(own)) => Some(if own.fetched_at_ms > shared.fetched_at_ms {
            own
        } else {
            shared
        }),
        (shared, own) => shared.or(own),
    }
}

/// One window of the usage response, ready to show.
fn window_from(name: &str, value: Option<&Value>) -> Option<QuotaWindowView> {
    let record = as_record(value)?;
    let used_percent =
        quota_number(record.get("utilization")).or_else(|| quota_number(record.get("used_percentage")))?;
    Some(QuotaWindowView {
        name: name.to_string(),
        used_percent,
        resets_at_ms: to_epoch_ms(record.get("resets_at")),
    })
}

/// The per-model weekly window. One with no reset time is a placeholder, so it is left out.
fn fable_window(limits: Option<&Value>) -> Option<QuotaWindowView> {
    let found = find_weekly_model_limit(limits, "fable")?;
    let resets_at_ms = to_epoch_ms(Some(&found.resets_at))?;
    Some(QuotaWindowView {
        name: FABLE_NAME.to_string(),
        used_percent: found.used_percent,
        resets_at_ms: Some(resets_at_ms),
    })
}

/// The windows of a usage response: five-hour, weekly, and the per-model weekly one. Empty when the response has none of them.
pub fn claude_windows(rate_limits: &Map<String, Value>) -> Vec<QuotaWindowView> {
    [
        window_from(FIVE_HOUR_NAME, rate_limits.get("five_hour")),
        window_from(WEEKLY_NAME, rate_limits.get("seven_day")),
        fable_window(rate_limits.get("limits")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The Codex card out of the app server's answer. Which of primary and secondary is which is **not fixed**, so they are sorted by their actual length; the length was
/// only needed for sorting, so it does not travel on.
pub fn codex_card(rate_limits: &Map<String, Value>, fetched_at_ms: i64) -> QuotaCard {
    let window = |value: Option<&Value>| -> Option<WithDuration<QuotaWindowView>> {
        let record = as_record(value)?;
        Some(WithDuration {
            window_minutes: quota_number(record.get("windowDurationMins")).map(|minutes| minutes as i64),
            window: QuotaWindowView {
                name: String::new(),
                used_percent: quota_number(record.get("usedPercent"))?,
                resets_at_ms: to_epoch_ms(record.get("resetsAt")),
            },
        })
    };
    let (five_hour, weekly) = classify(vec![
        window(rate_limits.get("primary")),
        window(rate_limits.get("secondary")),
    ]);
    let mut windows = Vec::new();
    if let Some(window) = five_hour {
        windows.push(QuotaWindowView {
            name: FIVE_HOUR_NAME.to_string(),
            ..window
        });
    }
    if let Some(window) = weekly {
        windows.push(QuotaWindowView {
            name: WEEKLY_NAME.to_string(),
            ..window
        });
    }
    let plan = rate_limits.get("planType").and_then(Value::as_str).map(capitalize);
    QuotaCard {
        label: "Codex".to_string(),
        plan,
        windows,
        error: None,
        fetched_at_ms: Some(fetched_at_ms),
        stale: false,
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(head) => head.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What to do about the Claude card.
#[derive(Clone, Debug, PartialEq)]
pub enum ClaudeChoice {
    /// The cached figures are fresh: show them.
    Fresh(QuotaCard),
    /// Rate limited, and the old figures are all there is: show them marked stale, without asking.
    Stale(QuotaCard),
    /// Ask the usage endpoint once.
    Fetch,
}

fn claude_card_from(cached: &CachedClaudeQuota, stale: bool, error: Option<String>) -> QuotaCard {
    QuotaCard {
        label: "Claude".to_string(),
        plan: cached.plan.clone(),
        windows: cached.windows.clone(),
        error,
        fetched_at_ms: Some(cached.fetched_at_ms),
        stale,
    }
}

/// Decides cache first: a figure younger than `SHARED_CACHE_FRESH_MS` is shown; while rate limited (`now_ms < blocked_until_ms`) nothing is asked and a cached
/// figure of any age is shown stale; otherwise the endpoint is asked once.
pub fn choose_claude(cached: Option<&CachedClaudeQuota>, now_ms: i64, blocked_until_ms: i64) -> ClaudeChoice {
    match cached {
        Some(cached) if now_ms - cached.fetched_at_ms < SHARED_CACHE_FRESH_MS => {
            ClaudeChoice::Fresh(claude_card_from(cached, false, None))
        }
        Some(cached) if now_ms < blocked_until_ms => ClaudeChoice::Stale(claude_card_from(cached, true, None)),
        _ => ClaudeChoice::Fetch,
    }
}

/// The card after a fetch that failed: the old figures marked stale with the reason when there are any, and otherwise a card that carries only the reason.
pub fn claude_card_after_failure(cached: Option<&CachedClaudeQuota>, error: String) -> QuotaCard {
    match cached {
        Some(cached) => claude_card_from(cached, true, Some(error)),
        None => QuotaCard {
            label: "Claude".to_string(),
            plan: None,
            windows: Vec::new(),
            error: Some(error),
            fetched_at_ms: None,
            stale: false,
        },
    }
}

/// The card after a fetch that worked.
pub fn claude_card_fresh(fetched: &CachedClaudeQuota) -> QuotaCard {
    claude_card_from(fetched, false, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cached(fetched_at_ms: i64) -> CachedClaudeQuota {
        CachedClaudeQuota {
            fetched_at_ms,
            plan: Some("Max 5x".to_string()),
            windows: vec![QuotaWindowView {
                name: "5h".to_string(),
                used_percent: 12.0,
                resets_at_ms: Some(fetched_at_ms + 3_600_000),
            }],
        }
    }

    #[test]
    fn a_cache_file_round_trips_and_only_what_can_be_read_is_let_through() {
        let value = cached(1_000);
        assert_eq!(parse_cached_quota(&value.to_json()), Some(value));
        // The shape other programs write: an unknown plan is fine, an unreadable window is dropped, and the rest is kept.
        let mixed = json!({"fetchedAtMs": 5, "windows": [
            {"name": "5h", "usedPercent": 3, "resetsAtMs": null},
            {"name": "7d", "usedPercent": "x"},
            {"usedPercent": 4},
            7,
        ]});
        let parsed = parse_cached_quota(&mixed).unwrap();
        assert_eq!(
            (parsed.plan, parsed.windows.len(), parsed.windows[0].resets_at_ms),
            (None, 1, None)
        );
        // Failing examples: a file with no window at all, no time, no array, an array that is not one, not an object.
        for text in [
            r#"{"fetchedAtMs":1,"windows":[]}"#,
            r#"{"windows":[{"name":"5h","usedPercent":1}]}"#,
            r#"{"fetchedAtMs":1}"#,
            r#"{"fetchedAtMs":1,"windows":"x"}"#,
            r"[1]",
            r"null",
        ] {
            assert_eq!(parse_cached_quota(&serde_json::from_str(text).unwrap()), None, "{text}");
        }
    }

    #[test]
    fn an_application_name_is_made_safe_for_a_directory_name() {
        let cases = [
            ("agents-harness", "agents-harness"),
            ("@scope/pkg name", "scope-pkg-name"),
            ("..hidden", "hidden"),
            ("trailing--", "trailing"),
            ("a  b", "a-b"),
            ("日本語", "harness-watch"),
            ("", "harness-watch"),
        ];
        for (name, want) in cases {
            assert_eq!(safe_app_name(name), want, "{name}");
        }
    }

    #[test]
    fn the_newer_of_the_two_files_wins() {
        assert_eq!(
            freshest(Some(cached(1)), Some(cached(2))).map(|c| c.fetched_at_ms),
            Some(2)
        );
        assert_eq!(
            freshest(Some(cached(3)), Some(cached(2))).map(|c| c.fetched_at_ms),
            Some(3)
        );
        assert_eq!(freshest(None, Some(cached(2))).map(|c| c.fetched_at_ms), Some(2));
        assert_eq!(freshest(Some(cached(3)), None).map(|c| c.fetched_at_ms), Some(3));
        assert_eq!(freshest(None, None), None);
    }

    #[test]
    fn a_cached_figure_is_fresh_for_thirty_minutes_and_stale_only_while_rate_limited() {
        let now = 100 * 60_000;
        // Passing examples: 29 minutes old is shown as it is.
        let young = cached(now - 29 * 60_000);
        assert!(matches!(choose_claude(Some(&young), now, 0), ClaudeChoice::Fresh(card) if !card.stale));
        // Failing examples: 30 minutes old is fetched again; while rate limited it is shown stale instead of asked; with nothing cached it is fetched.
        let old = cached(now - 30 * 60_000);
        assert_eq!(choose_claude(Some(&old), now, 0), ClaudeChoice::Fetch);
        assert!(matches!(choose_claude(Some(&old), now, now + 1), ClaudeChoice::Stale(card) if card.stale));
        assert_eq!(
            choose_claude(Some(&old), now, now),
            ClaudeChoice::Fetch,
            "the block ends at the moment given"
        );
        assert_eq!(choose_claude(None, now, now + 1), ClaudeChoice::Fetch);
    }

    #[test]
    fn a_failed_fetch_keeps_the_old_figures_marked_stale() {
        let with_old = claude_card_after_failure(Some(&cached(9)), "oauth/usage HTTP 500".to_string());
        assert!(with_old.stale && with_old.error.is_some() && with_old.windows.len() == 1);
        assert_eq!(with_old.fetched_at_ms, Some(9));
        let without = claude_card_after_failure(None, "x".to_string());
        assert!(!without.stale && without.windows.is_empty() && without.fetched_at_ms.is_none());
    }

    #[test]
    fn the_usage_response_gives_the_three_windows() {
        let body = json!({
            "five_hour": {"utilization": 26.0, "resets_at": "2026-09-16T08:00:00.000000+00:00"},
            "seven_day": {"used_percentage": 40, "resets_at": 1_790_000_000},
            "limits": [{"kind": "weekly_scoped", "percent": 7, "resets_at": "2026-09-20T00:00:00Z",
                        "scope": {"model": {"display_name": "Fable"}}}],
        });
        let windows = claude_windows(body.as_object().unwrap());
        let names: Vec<_> = windows.iter().map(|window| window.name.as_str()).collect();
        assert_eq!(names, ["5h", "7d", "Fable 7d"]);
        assert_eq!(windows[0].used_percent, 26.0);
        assert!(windows.iter().all(|window| window.resets_at_ms.is_some()));
        // Failing examples: nothing recognised gives no window; a window with no percentage is not one; a placeholder per-model limit is left out.
        assert!(claude_windows(json!({"other": 1}).as_object().unwrap()).is_empty());
        assert!(claude_windows(json!({"five_hour": {"resets_at": 1}}).as_object().unwrap()).is_empty());
        let placeholder = json!({"limits": [{"kind": "weekly_scoped", "percent": 0, "resets_at": null,
                                             "scope": {"model": {"display_name": "Fable"}}}]});
        assert!(claude_windows(placeholder.as_object().unwrap()).is_empty());
    }

    #[test]
    fn the_resets_at_may_be_an_epoch_in_seconds_or_an_iso_string_in_the_window() {
        let body = json!({"five_hour": {"utilization": 1, "resets_at": 1_790_000_000}});
        assert_eq!(
            claude_windows(body.as_object().unwrap())[0].resets_at_ms,
            Some(1_790_000_000_000)
        );
        let body = json!({"five_hour": {"utilization": 1, "resets_at": "2026-09-16T08:00:00Z"}});
        assert!(claude_windows(body.as_object().unwrap())[0].resets_at_ms.is_some());
        let body = json!({"five_hour": {"utilization": 1, "resets_at": null}});
        assert_eq!(claude_windows(body.as_object().unwrap())[0].resets_at_ms, None);
    }

    #[test]
    fn the_codex_windows_are_sorted_by_length_whichever_is_primary() {
        let answer = |primary: i64, secondary: i64| {
            json!({
                "planType": "plus",
                "primary": {"usedPercent": 3, "windowDurationMins": primary, "resetsAt": 1_790_000_000},
                "secondary": {"usedPercent": 40, "windowDurationMins": secondary, "resetsAt": 1_790_500_000},
            })
        };
        for (primary, secondary) in [(300, 10080), (10080, 300)] {
            let card = codex_card(answer(primary, secondary).as_object().unwrap(), 5);
            assert_eq!(card.plan.as_deref(), Some("Plus"));
            assert_eq!(card.fetched_at_ms, Some(5));
            let named: Vec<_> = card
                .windows
                .iter()
                .map(|window| (window.name.as_str(), window.used_percent))
                .collect();
            let want = if primary == 300 {
                [("5h", 3.0), ("7d", 40.0)]
            } else {
                [("5h", 40.0), ("7d", 3.0)]
            };
            assert_eq!(named, want, "primary {primary}");
        }
        // Failing example: a window of a length that is neither is left out rather than shown under a name that might be wrong.
        let odd = json!({"primary": {"usedPercent": 3, "windowDurationMins": 60}});
        assert!(codex_card(odd.as_object().unwrap(), 5).windows.is_empty());
    }
}
