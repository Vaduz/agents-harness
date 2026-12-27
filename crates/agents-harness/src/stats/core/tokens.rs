//! Tokens in an agent's conversation record: what one line says, and the total over a span. Pure.
//!
//! The two agents write them differently, and both were measured on one real record each (a Claude record of 2026-11-02, a Codex rollout of 2026-08-30).
//!
//! - Claude: an `assistant` line carries `message.usage`. One reply is written as several lines, one per block of content, and each repeats the same `message.id` and the same `usage` (up to 9 lines for one reply in the
//!   record measured), so a reply is counted once, by `message.id`, at the time of its first line. The four fields are kept in separate columns: `input_tokens`, `output_tokens`, `cache_read_input_tokens`, `cache_creation_input_tokens`.
//! - Codex: a `token_count` event carries `info.total_token_usage`, which is cumulative over the thread. It is not added up: the total at the start of the span is taken away from the total at its end. The fields are
//!   `input_tokens` (which includes the cached ones, so the input column is `input_tokens` minus `cached_input_tokens`), `cached_input_tokens` and `output_tokens`; `cache_creation_input_tokens` has no counterpart and is 0.
//!
//! The subagents' records of Claude (separate files under the parent conversation's directory) are not read: a subagent's tokens are not in the total, and the tables say so.

use serde_json::Value;

use crate::iso;

/// The four columns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Usage {
    pub fn plus(self, other: Usage) -> Usage {
        Usage {
            input: self.input + other.input,
            output: self.output + other.output,
            cache_read: self.cache_read + other.cache_read,
            cache_write: self.cache_write + other.cache_write,
        }
    }

    /// `self - earlier`, never below 0 in a column.
    pub fn minus(self, earlier: Usage) -> Usage {
        Usage {
            input: self.input.saturating_sub(earlier.input),
            output: self.output.saturating_sub(earlier.output),
            cache_read: self.cache_read.saturating_sub(earlier.cache_read),
            cache_write: self.cache_write.saturating_sub(earlier.cache_write),
        }
    }
}

/// A figure that may not be known: a total, "no record" (the span is before the log began), or "unreadable" (the transcript is missing or has no times).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counted<T> {
    Known(T),
    NoRecord,
    Unreadable,
}

/// What one line of a Claude record says: the time and the reply it counts, if it counts one.
pub fn claude_line(value: &Value) -> Option<(i64, String, Usage)> {
    if value.get("type")?.as_str()? != "assistant" {
        return None;
    }
    let at = iso::parse(value.get("timestamp")?.as_str()?)?;
    let message = value.get("message")?;
    let id = message.get("id")?.as_str()?.to_string();
    let usage = message.get("usage")?;
    let field = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    Some((
        at,
        id,
        Usage {
            input: field("input_tokens"),
            output: field("output_tokens"),
            cache_read: field("cache_read_input_tokens"),
            cache_write: field("cache_creation_input_tokens"),
        },
    ))
}

/// What one line of a Codex rollout says: the time and the cumulative total, when it is a `token_count`.
pub fn codex_line(value: &Value) -> Option<(i64, Usage)> {
    let payload = value.get("payload")?;
    if payload.get("type")?.as_str()? != "token_count" {
        return None;
    }
    let at = iso::parse(value.get("timestamp")?.as_str()?)?;
    let total = payload.get("info")?.get("total_token_usage")?;
    let field = |key: &str| total.get(key).and_then(Value::as_u64).unwrap_or(0);
    Some((
        at,
        Usage {
            // Codex's `input_tokens` includes the cached ones (`total_tokens` is input plus output, measured on the same rollout), and Claude's does not. The input column is the part that was not cached, so the two agents' columns mean the same.
            input: field("input_tokens").saturating_sub(field("cached_input_tokens")),
            output: field("output_tokens"),
            cache_read: field("cached_input_tokens"),
            cache_write: 0,
        },
    ))
}

/// The readings of one conversation record, from which any span is totalled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// Replies, each once: (time of the first line, usage).
    Replies(Vec<(i64, Usage)>),
    /// Cumulative totals in time order: (time, total so far).
    Cumulative(Vec<(i64, Usage)>),
}

impl Record {
    /// The text of a Claude record, read line by line. A line that is not JSON is skipped. Each `message.id` is counted once, at the time of the first line that has it.
    pub fn of_claude(text: &str) -> Record {
        let mut seen = std::collections::BTreeSet::new();
        let mut replies = Vec::new();
        for line in text.lines() {
            let Some((at, id, usage)) = serde_json::from_str::<Value>(line)
                .ok()
                .and_then(|value| claude_line(&value))
            else {
                continue;
            };
            if seen.insert(id) {
                replies.push((at, usage));
            }
        }
        Record::Replies(replies)
    }

    /// The text of a Codex rollout.
    pub fn of_codex(text: &str) -> Record {
        let mut totals: Vec<(i64, Usage)> = text
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter_map(|value| codex_line(&value))
            .collect();
        totals.sort_by_key(|(at, _)| *at);
        Record::Cumulative(totals)
    }

