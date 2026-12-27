//! The conversation for reading a quota: what to send and what to read. Pure.
//!
//! Talking to the outside belongs to `io`; how to read the OAuth usage response and how to speak the app-server's JSON-RPC live here, once. The display shape and the
//! lifetime of the cache stay with the caller.

use serde_json::{Map, Value, json};

/// The limits themselves, out of an `oauth/usage` response. The observed response nests them under `rate_limits`, but the CLI's statusline input has them at the
/// top level, so both shapes are read. An empty object when `body` is not an object.
pub fn claude_rate_limits_of(body: &Value) -> Map<String, Value> {
    match body.as_object() {
        Some(record) => record
            .get("rate_limits")
            .and_then(Value::as_object)
            .unwrap_or(record)
            .clone(),
        None => Map::new(),
    }
}

/// One line of the app-server's stdout as a JSON object. None for a line that is not JSON: the app-server mixes plain diagnostic text in with its messages.
pub fn parse_json_line(line: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(line.trim()).ok()? {
        Value::Object(record) => Some(record),
        _ => None,
    }
}

/// The first line sent to the app-server (without the newline). The name and the title both identify the caller, so they come from the caller.
pub fn codex_initialize_line(client_name: &str) -> String {
    json!({
        "id": 1,
        "method": "initialize",
        "params": { "clientInfo": { "name": client_name, "title": client_name, "version": "0.1.0" } },
    })
    .to_string()
}

/// What to do about one message from the app-server.
#[derive(Debug, PartialEq)]
pub enum CodexStep {
    /// The response to `initialize`: send these lines (`initialized`, then the request for the limits).
    Send(Vec<String>),
    Done(Map<String, Value>),
    /// The answer had no `rateLimits`.
    NoRateLimits,
}

/// The step for `message`. None means keep waiting: the message was not one of ours.
pub fn codex_rate_limits_step(message: &Map<String, Value>) -> Option<CodexStep> {
    match message.get("id").and_then(Value::as_i64) {
        Some(1) => Some(CodexStep::Send(vec![
            json!({ "method": "initialized" }).to_string(),
            json!({ "id": 2, "method": "account/rateLimits/read", "params": {} }).to_string(),
        ])),
        Some(2) => {
            let rate_limits = message
                .get("result")
                .and_then(Value::as_object)
                .and_then(|result| result.get("rateLimits"))
                .and_then(Value::as_object);
            Some(match rate_limits {
                Some(rate_limits) => CodexStep::Done(rate_limits.clone()),
                None => CodexStep::NoRateLimits,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> Map<String, Value> {
        parse_json_line(text).unwrap()
    }

    #[test]
    fn the_limits_are_read_nested_or_at_the_top_level() {
        let nested = json!({"rate_limits": {"five_hour": {"utilization": 1}}, "other": 2});
        let flat = json!({"five_hour": {"utilization": 1}});
        assert_eq!(claude_rate_limits_of(&nested)["five_hour"]["utilization"], 1);
        assert_eq!(claude_rate_limits_of(&flat)["five_hour"]["utilization"], 1);
        // Failing examples: not an object, and an object whose `rate_limits` is not one.
        assert!(claude_rate_limits_of(&json!([1])).is_empty());
        assert_eq!(claude_rate_limits_of(&json!({"rate_limits": 3}))["rate_limits"], 3);
    }

    #[test]
    fn lines_that_are_not_json_objects_are_skipped() {
        assert!(parse_json_line("{\"id\":1}").is_some());
        assert!(parse_json_line("  {\"id\":1}  ").is_some());
        for line in ["", "warning: something", "[1]", "3", "\"text\"", "null"] {
            assert_eq!(parse_json_line(line), None, "{line}");
        }
    }

    #[test]
    fn the_initialize_line_names_the_caller() {
        let parsed = message(&codex_initialize_line("probe"));
        assert_eq!(parsed["id"], 1);
        assert_eq!(parsed["method"], "initialize");
        assert_eq!(parsed["params"]["clientInfo"]["name"], "probe");
        assert_eq!(parsed["params"]["clientInfo"]["title"], "probe");
    }

    #[test]
    fn the_app_server_conversation_goes_initialize_then_the_limits() {
        let CodexStep::Send(lines) = codex_rate_limits_step(&message(r#"{"id":1,"result":{}}"#)).unwrap() else {
            panic!("the answer to initialize sends the next lines");
        };
        assert_eq!(lines.len(), 2);
        assert_eq!(message(&lines[0])["method"], "initialized");
        assert_eq!(message(&lines[1])["method"], "account/rateLimits/read");
        assert_eq!(message(&lines[1])["id"], 2);
        let done = codex_rate_limits_step(&message(
            r#"{"id":2,"result":{"rateLimits":{"planType":"plus","primary":{"usedPercent":3}}}}"#,
        ));
        assert!(matches!(done, Some(CodexStep::Done(limits)) if limits["planType"] == "plus"));
        // Failing examples: an answer with no rateLimits fails; a notification and another id are not ours and keep waiting.
        assert_eq!(
            codex_rate_limits_step(&message(r#"{"id":2,"result":{}}"#)),
            Some(CodexStep::NoRateLimits)
        );
        assert_eq!(
            codex_rate_limits_step(&message(r#"{"id":2,"error":{"message":"x"}}"#)),
            Some(CodexStep::NoRateLimits)
        );
        assert_eq!(codex_rate_limits_step(&message(r#"{"method":"thread/started"}"#)), None);
        assert_eq!(codex_rate_limits_step(&message(r#"{"id":7}"#)), None);
    }
}
