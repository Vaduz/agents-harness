//! Fixtures the tests of the files in this module share: a real first line of a rollout, a line of any kind, and a session meta to change.

use serde_json::Value;

use super::rollout::CodexSessionMeta;
use crate::iso;

/// A real first line, reduced to the fields that are read. The real one carries kilobytes of base instructions, none of which matter here.
pub(super) const META: &str = r#"{"timestamp":"2026-08-21T18:16:00.375Z","ordinal":0,"type":"session_meta","payload":{"session_id":"01a02588-fc7c-7070-b611-629df45b305e","id":"01a02588-fc7c-7070-b611-629df45b305e","timestamp":"2026-08-21T18:15:29.669Z","cwd":"/home/user/site","originator":"codex-tui","cli_version":"0.149.0","source":"cli","thread_source":"user","model_provider":"openai"}}"#;

pub(super) fn line(kind: &str, payload: Value, timestamp: &str) -> String {
    serde_json::json!({ "timestamp": timestamp, "type": kind, "payload": payload }).to_string()
}

pub(super) fn at(kind: &str, payload: Value) -> String {
    line(kind, payload, "2026-08-21T18:32:00.000Z")
}

pub(super) fn meta(change: impl FnOnce(&mut CodexSessionMeta)) -> CodexSessionMeta {
    let mut meta = CodexSessionMeta {
        thread_id: "01a02588-fc7c-7070-b611-629df45b305e".to_string(),
        cwd: "/home/user/site".to_string(),
        cli_version: Some("0.149.0".to_string()),
        originator: Some("codex-tui".to_string()),
        thread_source: Some("user".to_string()),
        parent_thread_id: None,
        subagent: false,
        forked_from_id: None,
        started_at_ms: iso::parse("2026-08-21T18:15:29.669Z"),
    };
    change(&mut meta);
    meta
}
