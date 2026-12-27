//! The items a line of the host's record gives, for Claude (Codex's are in `codex`) (→ docs/decisions/recall.md#保管するのは発言とコマンドだけで道具の出力と考えの過程は保管しない).
//!
//! Kept: what a person typed, what arrived as a person's turn without being typed (`notice`), what the agent said, the commands it typed (a Bash command, the path of an edit, a message to another session), and a person's
//! answer to a question the agent asked with a tool. Not kept: the output of tools, the agent's thinking, the summary a compaction writes, the context a hook added, the lines of a subagent, and the lines that are only state.

use serde_json::Value;

use super::item::{Item, Who};

/// The tools whose call is kept as a command, for Claude: the path of an edit is kept, not the text written.
const CLAUDE_EDITS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

/// The words the host gives for a line it made itself, not a person: `origin.kind` and `turnOrigin`.
const AUTOMATIC: [&str; 6] = [
    "task-notification",
    "task_notification",
    "peer",
    "scheduled",
    "scheduled_task",
    "system",
];

pub(super) fn text_of<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or("")
}

/// The question texts of a question tool's input (`questions[].question`, with the labels of the options), as one text.
pub(super) fn questions_text(input: &Value) -> String {
    let mut lines = Vec::new();
    for question in input.get("questions").and_then(Value::as_array).into_iter().flatten() {
        let ask = text_of(question, "question");
        if ask.is_empty() {
            continue;
        }
        let labels: Vec<&str> = question
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|option| option.get("label").and_then(Value::as_str))
            .collect();
        lines.push(if labels.is_empty() {
            ask.to_string()
        } else {
            format!("{ask} [{}]", labels.join(" | "))
        });
    }
    lines.join("\n")
}

/// The id of a Claude line plus a position, for lines that give more than one item.
fn nth_key(base: &str, at: usize) -> String {
    format!("{base}#{at}")
}

/// The items of one line of a Claude record. The cheap test first: the lines of the host's state, requests and attachments are most of the file and are never parsed.
pub fn claude(line: &str) -> Vec<Item> {
    if !(line.contains("\"type\":\"user\"") || line.contains("\"type\":\"assistant\"")) {
        return Vec::new();
    }
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let flag = |name: &str| value.get(name).and_then(Value::as_bool).unwrap_or(false);
    if flag("isSidechain") {
        return Vec::new();
    }
    let (time, key) = (text_of(&value, "timestamp"), text_of(&value, "uuid"));
    if key.is_empty() {
        return Vec::new();
    }
    let content = value.get("message").and_then(|message| message.get("content"));
    match text_of(&value, "type") {
        "user" if !(flag("isMeta") || flag("isCompactSummary")) => claude_user(&value, content, time, key),
        "assistant" => claude_assistant(content, time, key),
        _ => Vec::new(),
    }
}

/// The tags with which the host writes the output of a command a person typed (`!` in the input, or a built-in command): the output is a tool's output and is not kept.
const OUTPUT_TAGS: [&str; 5] = [
    "<bash-stdout>",
    "<bash-stderr>",
    "<local-command-stdout>",
    "<local-command-stderr>",
    "<local-command-caveat>",
];

/// What is between `<tag>` and `</tag>` in a text, if the tag is there.
fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let rest = &text[text.find(&format!("<{tag}>"))? + tag.len() + 2..];
    Some(&rest[..rest.find(&format!("</{tag}>"))?])
}

/// What a text of a user line is: a person's words (`None`: as the line says), a command the person typed (`!` gives `<bash-input>`, a built-in command gives `<command-name>` and `<command-args>`),
/// or the output of such a command (dropped). Only a text that begins with the tag counts, so a sentence that mentions a tag stays a person's words.
enum Typed {
    Words,
    Command(String),
    Output,
}

fn typed(text: &str) -> Typed {
    let head = text.trim_start();
    if OUTPUT_TAGS.iter().any(|tag| head.starts_with(tag)) {
        return Typed::Output;
    }
    if head.starts_with("<bash-input>") {
        return between(head, "bash-input").map_or(Typed::Output, |input| Typed::Command(input.trim().to_string()));
    }
    if head.starts_with("<command-name>") {
        let name = between(head, "command-name").unwrap_or("").trim();
        let args = between(head, "command-args").unwrap_or("").trim();
        return Typed::Command(format!("{name} {args}").trim().to_string());
    }
    Typed::Words
}

/// The item of one text of a user line: the words as they are, the command a person typed as a `command`, and nothing for the output of that command.
fn spoken(time: &str, who: Who, text: &str, key: String, origin: Option<String>) -> Option<Item> {
    match typed(text) {
        Typed::Words => Some(Item::new(time, who, text, key, origin)),
        Typed::Command(command) if !command.is_empty() => Some(Item::new(time, Who::Command, &command, key, origin)),
        Typed::Command(_) | Typed::Output => None,
    }
}

