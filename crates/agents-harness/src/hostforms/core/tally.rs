//! What one record (or the part of it that was read) is counted as, for each reader: how many of its lines say something a reader should take (`coarse`, by a rough rule that is not the reader's), how many the reader
//! took (`taken`), how many lines have what the reader needs missing (`missing`), and the kinds of lines the table does not know (`unknown`).
//!
//! The reader itself is handed in (`Taken`), so the table of cases can hand in an old reader and see a record in the new form counted as not taken. Only numbers and the names of kinds are kept: never the text of a line.

use std::collections::BTreeMap;

use serde_json::Value;

use super::table::Host;

/// How many things the real reader takes from a text (the part of a record, or a file).
pub type Taken<'a> = &'a dyn Fn(&str) -> usize;

/// The counts of one record for one reader.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub coarse: usize,
    pub taken: usize,
    pub missing: usize,
    /// The kinds of lines that the table does not know, with how many lines each has.
    pub unknown: BTreeMap<String, usize>,
    /// The version of the host that wrote the record, when a line says it.
    pub version: Option<String>,
}

fn lines(text: &str) -> impl Iterator<Item = Value> + '_ {
    text.lines().filter_map(|line| serde_json::from_str(line).ok())
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Whether the blocks of a `content` hold a text that is not blank.
fn has_text(content: Option<&Value>) -> bool {
    content
        .and_then(Value::as_array)
        .is_some_and(|blocks| blocks.iter().any(|block| !string(block, "text").trim().is_empty()))
}

/// Claude's records, for the speech reader: a line of `assistant` with a text, and a line of `user` with a typed text, are what the reader should take.
pub fn claude_speech(text: &str, taken: Taken) -> Tally {
    let mut tally = Tally {
        taken: taken(text),
        ..Tally::default()
    };
    for line in lines(text) {
        let kind = string(&line, "type");
        if !Host::Claude.knows(kind) {
            *tally.unknown.entry(kind.to_string()).or_default() += 1;
        }
        if tally.version.is_none() && !string(&line, "version").is_empty() {
            tally.version = Some(string(&line, "version").to_string());
        }
        if flag(&line, "isSidechain") || flag(&line, "isMeta") || flag(&line, "isCompactSummary") {
            continue;
        }
        let content = line.get("message").and_then(|message| message.get("content"));
        let says = match (kind, content) {
            ("assistant", content) => has_text(content),
            // A command typed with `!` and the output of one come as `user` lines, and are not speech.
            ("user", Some(Value::String(text))) => {
                !text.trim().is_empty()
                    && !["<bash-", "<command-", "<local-command"]
                        .iter()
                        .any(|tag| text.trim_start().starts_with(tag))
            }
            ("user", content) => has_text(content),
            _ => false,
        };
        tally.coarse += usize::from(says);
    }
    tally
}

/// Claude's records, for the token reader: a line of `assistant` with a `usage` is what the reader should take, and one whose `usage` lacks the input or the output is missing what it needs.
pub fn claude_tokens(text: &str, taken: Taken) -> Tally {
    let mut tally = Tally {
        taken: taken(text),
        ..Tally::default()
    };
    for line in lines(text) {
        let usage = line.get("message").and_then(|message| message.get("usage"));
        if string(&line, "type") != "assistant" || !usage.is_some_and(Value::is_object) {
            continue;
        }
        tally.coarse += 1;
        let number = |key: &str| usage.and_then(|usage| usage.get(key)).is_some_and(Value::is_u64);
        tally.missing += usize::from(!(number("input_tokens") && number("output_tokens")));
    }
    tally
}

/// Claude's file of a session in the registry (`~/.claude/sessions/<pid>.json`): a JSON object is what the reader should take, and one without a `pid` or a `sessionId` is missing what it needs.
pub fn claude_ledger(text: &str, taken: Taken) -> Tally {
    let mut tally = Tally {
        taken: taken(text),
        ..Tally::default()
    };
    if let Ok(value) = serde_json::from_str::<Value>(text)
        && value.is_object()
    {
        tally.coarse = 1;
        tally.missing = usize::from(value.get("pid").is_none() || value.get("sessionId").is_none());
        tally.version = value.get("version").and_then(Value::as_str).map(str::to_string);
    }
    tally
}

