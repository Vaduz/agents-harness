//! The message: the JSON file of one message (`<id>.json`), and the check that a file read back is one.
//!
//! The same shape is the outbox entry that a command typed inside Codex's sandbox leaves (`to` is then the text of `--to` as typed, not yet an identifier). The Schema file in the package
//! (`src/agents_harness/schema/message.schema.json`) lists the same required keys as `MESSAGE_REQUIRED` and the same keys as `MESSAGE_KEYS`, and a decision table holds the two together. The check is
//! written by hand, so no crate is added for it.

use crate::iso;
use crate::message::core::ids::message_id;
use serde_json::{Map, Value, json};

use crate::msg;

/// The version of the shapes in this file.
pub const SCHEMA_VERSION: u64 = 1;

/// The keys every message has. `state` is not one of them: a file with no state is pending.
pub const MESSAGE_REQUIRED: &[&str] = &["schema", "id", "from", "to", "body", "sentAt"];

/// Every key a message may have.
pub const MESSAGE_KEYS: &[&str] = &[
    "schema",
    "id",
    "from",
    "to",
    "body",
    "sentAt",
    "replyTo",
    "state",
    "notifiedAt",
    "via",
    "readAt",
];

/// The ways a notice reached its target. The one definition of them: the state of a message and the `notified` event both hold this, and the text in the files is made and read here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// Typed into the target's pane.
    Pane,
    /// The waiter woke the target.
    Rewake,
    /// Handed over by a hook. No writer uses it now; it stays so that files already written can be read.
    Hook,
}

impl Via {
    /// Every way, in the order the Schema files list them.
    pub const ALL: [Via; 3] = [Via::Pane, Via::Rewake, Via::Hook];

    /// The text in the files.
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Pane => "pane",
            Via::Rewake => "rewake",
            Via::Hook => "hook",
        }
    }

    /// The way a text in a file names, or None for a text that is none of them.
    pub fn parse(text: &str) -> Option<Via> {
        Via::ALL.into_iter().find(|via| via.as_str() == text)
    }
}

/// Where a message stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Notified { at: String, via: Via },
}

/// One message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub from: String,
    pub to: String,
    pub body: String,
    pub sent_at: String,
    pub reply_to: Option<String>,
    pub state: State,
    /// When the addressee read it. A message that was read needs no notice, so whoever delivers the pending ones leaves it out.
    pub read_at: Option<String>,
}

impl Message {
    /// A message written at `now_ms`, not yet notified and not read. `salt` is the random part of its id.
    pub fn pending(
        now_ms: i64,
        salt: u32,
        from: String,
        to: String,
        body: String,
        reply_to: Option<String>,
    ) -> Message {
        Message {
            id: message_id(now_ms, salt),
            from,
            to,
            body,
            sent_at: iso::format(now_ms),
            reply_to,
            state: State::Pending,
            read_at: None,
        }
    }

