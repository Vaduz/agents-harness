//! One line of the log (`messages.jsonl`): what happened to a message.
//!
//! Four events: `sent` (with the message), `notified` (the way it reached: `pane`, `rewake` or `hook`), `read`, and `failed` (a notice could not be typed, with the reason). The Schema file
//! `src/agents_harness/schema/record.schema.json` has one branch per event with the required keys listed in `required`, and a decision table holds it and this file together.

use serde_json::{Value, json};

use super::schema::{Message, SCHEMA_VERSION, Via};
#[cfg(test)]
use crate::msg;

/// The keys every line has. Only the decision tables read this and the check below: the log is written by `harness message` and read by no command, so the check is the tables' tool for holding a written line to the Schema file.
#[cfg(test)]
pub const RECORD_COMMON: &[&str] = &["schema", "event", "at"];

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Sent(Message),
    Notified { id: String, via: Via },
    Read { id: String },
    Failed { id: String, reason: String },
}

/// For each event, its name and the keys it has besides the common ones.
#[cfg(test)]
pub const RECORD_EVENTS: &[(&str, &[&str])] = &[
    ("sent", &["message"]),
    ("notified", &["id", "via"]),
    ("read", &["id"]),
    ("failed", &["id", "reason"]),
];

impl Event {
    /// The name of the event.
    pub fn name(&self) -> &'static str {
        match self {
            Event::Sent(_) => "sent",
            Event::Notified { .. } => "notified",
            Event::Read { .. } => "read",
            Event::Failed { .. } => "failed",
        }
    }

    /// The line, with the time `at` (the form of `iso::format`).
    pub fn to_json(&self, at: &str) -> Value {
        let mut line = json!({"schema": SCHEMA_VERSION, "event": self.name(), "at": at});
        let object = line.as_object_mut().expect("an object");
        match self {
            Event::Sent(message) => {
                object.insert("message".into(), message.to_json());
            }
            Event::Notified { id, via } => {
                object.insert("id".into(), json!(id));
                object.insert("via".into(), json!(via.as_str()));
            }
            Event::Read { id } => {
                object.insert("id".into(), json!(id));
            }
            Event::Failed { id, reason } => {
                object.insert("id".into(), json!(id));
                object.insert("reason".into(), json!(reason));
            }
        }
        line
    }
}