/// The kind of a line of a rollout of Codex: `type`, `type/payload.type`, or, for an `item_completed`, `type/payload.type/item.type`.
fn codex_kind(line: &Value) -> String {
    let mut kind = string(line, "type").to_string();
    let payload = line.get("payload").filter(|payload| payload.is_object());
    if let Some(sub) = payload
        .map(|payload| string(payload, "type"))
        .filter(|sub| !sub.is_empty())
    {
        kind = format!("{kind}/{sub}");
        if sub == "item_completed"
            && let Some(item) = payload.and_then(|payload| payload.get("item"))
        {
            kind = format!("{kind}/{}", string(item, "type"));
        }
    }
    kind
}

/// Codex's rollouts, for the speech reader: a message of the agent as a `response_item` is what the reader should take. (A message of the person as a `response_item` is left out: it carries the context the host added, and a
/// session that has not had a turn yet has one.)
pub fn codex_speech(text: &str, taken: Taken) -> Tally {
    let mut tally = Tally {
        taken: taken(text),
        ..Tally::default()
    };
    for line in lines(text) {
        let kind = codex_kind(&line);
        if !Host::Codex.knows(&kind) {
            *tally.unknown.entry(kind.clone()).or_default() += 1;
        }
        let payload = line.get("payload").unwrap_or(&Value::Null);
        if kind == "session_meta" && tally.version.is_none() {
            tally.version = payload.get("cli_version").and_then(Value::as_str).map(str::to_string);
        }
        if kind == "response_item/message" && string(payload, "role") == "assistant" && has_text(payload.get("content"))
        {
            tally.coarse += 1;
        }
    }
    tally
}

/// Codex's rollouts, for the token reader: a `token_count` that has its `info` is what the reader should take, and one whose `info` has no `total_token_usage` is missing what it needs. (The first `token_count` of a session has
/// no `info`, and is not counted.)
pub fn codex_tokens(text: &str, taken: Taken) -> Tally {
    let mut tally = Tally {
        taken: taken(text),
        ..Tally::default()
    };
    for line in lines(text) {
        if codex_kind(&line) != "event_msg/token_count" {
            continue;
        }
        let Some(info) = line
            .get("payload")
            .and_then(|payload| payload.get("info"))
            .filter(|info| info.is_object())
        else {
            continue;
        };
        tally.coarse += 1;
        tally.missing += usize::from(!info.get("total_token_usage").is_some_and(Value::is_object));
    }
    tally
}

