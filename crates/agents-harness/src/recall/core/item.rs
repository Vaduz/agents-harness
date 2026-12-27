//! One kept item and the lines of a kept session (→ docs/decisions/recall.md#発言の保管は-clone-の外にセッションごとの追記だけのファイルで持つ).
//!
//! A kept session is one file of JSON lines: a head (once), the items, and a mark after each batch (how far the host's record has been read). The line's `k` tells which. `v` is the version of the form.

use serde_json::{Value, json};

/// The form of the lines.
pub const FORM: u64 = 1;

/// The most bytes of one item's text that are kept; the rest is cut and its length is remembered.
pub const CAP: usize = 4000;

/// Who an item comes from: a person, something automatic that arrived as a person's turn (a task notice, a message of another session, a scheduled start), the agent, or the agent's command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    User,
    Notice,
    Agent,
    Command,
}

impl Who {
    pub const ALL: [Who; 4] = [Who::User, Who::Notice, Who::Agent, Who::Command];

    /// The word the files and `--who` use.
    pub fn word(self) -> &'static str {
        match self {
            Who::User => "user",
            Who::Notice => "notice",
            Who::Agent => "agent",
            Who::Command => "command",
        }
    }

    pub fn parse(word: &str) -> Option<Who> {
        Who::ALL.into_iter().find(|who| who.word() == word)
    }
}

/// One kept item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The host's time of the line, as the host wrote it (ISO 8601); empty when it has none.
    pub time: String,
    pub who: Who,
    pub text: String,
    /// The length in bytes before the text was cut, when it was.
    pub cut: Option<usize>,
    /// What tells this item from the others of its session: the host's line id, or a hash of the line. A second read of the same line gives the same key.
    pub key: String,
    /// The word the host gave for where the line came from (`origin.kind`, `turnOrigin`), when there is one.
    pub origin: Option<String>,
}

/// `text` cut to at most [`CAP`] bytes at a character boundary, and the length it had before when it was cut.
pub fn clip(text: &str) -> (String, Option<usize>) {
    if text.len() <= CAP {
        return (text.to_string(), None);
    }
    let mut end = CAP;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), Some(text.len()))
}

impl Item {
    /// An item with the text clipped.
    pub fn new(time: &str, who: Who, text: &str, key: String, origin: Option<String>) -> Item {
        let (text, cut) = clip(text);
        Item {
            time: time.to_string(),
            who,
            text,
            cut,
            key,
            origin,
        }
    }

    /// The line the file keeps.
    pub fn to_line(&self) -> String {
        let mut line =
            json!({"v": FORM, "k": "say", "t": self.time, "w": self.who.word(), "x": self.text, "s": self.key});
        if let Some(cut) = self.cut {
            line["n"] = json!(cut);
        }
        if let Some(origin) = &self.origin {
            line["o"] = json!(origin);
        }
        line.to_string()
    }

    fn from_value(value: &Value) -> Option<Item> {
        Some(Item {
            time: value.get("t")?.as_str()?.to_string(),
            who: Who::parse(value.get("w")?.as_str()?)?,
            text: value.get("x")?.as_str()?.to_string(),
            cut: value.get("n").and_then(Value::as_u64).map(|n| n as usize),
            key: value.get("s")?.as_str()?.to_string(),
            origin: value.get("o").and_then(Value::as_str).map(str::to_string),
        })
    }
}

/// What a session's file says about the session, written once, at the first collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    /// `claude-<id>` or `codex-<id>`: the identifier `harness sessions --json` gives.
    pub ident: String,
    pub agent: String,
    pub session_id: String,
    /// The root of the git clone the session worked in, and its working directory.
    pub clone: String,
    pub cwd: String,
    /// The role (`AGENT_ROLE`) of a session the harness started; None for one started by hand.
    pub role: Option<String>,
    pub pane: Option<String>,
    /// The host's record of the session, and the session it continued from, when the host says so.
    pub host_path: String,
    pub parent: Option<String>,
    /// Whether the session came into the store by `harness recall import` (from a record that was there before the hooks kept it), and not from a hook.
    pub imported: bool,
}

