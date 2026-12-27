//! Reading the numbers out of a quota API's response, and the wait a 429 asks for. Pure.

use serde_json::{Map, Value};

use crate::iso;

/// A number from an external API. `null`, a missing key, and the empty string are not zero.
pub fn quota_number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64().filter(|number| number.is_finite()),
        Value::String(text) => {
            let text = text.trim();
            if text.is_empty() {
                None
            } else {
                text.parse::<f64>().ok().filter(|number| number.is_finite())
            }
        }
        _ => None,
    }
}

/// `value` as a JSON object, or None.
pub fn as_record(value: Option<&Value>) -> Option<&Map<String, Value>> {
    value?.as_object()
}

/// An epoch in seconds (a number) or an ISO 8601 string, as epoch milliseconds.
pub fn to_epoch_ms(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => {
            let seconds = number.as_f64().filter(|number| number.is_finite())?;
            Some((seconds * 1000.0).round() as i64)
        }
        Value::String(text) => iso::parse(text),
        _ => None,
    }
}

/// `Retry-After`, in seconds or as an HTTP date, as milliseconds to wait. `fallback_ms` when it is missing, zero, or already past.
pub fn retry_after_ms(value: Option<&str>, now_ms: i64, fallback_ms: i64) -> i64 {
    let Some(value) = value else { return fallback_ms };
    let trimmed = value.trim();
    if !trimmed.is_empty()
        && trimmed.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(seconds) = trimmed.parse::<i64>()
        && seconds > 0
    {
        return seconds.saturating_mul(1000);
    }
    match http_date(trimmed) {
        Some(at_ms) if at_ms > now_ms => at_ms - now_ms,
        _ => fallback_ms,
    }
}

/// An HTTP date in the IMF-fixdate form (`Wed, 21 Oct 2026 07:28:00 GMT`), as epoch milliseconds. None for any other form.
fn http_date(text: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (_weekday, rest) = text.split_once(", ")?;
    let mut parts = rest.split(' ');
    let day: u32 = parts.next()?.parse().ok()?;
    let month_name = parts.next()?;
    let month = MONTHS.iter().position(|name| *name == month_name)? + 1;
    let year: u32 = parts.next()?.parse().ok()?;
    let time = parts.next()?;
    if parts.next() != Some("GMT") || parts.next().is_some() {
        return None;
    }
    iso::parse(&format!("{year:04}-{month:02}-{day:02}T{time}Z"))
}

/// A per-model weekly window found in `limits[]`.
#[derive(Clone, Debug, PartialEq)]
pub struct ScopedQuotaWindow {
    pub used_percent: f64,
    pub resets_at: Value,
}

/// Finds the weekly window of the model whose display name contains `model_name` in a `limits[]` array. Some models appear there as `weekly_scoped` rather
/// than at the top level.
///
/// **A window with no `resets_at` is not a window.** An account without such a limit still gets a placeholder (`{kind: weekly_scoped, percent: 0, resets_at: null,
/// ...}`), and taking it would put a permanent "0%, no reset" bar on the screen. `is_active` cannot be the test: a real weekly limit is also `false` while the
/// five-hour window is the binding one.
pub fn find_weekly_model_limit(value: Option<&Value>, model_name: &str) -> Option<ScopedQuotaWindow> {
    let needle = model_name.to_lowercase();
    value?
        .as_array()?
        .iter()
        .find_map(|item| scoped_window_for(item, &needle))
}

