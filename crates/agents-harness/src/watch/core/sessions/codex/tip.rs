//! What a rollout says about one thread's state: the name and the model from the head, and the status, the model and the context size from the tail.

use serde_json::{Map, Value};

use super::rollout::{RolloutLine, parse_rollout_line};
use super::text;
use crate::session_status::Status;

/// How much of a prompt becomes the name.
const MAX_NAME_CHARS: usize = 40;

fn user_message_text(item: &Map<String, Value>) -> Option<String> {
    let texts: Vec<String> = item
        .get("content")?
        .as_array()?
        .iter()
        .filter_map(|part| text(part.get("text")))
        .collect();
    (!texts.is_empty()).then(|| texts.join(" "))
}

/// The prompt a person typed, out of one line. Two shapes exist, old and new.
///
/// - Newer: `event_msg` / `item_completed` with `item.type === 'UserMessage'`.
/// - Older: `event_msg` / `user_message` with a `message` string.
///
/// `response_item` with `role: 'user'` is not read: instruction files and environment information are stacked there as if the user had said them, so reading it would give every session the same name.
fn prompt_of(payload: &Map<String, Value>) -> Option<String> {
    match text(payload.get("type"))?.as_str() {
        "user_message" => text(payload.get("message")),
        "item_completed" => {
            let item = payload.get("item")?.as_object()?;
            let is_user = text(item.get("type")).as_deref() == Some("UserMessage")
                || text(item.get("item_type")).as_deref() == Some("UserMessage");
            if is_user { user_message_text(item) } else { None }
        }
        _ => None,
    }
}

/// Folds into something that fits a row: whitespace collapsed, and cut if too long. Counted in code points, so a surrogate pair is not cut in half.
fn tidy_name(prompt: &str) -> String {
    let one = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = one.chars().collect();
    if chars.len() > MAX_NAME_CHARS {
        format!("{}…", chars[..MAX_NAME_CHARS].iter().collect::<String>())
    } else {
        one
    }
}

/// The model one record names, or None when it names none.
///
/// Two shapes, and one of them is not an `event_msg`. Codex 0.154.0 writes a top-level `turn_context` record at the start of every turn, with the model on it; older versions wrote an
/// `event_msg` / `thread_settings_applied` carrying `thread_settings.model`. Reading only the second is how every Codex row came to show `-` for its model. Both are read.
fn model_in(record: &RolloutLine) -> Option<String> {
    if record.kind == "turn_context" {
        return text(record.payload.get("model"));
    }
    if record.kind != "event_msg" || text(record.payload.get("type")).as_deref() != Some("thread_settings_applied") {
        return None;
    }
    text(
        record
            .payload
            .get("thread_settings")
            .and_then(|settings| settings.get("model")),
    )
}

/// What the head of a rollout yields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodexHeadFacts {
    /// The first prompt a person typed.
    pub name: Option<String>,
    /// The model settled on first.
    pub model: Option<String>,
}

/// The name and the model, from the head of a rollout.
///
/// The name is the first prompt, so it never changes for the life of the session (renaming every turn would fill the event log with `session renamed`). The model appears only at the start of a
/// turn; during a long turn it is pushed out of the tail's window, so the first one found at the head is kept as a fallback, and a newer one read from the tail wins (which is what makes a `/model` part-way through show).
pub fn codex_head_facts(head: &str) -> CodexHeadFacts {
    let mut facts = CodexHeadFacts::default();
    for line in head.lines() {
        let Some(record) = parse_rollout_line(line) else {
            continue;
        };
        if facts.model.is_none() {
            facts.model = model_in(&record);
        }
        if record.kind != "event_msg" {
            continue;
        }
        if facts.name.is_none()
            && let Some(prompt) = prompt_of(&record.payload)
        {
            facts.name = Some(tidy_name(&prompt));
        }
        if facts.name.is_some() && facts.model.is_some() {
            break;
        }
    }
    facts
}

/// What the tail yields. The status falls back to `?`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexTip {
    /// busy while a turn runs, idle when it has finished, `?` when the tail says neither.
    pub status: Status,
    pub status_at_ms: Option<i64>,
    pub model: Option<String>,
    pub context_tokens: Option<u64>,
}