impl Head {
    pub fn to_line(&self) -> String {
        let mut line = json!({
            "v": FORM, "k": "head", "ident": self.ident, "agent": self.agent, "session_id": self.session_id,
            "clone": self.clone, "cwd": self.cwd, "host_path": self.host_path,
        });
        for (name, value) in [("role", &self.role), ("pane", &self.pane), ("parent", &self.parent)] {
            if let Some(value) = value {
                line[name] = json!(value);
            }
        }
        if self.imported {
            line["imported"] = json!(true);
        }
        line.to_string()
    }

    fn from_value(value: &Value) -> Option<Head> {
        let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_string);
        Some(Head {
            ident: text("ident")?,
            agent: text("agent")?,
            session_id: text("session_id")?,
            clone: text("clone")?,
            cwd: text("cwd")?,
            role: text("role"),
            pane: text("pane"),
            host_path: text("host_path")?,
            parent: text("parent"),
            imported: value.get("imported").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// How far the host's record has been read: the byte offset after the last complete line read, and the size the record had then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub off: u64,
    pub size: u64,
    /// When the collection happened, in epoch milliseconds.
    pub at: i64,
    /// The version of the extraction (`extract::version`) that read the record up to `off`. A mark written before the field existed is of version 1.
    pub ex: u32,
}

impl Mark {
    pub fn to_line(self) -> String {
        json!({"v": FORM, "k": "mark", "off": self.off, "size": self.size, "at": self.at, "ex": self.ex}).to_string()
    }

    fn from_value(value: &Value) -> Option<Mark> {
        Some(Mark {
            off: value.get("off")?.as_u64()?,
            size: value.get("size")?.as_u64()?,
            at: value.get("at")?.as_i64()?,
            ex: value
                .get("ex")
                .and_then(Value::as_u64)
                .and_then(|ex| u32::try_from(ex).ok())
                .unwrap_or(1),
        })
    }
}

/// One line of a kept session's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Head(Head),
    Say(Item),
    Mark(Mark),
}

/// The line a text is, or None when it is none of the three (a line a newer form wrote, or a broken one).
pub fn parse_line(text: &str) -> Option<Line> {
    let value: Value = serde_json::from_str(text).ok()?;
    match value.get("k")?.as_str()? {
        "head" => Head::from_value(&value).map(Line::Head),
        "say" => Item::from_value(&value).map(Line::Say),
        "mark" => Mark::from_value(&value).map(Line::Mark),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str) -> Item {
        Item::new(
            "2026-11-11T00:00:00Z",
            Who::User,
            text,
            "k1".into(),
            Some("human".into()),
        )
    }

    #[test]
    fn every_kind_of_line_comes_back_as_it_was_written() {
        let head = Head {
            ident: "claude-aaaa".into(),
            agent: "claude".into(),
            session_id: "aaaa".into(),
            clone: "/w/repo".into(),
            cwd: "/w/repo/src".into(),
            role: Some("worker".into()),
            pane: None,
            host_path: "/h/aaaa.jsonl".into(),
            parent: None,
            imported: false,
        };
        let mark = Mark {
            off: 10,
            size: 12,
            at: 5,
            ex: 2,
        };
        assert_eq!(parse_line(&head.to_line()), Some(Line::Head(head)));
        assert_eq!(parse_line(&mark.to_line()), Some(Line::Mark(mark)));
        // A mark written before the field existed is of version 1.
        assert_eq!(
            parse_line(r#"{"v":1,"k":"mark","off":10,"size":12,"at":5}"#),
            Some(Line::Mark(Mark { ex: 1, ..mark }))
        );
        let said = item("こんにちは");
        assert_eq!(parse_line(&said.to_line()), Some(Line::Say(said.clone())));
        // Japanese stays as it is in the file, so a search by bytes can find it.
        assert!(said.to_line().contains("こんにちは"));
        // Failing: a kind that is not one of ours, and a line that is no JSON.
        assert_eq!(parse_line(r#"{"k":"other"}"#), None);
        assert_eq!(parse_line("not json"), None);
    }

    #[test]
    fn a_long_text_is_cut_at_a_character_boundary_and_remembers_its_length() {
        let long = "あ".repeat(2000);
        let said = item(&long);
        assert_eq!(said.text.len(), 3999);
        assert_eq!(said.cut, Some(6000));
        assert!(said.to_line().contains("\"n\":6000"));
        // Passing: a text at the limit is kept whole.
        let exact = item(&"a".repeat(CAP));
        assert_eq!((exact.text.len(), exact.cut), (CAP, None));
    }
}