/// The events log of the watch, for the quota readings: a line of `quota` is what the reader should take, and one the reader could not take is missing what it needs.
pub fn quota(text: &str, taken: Taken) -> Tally {
    let mut tally = Tally {
        taken: taken(text),
        ..Tally::default()
    };
    tally.coarse = lines(text).filter(|line| string(line, "event") == "quota").count();
    tally.missing = tally.coarse.saturating_sub(tally.taken);
    tally
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(lines: &[Value]) -> String {
        lines.iter().map(|line| line.to_string() + "\n").collect()
    }

    fn none(_: &str) -> usize {
        0
    }

    #[test]
    fn claude_speech_counts_what_a_reader_should_take_and_names_the_kinds_the_table_does_not_know() {
        let record = text(&[
            json!({"type":"user","version":"2.1.400","message":{"content":"打つ"}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"返す"}]}}),
            json!({"type":"brand-new","x":1}),
            json!({"type":"attachment"}),
        ]);
        let tally = claude_speech(&record, &|_| 2);
        assert_eq!((tally.coarse, tally.taken, tally.missing), (2, 2, 0));
        assert_eq!(
            tally.unknown.iter().collect::<Vec<_>>(),
            [(&"brand-new".to_string(), &1)]
        );
        assert_eq!(tally.version.as_deref(), Some("2.1.400"));
        // Failing: the reader took nothing from a record that has speech.
        assert_eq!(claude_speech(&record, &none).taken, 0);
    }

    #[test]
    fn claude_speech_does_not_count_what_is_not_speech() {
        let record = text(&[
            json!({"type":"user","message":{"content":"<bash-stdout>x</bash-stdout>"}}),
            json!({"type":"user","message":{"content":"<command-name>/clear</command-name>"}}),
            json!({"type":"user","isMeta":true,"message":{"content":"文脈"}}),
            json!({"type":"user","isSidechain":true,"message":{"content":"subagent"}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","content":"出力"}]}}),
            json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash"}]}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"  "}]}}),
        ]);
        assert_eq!(claude_speech(&record, &none).coarse, 0);
    }

    #[test]
    fn claude_tokens_counts_the_replies_with_a_usage_and_the_ones_whose_usage_lacks_a_number() {
        let record = text(&[
            json!({"type":"assistant","message":{"usage":{"input_tokens":1,"output_tokens":2}}}),
            json!({"type":"assistant","message":{"usage":{"input_tokens":1}}}),
            json!({"type":"assistant","message":{"content":[]}}),
            json!({"type":"user","message":{"usage":{}}}),
        ]);
        let tally = claude_tokens(&record, &|_| 1);
        assert_eq!((tally.coarse, tally.taken, tally.missing), (2, 1, 1));
    }

    #[test]
    fn a_file_of_the_registry_is_an_object_and_one_without_its_ids_lacks_what_the_reader_needs() {
        let fine = claude_ledger(r#"{"pid":1,"sessionId":"s","version":"2.1.322"}"#, &|_| 1);
        assert_eq!((fine.coarse, fine.taken, fine.missing), (1, 1, 0));
        assert_eq!(fine.version.as_deref(), Some("2.1.322"));
        let lacking = claude_ledger(r#"{"pid":1,"status":"idle"}"#, &none);
        assert_eq!((lacking.coarse, lacking.taken, lacking.missing), (1, 0, 1));
        // Not an object, not JSON: nothing the reader should take.
        for text in ["[]", "not json", ""] {
            assert_eq!(claude_ledger(text, &none).coarse, 0, "{text}");
        }
    }

    #[test]
    fn codex_speech_counts_the_agents_message_as_a_response_item_and_names_a_new_kind_by_its_path() {
        let record = text(&[
            json!({"type":"session_meta","payload":{"cli_version":"0.170.0"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"返す"}]}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"文脈"}]}}),
            json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"BrandNew"}}}),
            json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage"}}}),
        ]);
        let tally = codex_speech(&record, &none);
        assert_eq!((tally.coarse, tally.taken), (1, 0));
        assert_eq!(
            tally.unknown.keys().collect::<Vec<_>>(),
            ["event_msg/item_completed/BrandNew"]
        );
        assert_eq!(tally.version.as_deref(), Some("0.170.0"));
    }

    #[test]
    fn codex_tokens_leaves_out_the_token_count_with_no_info_and_names_one_whose_info_lacks_the_total() {
        let record = text(&[
            json!({"type":"event_msg","payload":{"type":"token_count","info":null}}),
            json!({"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{}}}}),
            json!({"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{}}}}),
        ]);
        let tally = codex_tokens(&record, &|_| 1);
        assert_eq!((tally.coarse, tally.taken, tally.missing), (2, 1, 1));
    }

    #[test]
    fn a_quota_line_the_reader_could_not_take_lacks_what_it_needs() {
        let log = text(&[
            json!({"event":"quota","window":"5h","used_percent":3}),
            json!({"event":"quota","window":"5h"}),
            json!({"event":"alive"}),
        ]);
        let tally = quota(&log, &|_| 1);
        assert_eq!((tally.coarse, tally.taken, tally.missing), (2, 1, 1));
        assert_eq!(quota(&log, &|_| 2).missing, 0);
    }
}
