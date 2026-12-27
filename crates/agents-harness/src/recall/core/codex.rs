//! The items a line of a Codex record (a `rollout` file) gives (→ docs/decisions/recall.md#保管するのは発言とコマンドだけで道具の出力と考えの過程は保管しない). Claude's are in `extract`.

use serde_json::Value;

use super::extract::{questions_text, text_of};
use super::item::{Item, Who};
use crate::sha256;

/// A key for a line that has no id of its own: the time and the kind and the text, hashed.
fn hashed(time: &str, kind: &str, text: &str) -> String {
    let digest = sha256::hex(format!("{time}\n{kind}\n{text}").as_bytes());
    digest[..16].to_string()
}

/// The paths a patch names (`*** Add File: path`, `*** Update File: path`, `*** Delete File: path`).
fn patch_paths(patch: &str) -> Vec<&str> {
    patch
        .lines()
        .filter_map(|line| {
            ["*** Add File: ", "*** Update File: ", "*** Delete File: "]
                .iter()
                .find_map(|head| line.strip_prefix(head))
        })
        .collect()
}

/// The text of the `content` blocks of an item (`[{"text": …}]`), one after another.
fn content_text(item: &Value) -> String {
    item.get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The script of the argv a Codex ran through a shell (`["bash", "-lc", "<script>"]`); any other argv as its words with spaces.
fn argv_text(command: &Value) -> String {
    let words: Vec<&str> = command
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    match words.as_slice() {
        [_, flag, script] if flag.starts_with('-') && flag.ends_with('c') => (*script).to_string(),
        _ => words.join(" "),
    }
}

/// The items of one line of a Codex record (a `rollout` file).
pub fn codex(line: &str) -> Vec<Item> {
    if !(line.contains("\"type\":\"event_msg\"") || line.contains("\"type\":\"response_item\"")) {
        return Vec::new();
    }
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let time = text_of(&value, "timestamp");
    let Some(payload) = value.get("payload") else {
        return Vec::new();
    };
    let one = |who: Who, kind: &str, text: &str, origin: Option<&str>| {
        if text.trim().is_empty() {
            return Vec::new();
        }
        vec![Item::new(
            time,
            who,
            text,
            hashed(time, kind, text),
            origin.map(str::to_string),
        )]
    };
    match (text_of(&value, "type"), text_of(payload, "type")) {
        ("event_msg", "user_message") => one(Who::User, "user", text_of(payload, "message"), None),
        ("event_msg", "agent_message") => one(Who::Agent, "agent", text_of(payload, "message"), None),
        // The form of a Codex that writes what happened as `item_completed` (codex-cli 0.167.1: a record has this form or the one above, never both): a message of the person and of the agent, a command it ran through
        // a shell, and the files of a change. `Reasoning`, `Plan`, `Extension`, `McpToolCall` and `ContextCompaction` are not kept.
        ("event_msg", "item_completed") => {
            let item = payload.get("item").unwrap_or(&Value::Null);
            match text_of(item, "type") {
                "UserMessage" => one(Who::User, "user", &content_text(item), None),
                "AgentMessage" => one(Who::Agent, "agent", &content_text(item), None),
                "CommandExecution" => one(
                    Who::Command,
                    "run",
                    &argv_text(item.get("command").unwrap_or(&Value::Null)),
                    None,
                ),
                "FileChange" => {
                    let paths: Vec<&str> = item
                        .get("changes")
                        .and_then(Value::as_object)
                        .map_or_default(|changes| changes.keys().map(String::as_str).collect());
                    if paths.is_empty() {
                        Vec::new()
                    } else {
                        one(Who::Command, "patch", &format!("apply_patch {}", paths.join(" ")), None)
                    }
                }
                _ => Vec::new(),
            }
        }
        ("response_item", "function_call") => {
            let arguments: Value = serde_json::from_str(text_of(payload, "arguments")).unwrap_or(Value::Null);
            match text_of(payload, "name") {
                "exec_command" => one(Who::Command, "cmd", text_of(&arguments, "cmd"), None),
                "request_user_input" => one(Who::Agent, "ask", &questions_text(&arguments), Some("ask")),
                _ => Vec::new(),
            }
        }
        ("response_item", "function_call_output") => codex_answers(time, text_of(payload, "output")),
        ("response_item", "custom_tool_call") => match text_of(payload, "name") {
            "exec" => one(Who::Command, "exec", text_of(payload, "input"), None),
            "apply_patch" => {
                let paths = patch_paths(text_of(payload, "input"));
                one(Who::Command, "patch", &format!("apply_patch {}", paths.join(" ")), None)
            }
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The answers a person gave to a question tool of Codex: the output is a JSON text of the form `{"answers": {<id>: {"answers": [<text>…]}}}`, and nothing else has that form.
fn codex_answers(time: &str, output: &str) -> Vec<Item> {
    let Ok(value) = serde_json::from_str::<Value>(output) else {
        return Vec::new();
    };
    let Some(answers) = value.get("answers").and_then(Value::as_object) else {
        return Vec::new();
    };
    if value.as_object().is_some_and(|object| object.len() != 1) {
        return Vec::new();
    }
    let mut items = Vec::new();
    for (id, answer) in answers {
        for text in answer.get("answers").and_then(Value::as_array).into_iter().flatten() {
            if let Some(text) = text.as_str().filter(|text| !text.trim().is_empty()) {
                items.push(Item::new(
                    time,
                    Who::User,
                    text,
                    hashed(time, &format!("answer:{id}"), text),
                    Some("answer".into()),
                ));
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall::core::extract::version;
    use crate::watch::core::sessions::codex::rollout::parse_codex_session_meta;
    use serde_json::json;

    fn who_and_text(items: &[Item]) -> Vec<(Who, &str)> {
        items.iter().map(|item| (item.who, item.text.as_str())).collect()
    }

    fn rollout(kind: &str, payload: Value) -> String {
        json!({"timestamp":"2026-11-11T00:00:02Z","type":kind,"payload":payload}).to_string()
    }

    #[test]
    fn codex_gives_the_speech_and_the_commands_and_the_paths_of_a_patch_and_not_the_rest() {
        let rows = [
            (
                rollout("event_msg", json!({"type":"user_message","message":"打つ"})),
                vec![(Who::User, "打つ")],
            ),
            (
                rollout("event_msg", json!({"type":"agent_message","message":"返す"})),
                vec![(Who::Agent, "返す")],
            ),
            (
                rollout(
                    "response_item",
                    json!({"type":"function_call","name":"exec_command","arguments":"{\"cmd\":\"ls\"}"}),
                ),
                vec![(Who::Command, "ls")],
            ),
            (
                rollout(
                    "response_item",
                    json!({"type":"custom_tool_call","name":"apply_patch","input":"*** Begin Patch\n*** Update File: a.rs\n@@\n-x\n+y\n*** Add File: b.rs\n+z\n*** End Patch"}),
                ),
                vec![(Who::Command, "apply_patch a.rs b.rs")],
            ),
        ];
        for (line, want) in rows {
            assert_eq!(who_and_text(&codex(&line)), want, "{line}");
        }
        // Failing: reasoning, the output of a call, the context the host added as a message, and token counts.
        for line in [
            rollout("response_item", json!({"type":"reasoning","summary":[]})),
            rollout(
                "response_item",
                json!({"type":"function_call_output","call_id":"c","output":"text"}),
            ),
            rollout(
                "response_item",
                json!({"type":"message","role":"developer","content":[{"type":"input_text","text":"ctx"}]}),
            ),
            rollout("event_msg", json!({"type":"token_count"})),
            rollout(
                "response_item",
                json!({"type":"function_call","name":"wait","arguments":"{}"}),
            ),
        ] {
            assert!(codex(&line).is_empty(), "{line}");
        }
    }

    fn completed(item: Value) -> String {
        rollout("event_msg", json!({"type":"item_completed","item":item}))
    }

    #[test]
    fn codex_gives_the_speech_the_commands_and_the_files_of_the_item_completed_form_and_not_the_rest() {
        let rows = [
            (
                completed(
                    json!({"type":"UserMessage","id":"i1","content":[{"type":"text","text":"打つ","text_elements":[]}]}),
                ),
                vec![(Who::User, "打つ")],
            ),
            (
                completed(
                    json!({"type":"UserMessage","id":"i1","content":[{"type":"text","text":"一"},{"type":"text","text":"二"}]}),
                ),
                vec![(Who::User, "一\n二")],
            ),
            (
                completed(
                    json!({"type":"AgentMessage","id":"i2","phase":"final_answer","content":[{"type":"output_text","text":"返す"}]}),
                ),
                vec![(Who::Agent, "返す")],
            ),
            (
                completed(
                    json!({"type":"CommandExecution","id":"i3","command":["bash","-lc","ls -l"],"stdout":"OUT","aggregated_output":"OUT"}),
                ),
                vec![(Who::Command, "ls -l")],
            ),
            (
                completed(json!({"type":"CommandExecution","id":"i3","command":["git","status"]})),
                vec![(Who::Command, "git status")],
            ),
            (
                completed(
                    json!({"type":"FileChange","id":"i4","changes":{"/w/b.rs":{"type":"add","unified_diff":"+z"},"/w/a.rs":{"type":"update"}}}),
                ),
                vec![(Who::Command, "apply_patch /w/a.rs /w/b.rs")],
            ),
        ];
        for (line, want) in rows {
            assert_eq!(who_and_text(&codex(&line)), want, "{line}");
        }
        // Failing: reasoning, a plan, an extension's and a tool's call, a compaction, an empty message, a change with no files, and a kind of item that is not known.
        for item in [
            json!({"type":"Reasoning","raw_content":[],"summary_text":["x"]}),
            json!({"type":"Plan","text":"p"}),
            json!({"type":"Extension"}),
            json!({"type":"McpToolCall"}),
            json!({"type":"ContextCompaction"}),
            json!({"type":"UserMessage","content":[{"type":"text","text":"  "}]}),
            json!({"type":"AgentMessage","content":[]}),
            json!({"type":"FileChange","changes":{}}),
            json!({"type":"Unknown","content":[{"text":"x"}]}),
        ] {
            let line = completed(item);
            assert!(codex(&line).is_empty(), "{line}");
        }
        // The `message` of a `response_item` has the same words (and the context the host added): it is not read in this form.
        let message = rollout(
            "response_item",
            json!({"type":"message","role":"user","content":[{"type":"input_text","text":"打つ"}]}),
        );
        assert!(codex(&message).is_empty());
    }

    #[test]
    fn the_extraction_is_of_a_version_per_agent_and_the_codex_one_is_newer_than_the_first() {
        assert_eq!(version(true), 1);
        assert!(version(false) > 1);
    }

    #[test]
    fn codex_keeps_the_answer_to_a_question_tool_by_the_shape_of_the_output() {
        let answer = rollout(
            "response_item",
            json!({"type":"function_call_output","call_id":"c","output":"{\"answers\":{\"q1\":{\"answers\":[\"はい\"]}}}"}),
        );
        assert_eq!(who_and_text(&codex(&answer)), [(Who::User, "はい")]);
        // Failing: an output with other keys beside `answers` is a tool's.
        let other = rollout(
            "response_item",
            json!({"type":"function_call_output","call_id":"c","output":"{\"answers\":{},\"other\":1}"}),
        );
        assert!(codex(&other).is_empty());
        let ask = rollout(
            "response_item",
            json!({"type":"function_call","name":"request_user_input","arguments":"{\"questions\":[{\"question\":\"どれ\",\"options\":[{\"label\":\"X\"}]}]}"}),
        );
        assert_eq!(who_and_text(&codex(&ask)), [(Who::Agent, "どれ [X]")]);
    }

    #[test]
    fn the_same_codex_line_gives_the_same_key_and_another_text_another() {
        let line = rollout("event_msg", json!({"type":"user_message","message":"a"}));
        let other = rollout("event_msg", json!({"type":"user_message","message":"b"}));
        assert_eq!(codex(&line)[0].key, codex(&line)[0].key);
        assert_ne!(codex(&line)[0].key, codex(&other)[0].key);
    }

    #[test]
    fn a_codex_subagent_and_a_fork_are_told_from_the_first_line() {
        let plain = json!({"timestamp":"t","type":"session_meta","payload":{"id":"x"}}).to_string();
        let sub =
            json!({"timestamp":"t","type":"session_meta","payload":{"id":"x","parent_thread_id":"p"}}).to_string();
        let guardian = json!({"timestamp":"t","type":"session_meta","payload":{"id":"x","source":{"subagent":{"other":"guardian"}}}}).to_string();
        let fork = json!({"timestamp":"t","type":"session_meta","payload":{"id":"x","forked_from_id":"f"}}).to_string();
        // The first line is read by the one reader of `watch` (`parse_codex_session_meta`), which `recall` shares.
        let codex_meta = |line: &str| parse_codex_session_meta(line).map(|meta| (meta.subagent, meta.forked_from_id));
        assert_eq!(codex_meta(&plain), Some((false, None)));
        assert_eq!(codex_meta(&sub), Some((true, None)));
        assert_eq!(codex_meta(&guardian), Some((true, None)));
        assert_eq!(codex_meta(&fork), Some((false, Some("f".to_string()))));
        assert_eq!(codex_meta(&rollout("event_msg", json!({}))), None);
    }
}