    /// The tokens used in `[from_ms, to_ms)`. None when the record has no reading at all: with nothing to read from, 0 would be a lie.
    pub fn between(&self, from_ms: i64, to_ms: i64) -> Option<Usage> {
        match self {
            Record::Replies(replies) => {
                if replies.is_empty() {
                    return None;
                }
                Some(
                    replies
                        .iter()
                        .filter(|(at, _)| *at >= from_ms && *at < to_ms)
                        .fold(Usage::default(), |sum, (_, usage)| sum.plus(*usage)),
                )
            }
            Record::Cumulative(totals) => {
                if totals.is_empty() {
                    return None;
                }
                let at_or_before = |limit: i64| {
                    totals
                        .iter()
                        .rev()
                        .find(|(at, _)| *at < limit)
                        .map_or(Usage::default(), |(_, usage)| *usage)
                };
                Some(at_or_before(to_ms).minus(at_or_before(from_ms)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn claude(at: &str, id: &str, input: u64, output: u64) -> String {
        json!({"type":"assistant","timestamp":at,"message":{"id":id,"usage":{
            "input_tokens":input,"output_tokens":output,"cache_read_input_tokens":100,"cache_creation_input_tokens":10}}})
        .to_string()
    }

    fn codex(at: &str, input: u64, cached: u64, output: u64) -> String {
        json!({"timestamp":at,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{
            "input_tokens":input,"cached_input_tokens":cached,"output_tokens":output,"total_tokens":input+output}}}})
        .to_string()
    }

    fn at(text: &str) -> i64 {
        iso::parse(text).unwrap()
    }

    #[test]
    fn a_claude_reply_written_as_several_lines_is_counted_once() {
        // Failing example: summing the lines would give 3 × 331.
        let text = [
            claude("2026-11-02T01:00:00Z", "m1", 2, 331),
            claude("2026-11-02T01:00:01Z", "m1", 2, 331),
            claude("2026-11-02T01:00:02Z", "m1", 2, 331),
            claude("2026-11-02T01:01:00Z", "m2", 4, 600),
        ]
        .join("\n");
        let record = Record::of_claude(&text);
        let all = record
            .between(at("2026-11-02T00:00:00Z"), at("2026-11-03T00:00:00Z"))
            .unwrap();
        assert_eq!(
            all,
            Usage {
                input: 6,
                output: 931,
                cache_read: 200,
                cache_write: 20
            }
        );
    }

    #[test]
    fn a_reply_is_placed_at_the_time_of_its_first_line() {
        let text = [
            claude("2026-11-02T01:00:00Z", "m1", 1, 10),
            claude("2026-11-02T03:00:00Z", "m1", 1, 10),
        ]
        .join("\n");
        let record = Record::of_claude(&text);
        assert_eq!(
            record
                .between(at("2026-11-02T00:00:00Z"), at("2026-11-02T02:00:00Z"))
                .unwrap()
                .output,
            10
        );
        assert_eq!(
            record
                .between(at("2026-11-02T02:00:00Z"), at("2026-11-02T04:00:00Z"))
                .unwrap()
                .output,
            0
        );
    }

    #[test]
    fn a_codex_total_is_the_difference_of_the_cumulative_figures_and_not_their_sum() {
        let text = [
            codex("2026-08-30T00:00:00Z", 100, 40, 10),
            codex("2026-08-30T01:00:00Z", 300, 100, 30),
            codex("2026-08-30T02:00:00Z", 700, 250, 70),
        ]
        .join("\n");
        let record = Record::of_codex(&text);
        // Between the first and the third: the uncached input goes from 60 to 450, so 390. Failing example: adding the three would give 710 in.
        let span = record
            .between(at("2026-08-30T00:30:00Z"), at("2026-08-30T03:00:00Z"))
            .unwrap();
        assert_eq!(
            (span.input, span.output, span.cache_read, span.cache_write),
            (390, 60, 210, 0)
        );
        let from_start = record
            .between(at("2026-08-30T00:00:00Z"), at("2026-08-30T01:30:00Z"))
            .unwrap();
        assert_eq!(from_start.input, 200);
    }

    #[test]
    fn a_record_with_no_reading_is_unreadable_and_not_zero() {
        assert_eq!(
            Record::of_claude("{\"type\":\"user\"}\nnot json").between(0, i64::MAX),
            None
        );
        assert_eq!(Record::of_codex("").between(0, i64::MAX), None);
    }

    #[test]
    fn a_line_without_a_time_or_an_id_is_not_counted() {
        let no_time = json!({"type":"assistant","message":{"id":"m","usage":{"output_tokens":5}}}).to_string();
        let no_id =
            json!({"type":"assistant","timestamp":"2026-11-02T01:00:00Z","message":{"usage":{"output_tokens":5}}})
                .to_string();
        assert_eq!(
            Record::of_claude(&format!("{no_time}\n{no_id}")).between(0, i64::MAX),
            None
        );
    }
}