impl CodexTip {
    /// A tip that knows nothing.
    pub fn unknown() -> CodexTip {
        CodexTip {
            status: Status::Unreadable,
            status_at_ms: None,
            model: None,
            context_tokens: None,
        }
    }
}

/// The context size right now, from the most recent token count: `last_token_usage.total_tokens` as it is. The cached input count is a breakdown of the input count, not something to add to it.
fn context_tokens_of(payload: &Map<String, Value>) -> Option<u64> {
    let total = payload
        .get("info")?
        .get("last_token_usage")?
        .get("total_tokens")?
        .as_f64()?;
    (total.is_finite() && total > 0.0).then_some(total as u64)
}

/// Reads the tail backwards, stopping once the status, the model, and the context size are all known. When the tail says nothing (one turn larger than the reading window), `?` is the right answer;
/// widening the window to chase it would make a once-a-second read heavy.
pub fn codex_transcript_tip(tail: &str) -> CodexTip {
    let mut tip = CodexTip::unknown();
    for line in tail.lines().rev() {
        let Some(record) = parse_rollout_line(line) else {
            continue;
        };
        if tip.model.is_none() {
            tip.model = model_in(&record);
        }
        if record.kind != "event_msg" {
            continue;
        }
        let kind = text(record.payload.get("type")).unwrap_or_default();
        let status = match kind.as_str() {
            "task_started" => Some(Status::Busy),
            "task_complete" | "turn_aborted" => Some(Status::Idle),
            _ => None,
        };
        if let Some(status) = status
            && tip.status == Status::Unreadable
        {
            tip.status = status;
            tip.status_at_ms = record.at_ms;
        }
        if kind == "token_count" && tip.context_tokens.is_none() {
            tip.context_tokens = context_tokens_of(&record.payload);
        }
        if tip.status != Status::Unreadable && tip.model.is_some() && tip.context_tokens.is_some() {
            break;
        }
    }
    tip
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso;
    use crate::watch::core::sessions::codex::testing::{META, at, line};

    fn user_message(body: &str) -> String {
        at(
            "event_msg",
            serde_json::json!({ "type": "item_completed", "item": { "type": "UserMessage", "content": [{ "type": "text", "text": body }] } }),
        )
    }

    fn turn_context() -> String {
        at(
            "turn_context",
            serde_json::json!({ "turn_id": "01a0a836", "cwd": "/home/user/site", "model": "gpt-6-astra", "effort": "medium", "approval_policy": "on-request" }),
        )
    }

    #[test]
    fn the_name_is_the_first_prompt_a_person_typed() {
        let head = [
            META.to_string(),
            at("event_msg", serde_json::json!({ "type": "task_started" })),
            user_message("can it read text aloud?"),
        ]
        .join("\n");
        assert_eq!(codex_head_facts(&head).name.as_deref(), Some("can it read text aloud?"));
        // The older shape too.
        let old = at(
            "event_msg",
            serde_json::json!({ "type": "user_message", "message": "do the hooks run?" }),
        );
        assert_eq!(codex_head_facts(&old).name.as_deref(), Some("do the hooks run?"));
        // Failing examples: a `response_item` with role user (it would name every session the same), and nothing said yet.
        let injected = at(
            "response_item",
            serde_json::json!({ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "# AGENTS.md instructions for /home/user/site" }] }),
        );
        assert_eq!(codex_head_facts(&[META.to_string(), injected].join("\n")).name, None);
        assert_eq!(codex_head_facts(META).name, None);
    }

    #[test]
    fn a_long_or_multiline_prompt_is_folded_to_fit_a_row() {
        let facts = codex_head_facts(&user_message(&format!("{}\n\nmore", "x".repeat(60))));
        assert_eq!(facts.name, Some(format!("{}…", "x".repeat(40))));
        // Counted in code points: 41 of a multi-byte character are cut at 40, not in the middle of one.
        let facts = codex_head_facts(&user_message(&"あ".repeat(41)));
        assert_eq!(facts.name, Some(format!("{}…", "あ".repeat(40))));
        assert_eq!(
            codex_head_facts(&user_message("a  b\n c")).name.as_deref(),
            Some("a b c")
        );
    }

    #[test]
    fn the_head_keeps_the_first_model_as_a_fallback() {
        let settings = at(
            "event_msg",
            serde_json::json!({ "type": "thread_settings_applied", "thread_settings": { "model": "gpt-5.6-sol" } }),
        );
        assert_eq!(
            codex_head_facts(&[META.to_string(), settings, user_message("fix it")].join("\n")),
            CodexHeadFacts {
                name: Some("fix it".to_string()),
                model: Some("gpt-5.6-sol".to_string())
            }
        );
        // The shape 0.154.0 actually writes: a top-level `turn_context`, which a loop that filtered it out before reading made every row show `-`.
        assert_eq!(
            codex_head_facts(&[META.to_string(), turn_context(), user_message("fix it")].join("\n")),
            CodexHeadFacts {
                name: Some("fix it".to_string()),
                model: Some("gpt-6-astra".to_string())
            }
        );
    }

    fn token_count() -> String {
        at(
            "event_msg",
            serde_json::json!({
                "type": "token_count",
                "info": {
                    "last_token_usage": { "input_tokens": 85970, "cached_input_tokens": 73472, "output_tokens": 502, "total_tokens": 86472 },
                    "model_context_window": 258_400
                }
            }),
        )
    }

    fn settings() -> String {
        at(
            "event_msg",
            serde_json::json!({ "type": "thread_settings_applied", "thread_settings": { "model": "gpt-5.6-sol" } }),
        )
    }

    #[test]
    fn the_tail_says_busy_while_a_turn_runs_and_idle_after_it() {
        let started = line(
            "event_msg",
            serde_json::json!({ "type": "task_started" }),
            "2026-08-21T18:31:20.034Z",
        );
        let tip = codex_transcript_tip(&[settings(), started, token_count()].join("\n"));
        assert_eq!(tip.status, Status::Busy);
        assert_eq!(tip.status_at_ms, iso::parse("2026-08-21T18:31:20.034Z"));
        assert_eq!(tip.model.as_deref(), Some("gpt-5.6-sol"));
        // Idle once it has finished, an abort included.
        for kind in ["task_complete", "turn_aborted"] {
            assert_eq!(
                codex_transcript_tip(&at("event_msg", serde_json::json!({ "type": kind }))).status,
                Status::Idle
            );
        }
    }

    #[test]
    fn the_context_size_is_the_total_of_the_last_token_count_with_nothing_added() {
        assert_eq!(codex_transcript_tip(&token_count()).context_tokens, Some(86472));
        // Failing example: a zero total is no figure.
        let zero = at(
            "event_msg",
            serde_json::json!({ "type": "token_count", "info": { "last_token_usage": { "total_tokens": 0 } } }),
        );
        assert_eq!(codex_transcript_tip(&zero).context_tokens, None);
    }

    #[test]
    fn a_tail_that_says_nothing_leaves_the_status_unknown() {
        // The window is not widened to chase it.
        let tip = codex_transcript_tip(&at("response_item", serde_json::json!({ "type": "reasoning" })));
        assert_eq!((tip.status.as_str(), tip.status_at_ms), ("?", None));
        assert_eq!(codex_transcript_tip("").status, Status::Unreadable);
    }

    #[test]
    fn the_newest_model_in_the_tail_wins() {
        // Read backwards, so a `/model` part-way through a session is what the row shows.
        let older = at("turn_context", serde_json::json!({ "model": "gpt-5.6-sol" }));
        let tail = [
            older,
            at("event_msg", serde_json::json!({ "type": "task_started" })),
            turn_context(),
        ]
        .join("\n");
        assert_eq!(codex_transcript_tip(&tail).model.as_deref(), Some("gpt-6-astra"));
        assert_eq!(
            codex_transcript_tip(
                &[
                    turn_context(),
                    at("event_msg", serde_json::json!({ "type": "task_complete" }))
                ]
                .join("\n")
            )
            .model
            .as_deref(),
            Some("gpt-6-astra")
        );
        // Failing example: nothing in the tail names a model.
        assert_eq!(
            codex_transcript_tip(&at("event_msg", serde_json::json!({ "type": "task_complete" }))).model,
            None
        );
    }
}