/// Whether a line read back is a line of the log. Err is the first thing that is wrong with it.
#[cfg(test)]
pub fn check_record(line: &Value) -> Result<(), String> {
    let object = line
        .as_object()
        .ok_or_else(|| msg!("message.record_not_object", "記録の行が JSON の object でない"))?;
    let event = object.get("event").and_then(Value::as_str).unwrap_or_default();
    let Some((_, own)) = RECORD_EVENTS.iter().find(|(name, _)| *name == event) else {
        return Err(msg!(
            "message.record_event",
            "記録の行の event（{event}）が知らないイベント",
            event = event
        ));
    };
    for key in RECORD_COMMON.iter().chain(own.iter()) {
        if !object.contains_key(*key) {
            return Err(msg!(
                "message.record_missing",
                "記録の行（{event}）に必須のキー {key} が無い",
                event = event,
                key = key
            ));
        }
    }
    if let Some(key) = object
        .keys()
        .find(|key| !RECORD_COMMON.contains(&key.as_str()) && !own.contains(&key.as_str()))
    {
        return Err(msg!(
            "message.record_unknown",
            "記録の行（{event}）に知らないキー {key} がある",
            event = event,
            key = key
        ));
    }
    if object.get("schema").and_then(Value::as_u64) != Some(SCHEMA_VERSION) {
        return Err(msg!(
            "message.record_version",
            "記録の行の schema が {want} でない",
            want = SCHEMA_VERSION
        ));
    }
    if let Some(message) = object.get("message") {
        Message::from_json(message)?;
    }
    if let Some(via) = object.get("via").and_then(Value::as_str)
        && Via::parse(via).is_none()
    {
        return Err(msg!(
            "message.record_via",
            "記録の行の via（{via}）が知らない経路",
            via = via
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::State;

    fn sample(event: &str) -> Event {
        match event {
            "sent" => Event::Sent(Message {
                id: "m-1-12345678".into(),
                from: "codex-019a".into(),
                to: "claude-a81b".into(),
                body: "本文".into(),
                sent_at: "2026-11-02T03:04:05.678Z".into(),
                reply_to: None,
                state: State::Pending,
                read_at: None,
            }),
            "notified" => Event::Notified {
                id: "m-1-12345678".into(),
                via: Via::Pane,
            },
            "read" => Event::Read {
                id: "m-1-12345678".into(),
            },
            _ => Event::Failed {
                id: "m-1-12345678".into(),
                reason: "x".into(),
            },
        }
    }

    #[test]
    fn every_event_writes_a_line_that_passes_and_loses_a_key_to_fail() {
        for (name, own) in RECORD_EVENTS {
            let line = sample(name).to_json("2026-11-02T03:04:05.678Z");
            assert_eq!(check_record(&line), Ok(()), "{name}");
            assert_eq!(line["event"], *name);
            for key in RECORD_COMMON.iter().chain(own.iter()) {
                let mut broken = line.clone();
                broken.as_object_mut().unwrap().remove(*key);
                assert!(check_record(&broken).is_err(), "{name} without {key}");
            }
            let mut extra = line.clone();
            extra["surprise"] = json!(1);
            assert!(check_record(&extra).is_err(), "{name} with a surprise");
        }
    }

    #[test]
    fn the_schema_file_has_one_branch_per_event_with_the_keys_the_check_requires() {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../../src/agents_harness/schema/record.schema.json"
        ))
        .unwrap();
        let branches = schema["oneOf"].as_array().unwrap();
        assert_eq!(branches.len(), RECORD_EVENTS.len());
        for (name, own) in RECORD_EVENTS {
            let branch = branches
                .iter()
                .find(|branch| branch["properties"]["event"]["const"] == *name)
                .unwrap_or_else(|| panic!("no branch for {name}"));
            let mut required: Vec<&str> = branch["required"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            required.sort_unstable();
            let mut want: Vec<&str> = RECORD_COMMON.iter().chain(own.iter()).copied().collect();
            want.sort_unstable();
            assert_eq!(required, want, "{name}");
            let mut properties: Vec<&str> = branch["properties"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            properties.sort_unstable();
            assert_eq!(
                properties, want,
                "{name}: the properties are the required keys and no others"
            );
            assert_eq!(branch["additionalProperties"], false);
        }
    }

    #[test]
    fn a_notified_line_holds_each_way_as_its_text_and_passes_the_check() {
        for via in Via::ALL {
            let line = Event::Notified {
                id: "m-1-12345678".into(),
                via,
            }
            .to_json("t");
            assert_eq!(line["via"], via.as_str());
            assert_eq!(check_record(&line), Ok(()), "{via:?}");
        }
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../../src/agents_harness/schema/record.schema.json"
        ))
        .unwrap();
        let branch = schema["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|branch| branch["properties"]["event"]["const"] == "notified")
            .unwrap();
        let listed: Vec<&str> = branch["properties"]["via"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let ways: Vec<&str> = Via::ALL.iter().map(|via| via.as_str()).collect();
        assert_eq!(listed, ways);
    }

    #[test]
    fn a_line_with_an_unknown_event_a_wrong_version_or_a_wrong_way_is_not_a_record() {
        let good = sample("notified").to_json("t");
        for (key, value) in [("event", json!("deleted")), ("schema", json!(9)), ("via", json!("owl"))] {
            let mut broken = good.clone();
            broken[key] = value;
            assert!(check_record(&broken).is_err(), "{key}");
        }
        assert!(check_record(&json!("text")).is_err());
    }
}