    /// The JSON of the file.
    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("schema".into(), json!(SCHEMA_VERSION));
        object.insert("id".into(), json!(self.id));
        object.insert("from".into(), json!(self.from));
        object.insert("to".into(), json!(self.to));
        object.insert("body".into(), json!(self.body));
        object.insert("sentAt".into(), json!(self.sent_at));
        if let Some(reply_to) = &self.reply_to {
            object.insert("replyTo".into(), json!(reply_to));
        }
        if let Some(read_at) = &self.read_at {
            object.insert("readAt".into(), json!(read_at));
        }
        match &self.state {
            State::Pending => {
                object.insert("state".into(), json!("pending"));
            }
            State::Notified { at, via } => {
                object.insert("state".into(), json!("notified"));
                object.insert("notifiedAt".into(), json!(at));
                object.insert("via".into(), json!(via.as_str()));
            }
        }
        Value::Object(object)
    }

    /// Reads a file's JSON back. Err is the first thing that is wrong with it.
    pub fn from_json(value: &Value) -> Result<Message, String> {
        let object = value.as_object().ok_or_else(|| {
            msg!(
                "message.schema_not_object",
                "メッセージのファイルが JSON の object でない"
            )
        })?;
        for key in MESSAGE_REQUIRED {
            if !object.contains_key(*key) {
                return Err(msg!(
                    "message.schema_missing",
                    "メッセージのファイルに必須のキー {key} が無い",
                    key = key
                ));
            }
        }
        if let Some(key) = object.keys().find(|key| !MESSAGE_KEYS.contains(&key.as_str())) {
            return Err(msg!(
                "message.schema_unknown",
                "メッセージのファイルに知らないキー {key} がある",
                key = key
            ));
        }
        if object.get("schema").and_then(Value::as_u64) != Some(SCHEMA_VERSION) {
            return Err(msg!(
                "message.schema_version",
                "メッセージのファイルの schema が {want} でない",
                want = SCHEMA_VERSION
            ));
        }
        let text = |key: &str| -> Result<String, String> {
            object
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| {
                    msg!(
                        "message.schema_type",
                        "メッセージのファイルの {key} が文字列でない",
                        key = key
                    )
                })
        };
        let optional = |key: &str| match object.get(key) {
            None => Ok(None),
            Some(_) => text(key).map(Some),
        };
        let reply_to = optional("replyTo")?;
        let read_at = optional("readAt")?;
        let state = match object.get("state").and_then(Value::as_str) {
            None | Some("pending") => State::Pending,
            Some("notified") => State::Notified {
                at: text("notifiedAt")?,
                via: text("via").and_then(|via| {
                    Via::parse(&via).ok_or_else(|| {
                        msg!(
                            "message.schema_via",
                            "メッセージのファイルの via（{via}）が知らない経路",
                            via = via
                        )
                    })
                })?,
            },
            Some(other) => {
                return Err(msg!(
                    "message.schema_state",
                    "メッセージのファイルの state（{state}）が pending でも notified でもない",
                    state = other
                ));
            }
        };
        Ok(Message {
            id: text("id")?,
            from: text("from")?,
            to: text("to")?,
            body: text("body")?,
            sent_at: text("sentAt")?,
            reply_to,
            state,
            read_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(state: State) -> Message {
        Message {
            id: "m-1-12345678".into(),
            from: "codex-019a".into(),
            to: "claude-a81b".into(),
            body: "完了した\n2 行目".into(),
            sent_at: "2026-11-02T03:04:05.678Z".into(),
            reply_to: Some("m-0-aaaaaaaa".into()),
            state,
            read_at: None,
        }
    }

    #[test]
    fn a_message_survives_its_json_in_both_states() {
        for state in [
            State::Pending,
            State::Notified {
                at: "2026-11-02T03:04:06.000Z".into(),
                via: Via::Pane,
            },
        ] {
            let sent = message(state);
            assert_eq!(Message::from_json(&sent.to_json()), Ok(sent.clone()));
        }
        let mut bare = message(State::Pending);
        bare.reply_to = None;
        assert!(bare.to_json().get("replyTo").is_none() && bare.to_json().get("readAt").is_none());
        assert_eq!(Message::from_json(&bare.to_json()), Ok(bare.clone()));
        bare.read_at = Some("2026-11-02T03:04:07.000Z".into());
        assert_eq!(Message::from_json(&bare.to_json()), Ok(bare));
    }

    #[test]
    fn each_way_survives_its_json_as_the_same_text_and_an_unknown_way_is_not_read() {
        // Passing: the three ways, each written as the text the files have always held and read back as itself. Failing: a text that is none of them, whichever way the state is written.
        let texts: Vec<&str> = Via::ALL.iter().map(|via| via.as_str()).collect();
        assert_eq!(texts, ["pane", "rewake", "hook"]);
        for via in Via::ALL {
            let sent = message(State::Notified {
                at: "2026-11-02T03:04:06.000Z".into(),
                via,
            });
            let json = sent.to_json();
            assert_eq!(json["via"], via.as_str());
            assert_eq!(Message::from_json(&json), Ok(sent));
            assert_eq!(Via::parse(via.as_str()), Some(via));
        }
        for unknown in ["", "Pane", "telepathy", " pane"] {
            assert_eq!(Via::parse(unknown), None, "{unknown:?}");
            let mut notified = message(State::Notified {
                at: "t".into(),
                via: Via::Pane,
            })
            .to_json();
            notified["via"] = json!(unknown);
            assert!(Message::from_json(&notified).is_err(), "{unknown:?}");
        }
    }

    #[test]
    fn a_file_missing_any_required_key_or_holding_a_wrong_one_is_not_a_message() {
        let good = message(State::Pending).to_json();
        for key in MESSAGE_REQUIRED {
            let mut broken = good.clone();
            broken.as_object_mut().unwrap().remove(*key);
            assert!(Message::from_json(&broken).is_err(), "{key}");
        }
        let edits: Vec<(&str, Value)> = vec![
            ("schema", json!(2)),
            ("body", json!(5)),
            ("from", Value::Null),
            ("state", json!("done")),
            ("surprise", json!(1)),
        ];
        for (key, value) in edits {
            let mut broken = good.clone();
            broken.as_object_mut().unwrap().insert(key.into(), value);
            assert!(Message::from_json(&broken).is_err(), "{key}");
        }
        assert!(Message::from_json(&json!([1])).is_err());
        let mut notified = message(State::Notified {
            at: "t".into(),
            via: Via::Pane,
        })
        .to_json();
        notified["via"] = json!("telepathy");
        assert!(Message::from_json(&notified).is_err());
    }

    /// The Schema file of the package, which a decision table holds together with the check above.
    const SCHEMA_FILE: &str = include_str!("../../../../../src/agents_harness/schema/message.schema.json");

    fn names(value: &Value) -> Vec<String> {
        let mut names: Vec<String> = value.as_array().map_or_default(|list| {
            list.iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        });
        names.sort();
        names
    }

    #[test]
    fn the_schema_file_requires_and_allows_the_same_keys_as_the_check() {
        let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
        let sorted = |list: &[&str]| {
            let mut list: Vec<String> = list.iter().map(|item| (*item).to_string()).collect();
            list.sort();
            list
        };
        assert_eq!(names(&schema["required"]), sorted(MESSAGE_REQUIRED));
        let mut properties: Vec<String> = schema["properties"].as_object().unwrap().keys().cloned().collect();
        properties.sort();
        assert_eq!(properties, sorted(MESSAGE_KEYS));
        assert_eq!(
            names(&schema["properties"]["via"]["enum"]),
            sorted(&Via::ALL.map(Via::as_str))
        );
        assert_eq!(schema["properties"]["schema"]["const"], SCHEMA_VERSION);
        assert_eq!(schema["additionalProperties"], false);
        // The id pattern in the file accepts what `is_message_id` accepts.
        assert_eq!(schema["properties"]["id"]["pattern"], "^m-[0-9a-f]{1,16}-[0-9a-f]{8}$");
        assert!(super::super::ids::is_message_id(&super::super::ids::message_id(
            0xffff_ffff_ffff,
            1
        )));
    }

    #[test]
    fn the_keys_the_file_writes_are_inside_the_keys_it_allows() {
        let notified = message(State::Notified {
            at: "t".into(),
            via: Via::Hook,
        })
        .to_json();
        for key in notified.as_object().unwrap().keys() {
            assert!(MESSAGE_KEYS.contains(&key.as_str()), "{key}");
        }
        for key in MESSAGE_REQUIRED {
            assert!(MESSAGE_KEYS.contains(key), "{key}");
        }
    }
}
