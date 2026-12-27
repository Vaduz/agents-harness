//! One line of the schedule log (`events.jsonl` under `schedule/<repository>/`): what the owner approved, and what the watch did about a round (→ docs/decisions/schedule.md#記録は追記だけの-1-つのファイルで承認と配信の両方を持つ).
//!
//! Six events: `approved` (the owner approved a definition, which is also the instant its rounds start to count), `unapproved_seen` (the watch said once that a definition waits for approval), `delivering` (a round was
//! taken, written before the message is sent), `sent` (the message that was written, and whom it was addressed to), `failed` (the sending failed), and `missed` (rounds that were not delivered, and why). A reader skips
//! a line it cannot read and counts it.

use serde_json::{Value, json};

/// The version of the shape of a line.
pub const SCHEMA_VERSION: u64 = 1;

/// Why rounds were not delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The newest round was older than `late_hours`.
    TooLate,
    /// The message of this request that was sent before is still unread by the same session.
    Unread,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::TooLate => "too-late",
            Why::Unread => "unread",
        }
    }

    fn parse(text: &str) -> Option<Why> {
        [Why::TooLate, Why::Unread].into_iter().find(|why| why.as_str() == text)
    }
}

/// One line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Approved {
        at: String,
        name: String,
        hash: String,
    },
    UnapprovedSeen {
        at: String,
        name: String,
        hash: String,
    },
    Delivering {
        at: String,
        name: String,
        hash: String,
        slot: String,
        slot_epoch: i64,
        late_seconds: i64,
        skipped: u32,
    },
    Sent {
        at: String,
        name: String,
        slot: String,
        message: String,
        to: String,
    },
    Failed {
        at: String,
        name: String,
        slot: String,
        reason: String,
    },
    Missed {
        at: String,
        name: String,
        hash: String,
        slot: String,
        slot_epoch: i64,
        count: u32,
        why: Why,
    },
}

impl Line {
    pub fn to_json(&self) -> String {
        let value = match self {
            Line::Approved { at, name, hash } => event("approved", at, name, json!({ "hash": hash })),
            Line::UnapprovedSeen { at, name, hash } => event("unapproved_seen", at, name, json!({ "hash": hash })),
            Line::Delivering {
                at,
                name,
                hash,
                slot,
                slot_epoch,
                late_seconds,
                skipped,
            } => event(
                "delivering",
                at,
                name,
                json!({ "hash": hash, "slot": slot, "slot_epoch": slot_epoch, "late_seconds": late_seconds, "skipped": skipped }),
            ),
            Line::Sent {
                at,
                name,
                slot,
                message,
                to,
            } => event("sent", at, name, json!({ "slot": slot, "message": message, "to": to })),
            Line::Failed { at, name, slot, reason } => {
                event("failed", at, name, json!({ "slot": slot, "reason": reason }))
            }
            Line::Missed {
                at,
                name,
                hash,
                slot,
                slot_epoch,
                count,
                why,
            } => event(
                "missed",
                at,
                name,
                json!({ "hash": hash, "slot": slot, "slot_epoch": slot_epoch, "count": count, "why": why.as_str() }),
            ),
        };
        value.to_string()
    }

    pub fn from_json(value: &Value) -> Option<Line> {
        let text = |key: &str| value.get(key)?.as_str().map(str::to_string);
        let number = |key: &str| value.get(key)?.as_i64();
        let (at, name) = (text("at")?, text("name")?);
        if value.get("schema")?.as_u64()? != SCHEMA_VERSION {
            return None;
        }
        Some(match value.get("event")?.as_str()? {
            "approved" => Line::Approved {
                at,
                name,
                hash: text("hash")?,
            },
            "unapproved_seen" => Line::UnapprovedSeen {
                at,
                name,
                hash: text("hash")?,
            },
            "delivering" => Line::Delivering {
                at,
                name,
                hash: text("hash")?,
                slot: text("slot")?,
                slot_epoch: number("slot_epoch")?,
                late_seconds: number("late_seconds")?,
                skipped: u32::try_from(number("skipped")?).ok()?,
            },
            "sent" => Line::Sent {
                at,
                name,
                slot: text("slot")?,
                message: text("message")?,
                to: text("to")?,
            },
            "failed" => Line::Failed {
                at,
                name,
                slot: text("slot")?,
                reason: text("reason")?,
            },
            "missed" => Line::Missed {
                at,
                name,
                hash: text("hash")?,
                slot: text("slot")?,
                slot_epoch: number("slot_epoch")?,
                count: u32::try_from(number("count")?).ok()?,
                why: Why::parse(&text("why")?)?,
            },
            _ => return None,
        })
    }
}

fn event(kind: &str, at: &str, name: &str, rest: Value) -> Value {
    let mut value = json!({ "schema": SCHEMA_VERSION, "event": kind, "at": at, "name": name });
    if let (Some(map), Some(extra)) = (value.as_object_mut(), rest.as_object()) {
        map.extend(extra.clone());
    }
    value
}

/// The lines oldest first and the number of lines that could not be read.
pub fn parse_lines(text: &str) -> (Vec<Line>, usize) {
    crate::jsonl::parse_lines(text, Line::from_json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Line> {
        let (at, name, hash, slot) = (
            "2026-11-11T09:00:00.000Z",
            "daily",
            "0123456789abcdef",
            "2026-11-11T18:00",
        );
        let (at, name, hash, slot) = (at.to_string(), name.to_string(), hash.to_string(), slot.to_string());
        vec![
            Line::Approved {
                at: at.clone(),
                name: name.clone(),
                hash: hash.clone(),
            },
            Line::UnapprovedSeen {
                at: at.clone(),
                name: name.clone(),
                hash: hash.clone(),
            },
            Line::Delivering {
                at: at.clone(),
                name: name.clone(),
                hash: hash.clone(),
                slot: slot.clone(),
                slot_epoch: 1_794_355_200,
                late_seconds: 90,
                skipped: 2,
            },
            Line::Sent {
                at: at.clone(),
                name: name.clone(),
                slot: slot.clone(),
                message: "m-1".into(),
                to: "claude-aaaa".into(),
            },
            Line::Failed {
                at: at.clone(),
                name: name.clone(),
                slot: slot.clone(),
                reason: "x".into(),
            },
            Line::Missed {
                at,
                name,
                hash,
                slot,
                slot_epoch: 5,
                count: 3,
                why: Why::Unread,
            },
        ]
    }

    #[test]
    fn every_line_reads_back_as_written_and_a_bad_line_is_counted_not_fatal() {
        let lines = all();
        let text: String = lines.iter().map(|line| line.to_json() + "\n").collect();
        assert_eq!(parse_lines(&text), (lines.clone(), 0));
        // Failing: not JSON, an unknown event, a missing key, another schema version, a reason that is not known. Passing: the line after them.
        let good = lines[0].to_json();
        let bad = format!(
            "garbage\n{{\"schema\":1,\"event\":\"other\",\"at\":\"a\",\"name\":\"n\"}}\n{{\"schema\":1,\"event\":\"approved\",\"at\":\"a\",\"name\":\"n\"}}\n{{\"schema\":2,\"event\":\"approved\",\"at\":\"a\",\"name\":\"n\",\"hash\":\"h\"}}\n{{\"schema\":1,\"event\":\"missed\",\"at\":\"a\",\"name\":\"n\",\"hash\":\"h\",\"slot\":\"s\",\"slot_epoch\":1,\"count\":1,\"why\":\"odd\"}}\n{good}\n"
        );
        let (read, skipped) = parse_lines(&bad);
        assert_eq!((read, skipped), (vec![lines[0].clone()], 5));
    }
}