fn claude_user(line: &Value, content: Option<&Value>, time: &str, key: &str) -> Vec<Item> {
    let origin = line
        .get("origin")
        .and_then(|origin| origin.get("kind"))
        .and_then(Value::as_str)
        .or_else(|| line.get("turnOrigin").and_then(Value::as_str));
    let automatic = origin.is_some_and(|word| AUTOMATIC.contains(&word)) || text_of(line, "promptSource") == "system";
    let who = if automatic { Who::Notice } else { Who::User };
    let origin = origin.map(str::to_string);
    let mut items = Vec::new();
    match content {
        Some(Value::String(text)) if !text.is_empty() => {
            items.extend(spoken(time, who, text, key.to_string(), origin));
        }
        Some(Value::Array(blocks)) => {
            for (at, block) in blocks.iter().enumerate() {
                if text_of(block, "type") == "text" && !text_of(block, "text").is_empty() {
                    items.extend(spoken(
                        time,
                        who,
                        text_of(block, "text"),
                        nth_key(key, at),
                        origin.clone(),
                    ));
                }
            }
            // The answer to a question tool arrives as a tool result, but it is what a person said: the line's own result says so (`answers` and `questions`).
            if blocks.iter().any(|block| text_of(block, "type") == "tool_result")
                && let Some(result) = line.get("toolUseResult")
                && let (Some(answers), Some(_)) = (
                    result.get("answers").and_then(Value::as_object),
                    result.get("questions"),
                )
            {
                for (at, (question, answer)) in answers.iter().enumerate() {
                    let mut said = answer.as_str().unwrap_or("").to_string();
                    let note = result
                        .get("annotations")
                        .and_then(|notes| notes.get(question))
                        .map_or("", |note| text_of(note, "notes"));
                    if !note.is_empty() {
                        said = format!("{said}\n{note}");
                    }
                    if !said.is_empty() {
                        items.push(Item::new(
                            time,
                            Who::User,
                            &said,
                            nth_key(key, 1000 + at),
                            Some("answer".into()),
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    items
}

fn claude_assistant(content: Option<&Value>, time: &str, key: &str) -> Vec<Item> {
    let mut items = Vec::new();
    match content {
        Some(Value::String(text)) if !text.is_empty() => {
            items.push(Item::new(time, Who::Agent, text, key.to_string(), None));
        }
        Some(Value::Array(blocks)) => {
            for (at, block) in blocks.iter().enumerate() {
                let key = nth_key(key, at);
                let input = block.get("input").unwrap_or(&Value::Null);
                let kept = match text_of(block, "type") {
                    "text" => Some((Who::Agent, text_of(block, "text").to_string())),
                    "tool_use" => match text_of(block, "name") {
                        "Bash" => Some((Who::Command, text_of(input, "command").to_string())),
                        "SendMessage" => Some((
                            Who::Command,
                            format!("SendMessage to={}: {}", text_of(input, "to"), text_of(input, "message")),
                        )),
                        "AskUserQuestion" => Some((Who::Agent, questions_text(input))),
                        name if CLAUDE_EDITS.contains(&name) => {
                            let path = [text_of(input, "file_path"), text_of(input, "notebook_path")]
                                .into_iter()
                                .find(|path| !path.is_empty())
                                .unwrap_or("");
                            Some((Who::Command, format!("{name} {path}")))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                if let Some((who, text)) = kept.filter(|(_, text)| !text.trim().is_empty()) {
                    items.push(Item::new(time, who, &text, key, None));
                }
            }
        }
        _ => {}
    }
    items
}

/// The version of the extraction of an agent's record. A mark carries the version that read the record up to it, and a record read by an older version is read again from the top (`plan::start`), so what a newer
/// version takes that an older did not is kept for the sessions that were kept before. Claude: 1. Codex: 2 (the form `event_msg` `item_completed` is read since this version).
pub fn version(is_claude: bool) -> u32 {
    if is_claude { 1 } else { 2 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn who_and_text(items: &[Item]) -> Vec<(Who, &str)> {
        items.iter().map(|item| (item.who, item.text.as_str())).collect()
    }

    fn user(content: Value, extra: Value) -> String {
        let mut line = json!({"type":"user","uuid":"u1","timestamp":"2026-11-11T00:00:00Z","isSidechain":false,"message":{"role":"user","content":content}});
        for (name, value) in extra.as_object().unwrap() {
            line[name] = value.clone();
        }
        line.to_string()
    }

    fn assistant(blocks: Value) -> String {
        json!({"type":"assistant","uuid":"a1","timestamp":"2026-11-11T00:00:01Z","message":{"role":"assistant","content":blocks}}).to_string()
    }

    #[test]
    fn claude_gives_what_a_person_and_the_agent_said_and_the_commands_and_not_the_rest() {
        let typed = claude(&user(json!("調べて"), json!({"origin":{"kind":"human"}})));
        assert_eq!(who_and_text(&typed), [(Who::User, "調べて")]);
        let said = claude(&assistant(json!([
            {"type":"thinking","thinking":"hidden"},
            {"type":"text","text":"見つけた"},
            {"type":"tool_use","name":"Bash","input":{"command":"ls -l"}},
            {"type":"tool_use","name":"Edit","input":{"file_path":"/w/a.rs","old_string":"x","new_string":"y"}},
            {"type":"tool_use","name":"Read","input":{"file_path":"/w/b.rs"}},
        ])));
        assert_eq!(
            who_and_text(&said),
            [
                (Who::Agent, "見つけた"),
                (Who::Command, "ls -l"),
                (Who::Command, "Edit /w/a.rs")
            ]
        );
        // The keys differ for the items of one line.
        assert_eq!(
            said.iter().map(|item| item.key.as_str()).collect::<Vec<_>>(),
            ["a1#1", "a1#2", "a1#3"]
        );
        // Failing: the output of a tool, a subagent's line, a line the host made, a compaction's summary, and a line that is only state.
        let result = json!([{"type":"tool_result","tool_use_id":"t","content":"output"}]);
        for line in [
            user(result, json!({})),
            user(json!("x"), json!({"isSidechain":true})),
            user(json!("x"), json!({"isMeta":true})),
            user(json!("x"), json!({"isCompactSummary":true})),
            r#"{"type":"last-prompt","uuid":"z"}"#.to_string(),
            "not json".to_string(),
        ] {
            assert!(claude(&line).is_empty(), "{line}");
        }
    }

    #[test]
    fn claude_keeps_the_command_a_person_typed_and_not_its_output() {
        // Kept: the command typed with `!`, a built-in command's name and arguments, and a sentence that only mentions a tag.
        for (text, who, said) in [
            ("<bash-input>cat .env</bash-input>", Who::Command, "cat .env"),
            (
                "<command-name>/compact</command-name>\n<command-message>compact</command-message>\n<command-args>keep notes</command-args>",
                Who::Command,
                "/compact keep notes",
            ),
            (
                "<command-name>/clear</command-name>\n<command-args></command-args>",
                Who::Command,
                "/clear",
            ),
            (
                "the <bash-stdout> tag is in the record",
                Who::User,
                "the <bash-stdout> tag is in the record",
            ),
        ] {
            let items = claude(&user(json!(text), json!({})));
            assert_eq!(who_and_text(&items), [(who, said)], "{text}");
        }
        // Not kept: the output of the command, as a string and as a text block.
        for text in [
            "<bash-stdout>SECRET=abc</bash-stdout><bash-stderr></bash-stderr>",
            "<bash-stderr>denied</bash-stderr>",
            "<local-command-stdout>Compacted</local-command-stdout>",
            "<local-command-stderr>error</local-command-stderr>",
            "<local-command-caveat>Caveat: the messages below</local-command-caveat>",
            "  \n<bash-stdout>indented</bash-stdout>",
            "<bash-input>unterminated",
        ] {
            assert!(claude(&user(json!(text), json!({}))).is_empty(), "{text}");
            assert!(
                claude(&user(json!([{"type":"text","text":text}]), json!({}))).is_empty(),
                "{text}"
            );
        }
    }

    #[test]
    fn claude_tells_what_arrived_as_a_turn_without_being_typed() {
        let notice = claude(&user(
            json!("<task-notification>done</task-notification>"),
            json!({"origin":{"kind":"task-notification"},"promptSource":"system"}),
        ));
        assert_eq!(
            (notice[0].who, notice[0].origin.as_deref()),
            (Who::Notice, Some("task-notification"))
        );
        let peer = claude(&user(json!("hi"), json!({"turnOrigin":"peer"})));
        assert_eq!(peer[0].who, Who::Notice);
        // Passing: a line with no origin word is a person's.
        assert_eq!(claude(&user(json!("hi"), json!({})))[0].who, Who::User);
    }

    #[test]
    fn claude_keeps_the_answer_to_a_question_tool_as_what_the_person_said() {
        let result = json!([{"type":"tool_result","tool_use_id":"t","content":"User has answered"}]);
        let line = user(
            result.clone(),
            json!({"toolUseResult":{"questions":[{"question":"どちら"}],"answers":{"どちら":"A"},"annotations":{"どちら":{"notes":"理由つき"}}}}),
        );
        assert_eq!(who_and_text(&claude(&line)), [(Who::User, "A\n理由つき")]);
        // Failing: a result that is not an answer (no `questions`) is the output of a tool.
        assert!(claude(&user(result, json!({"toolUseResult":{"answers":{"x":"y"}}}))).is_empty());
        // The question itself is what the agent said, with its options.
        let ask = claude(&assistant(
            json!([{"type":"tool_use","name":"AskUserQuestion","input":{"questions":[
            {"question":"どちら","options":[{"label":"A"},{"label":"B"}]}]}}]),
        ));
        assert_eq!(who_and_text(&ask), [(Who::Agent, "どちら [A | B]")]);
    }

    #[test]
    fn claude_keeps_a_message_to_another_session_as_a_command() {
        let sent = claude(&assistant(
            json!([{"type":"tool_use","name":"SendMessage","input":{"to":"w2","message":"始めて","summary":"s"}}]),
        ));
        assert_eq!(who_and_text(&sent), [(Who::Command, "SendMessage to=w2: 始めて")]);
    }
}
