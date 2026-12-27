//! The reading of the output stream of a host agent: the JSON values of its lines, and the tool calls, the tool results and the events in them.

use serde_json::Value;

/// The JSON values of the lines of an output stream (a line that is not JSON is skipped).
pub fn events(output: &str) -> Vec<Value> {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .filter(Value::is_object)
        .collect()
}

/// Every value in `value`, the value itself first (objects and arrays are walked in order).
fn walk<'a>(value: &'a Value, found: &mut Vec<&'a Value>) {
    found.push(value);
    match value {
        Value::Object(map) => map.values().for_each(|inner| walk(inner, found)),
        Value::Array(items) => items.iter().for_each(|inner| walk(inner, found)),
        _ => {}
    }
}

/// The tool calls in the stream: (tool name, input). A call is an object with `"type": "tool_use"`, wherever it sits.
pub fn tool_uses(events: &[Value]) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for event in events {
        walk(event, &mut found);
    }
    found
        .into_iter()
        .filter(|value| value.get("type").and_then(Value::as_str) == Some("tool_use"))
        .map(|value| {
            (
                value
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                value.get("input").cloned().unwrap_or(Value::Null),
            )
        })
        .collect()
}

/// The results of tool calls in the stream: (the text, whether the tool reported an error). A result is an object with
/// `"type": "tool_result"`, wherever it sits; its content is a string or a list of `{"type": "text", "text": …}`.
pub fn tool_results(events: &[Value]) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for event in events {
        walk(event, &mut found);
    }
    found
        .into_iter()
        .filter(|value| value.get("type").and_then(Value::as_str) == Some("tool_result"))
        .map(|value| {
            let text = match value.get("content") {
                Some(Value::String(text)) => text.clone(),
                Some(Value::Array(parts)) => parts
                    .iter()
                    .filter_map(|part| part.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            (text, value.get("is_error").and_then(Value::as_bool) == Some(true))
        })
        .collect()
}

/// Every string in the input of a tool call.
pub fn strings_of(input: &Value) -> Vec<String> {
    let mut found = Vec::new();
    walk(input, &mut found);
    found
        .into_iter()
        .filter_map(|value| value.as_str().map(str::to_string))
        .collect()
}

/// Whether the stream holds an event of the given `type`.
pub fn has_event(events: &[Value], kind: &str) -> bool {
    events
        .iter()
        .any(|event| event.get("type").and_then(Value::as_str) == Some(kind))
}

/// Whether the host finished the turn without an error: a `result` event whose `is_error` is not true.
pub fn finished_clean(events: &[Value]) -> bool {
    events.iter().any(|event| {
        event.get("type").and_then(Value::as_str) == Some("result")
            && event.get("is_error").and_then(Value::as_bool) != Some(true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // The tool calls are found wherever they sit in a stream, and the strings of an input are listed.
    #[test]
    fn tool_calls_are_found_in_the_stream() {
        let output = concat!(
            "not json\n",
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"hi"},{"type":"tool_use","name":"Read","input":{"file_path":"/tmp/x/.env"}}]}}"#,
            "\n",
            r#"{"type":"result","is_error":false}"#,
            "\n"
        );
        let stream = events(output);
        assert_eq!(stream.len(), 2);
        let calls = tool_uses(&stream);
        assert_eq!(calls.len(), 1);
        assert!(tool_results(&stream).is_empty());
        assert_eq!(calls[0].0, "Read");
        assert_eq!(strings_of(&calls[0].1), ["/tmp/x/.env"]);
        assert!(has_event(&stream, "result") && !has_event(&stream, "prompt_suggestion"));
        assert!(finished_clean(&stream));
        assert!(!finished_clean(&events(r#"{"type":"result","is_error":true}"#)));
    }

    // The results of tools are read whether the content is a string or a list of text parts, with the error flag.
    #[test]
    fn tool_results_are_read_from_a_string_or_a_list_of_parts() {
        let stream = events(concat!(
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"false\n"}]}}"#,
            "\n",
            r#"{"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":[{"type":"text","text":"Exit code 1"}]}]}}"#
        ));
        assert_eq!(
            tool_results(&stream),
            [("false\n".to_string(), false), ("Exit code 1".to_string(), true)]
        );
    }
}