fn scoped_window_for(item: &Value, needle: &str) -> Option<ScopedQuotaWindow> {
    let limit = item.as_object()?;
    if limit.get("kind").and_then(Value::as_str) != Some("weekly_scoped") {
        return None;
    }
    let display_name = as_record(limit.get("scope"))
        .and_then(|scope| as_record(scope.get("model")))
        .and_then(|model| model.get("display_name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if !display_name.to_lowercase().contains(needle) {
        return None;
    }
    let used_percent = quota_number(limit.get("percent"))
        .or_else(|| quota_number(limit.get("utilization")))
        .or_else(|| quota_number(limit.get("used_percentage")))?;
    let resets_at = limit.get("resets_at").filter(|value| !value.is_null())?;
    Some(ScopedQuotaWindow {
        used_percent,
        resets_at: resets_at.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_number_is_read_and_an_absent_one_is_not_zero() {
        // Passing examples: a number, a numeric string. Failing examples: null, a missing key, the empty string, text, NaN-like text.
        assert_eq!(quota_number(Some(&json!(42.5))), Some(42.5));
        assert_eq!(quota_number(Some(&json!("17"))), Some(17.0));
        for value in [
            json!(null),
            json!(""),
            json!("  "),
            json!("abc"),
            json!("NaN"),
            json!([1]),
            json!(true),
        ] {
            assert_eq!(quota_number(Some(&value)), None, "{value}");
        }
        assert_eq!(quota_number(None), None);
    }

    #[test]
    fn a_reset_time_is_read_as_an_epoch_in_seconds_or_an_iso_string() {
        assert_eq!(to_epoch_ms(Some(&json!(1_790_000_000))), Some(1_790_000_000_000));
        assert_eq!(to_epoch_ms(Some(&json!(1_790_000_000.5))), Some(1_790_000_000_500));
        assert_eq!(
            to_epoch_ms(Some(&json!("2026-09-16T08:00:00.123456+00:00"))),
            iso::parse("2026-09-16T08:00:00.123Z")
        );
        for value in [json!(null), json!("soon"), json!(true), json!({})] {
            assert_eq!(to_epoch_ms(Some(&value)), None, "{value}");
        }
        assert_eq!(to_epoch_ms(None), None);
    }

    #[test]
    fn retry_after_reads_seconds_and_a_date_and_falls_back_otherwise() {
        let now = iso::parse("2026-10-21T07:00:00Z").unwrap();
        let fallback = 600_000;
        // Passing examples: seconds, an HTTP date in the future.
        assert_eq!(retry_after_ms(Some("30"), now, fallback), 30_000);
        assert_eq!(retry_after_ms(Some(" 120 "), now, fallback), 120_000);
        assert_eq!(
            retry_after_ms(Some("Wed, 21 Oct 2026 07:28:00 GMT"), now, fallback),
            28 * 60_000
        );
        // Failing examples: nothing, zero, a negative, a date already past, text, an unknown date form.
        for value in [
            None,
            Some("0"),
            Some("-5"),
            Some("Wed, 21 Oct 2026 06:00:00 GMT"),
            Some("soon"),
            Some(""),
            Some("Wednesday, 21-Oct-26 07:28:00 GMT"),
        ] {
            assert_eq!(retry_after_ms(value, now, fallback), fallback, "{value:?}");
        }
    }

    #[test]
    fn a_weekly_model_window_needs_a_reset_time() {
        let limits = json!([
            {"kind": "weekly", "percent": 5, "resets_at": "2026-09-20T00:00:00Z"},
            {"kind": "weekly_scoped", "percent": 0, "resets_at": null, "is_active": false,
             "scope": {"model": {"id": null, "display_name": "Fable"}}},
            {"kind": "weekly_scoped", "utilization": 41, "resets_at": 1_790_000_000,
             "scope": {"model": {"display_name": "Claude Fable"}}},
        ]);
        // Passing example: the entry with a reset time is taken, the placeholder before it is not.
        let found = find_weekly_model_limit(Some(&limits), "fable").unwrap();
        assert_eq!(found.used_percent, 41.0);
        assert_eq!(found.resets_at, json!(1_790_000_000));
        // Failing examples: another model, no array, no scoped entry.
        assert_eq!(find_weekly_model_limit(Some(&limits), "opus"), None);
        assert_eq!(find_weekly_model_limit(Some(&json!({})), "fable"), None);
        assert_eq!(find_weekly_model_limit(None, "fable"), None);
        assert_eq!(
            find_weekly_model_limit(Some(&json!([{"kind": "weekly", "percent": 5}])), "fable"),
            None
        );
    }
}
