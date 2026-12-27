//! The lines of a rollout: one line in the `{ timestamp, type, payload }` shape, the `session_meta` on the first, and whether the thread belongs in the list.

use serde_json::{Map, Value};

use super::text;
use crate::iso;

/// One line of a rollout that has the `{ timestamp, type, payload }` shape.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RolloutLine {
    pub at_ms: Option<i64>,
    pub kind: String,
    pub payload: Map<String, Value>,
}

/// Reads one line. None unless it has the shape above.
pub(super) fn parse_rollout_line(line: &str) -> Option<RolloutLine> {
    if line.is_empty() {
        return None;
    }
    let parsed: Value = serde_json::from_str(line).ok()?;
    let object = parsed.as_object()?;
    let kind = text(object.get("type"))?;
    let payload = object.get("payload")?.as_object()?.clone();
    let at_ms = text(object.get("timestamp")).and_then(|at| iso::parse(&at));
    Some(RolloutLine { at_ms, kind, payload })
}

/// What is read out of the first line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexSessionMeta {
    /// This thread's id. `id`, not `session_id`: a subagent's `session_id` is its parent's.
    pub thread_id: String,
    pub cwd: String,
    /// The CLI version it started with.
    pub cli_version: Option<String>,
    /// Where it came from: a person's terminal, or a programmatic invocation.
    pub originator: Option<String>,
    /// Whether a person is talking to it, or it is a subagent.
    pub thread_source: Option<String>,
    pub parent_thread_id: Option<String>,
    /// Whether the first line says it is a subagent's thread (the one rule: `thread_source` is `subagent`, or `parent_thread_id` is present, or `source` has a `subagent` field).
    pub subagent: bool,
    /// The thread this one was forked from, when the first line says.
    pub forked_from_id: Option<String>,
    pub started_at_ms: Option<i64>,
}

/// Whether a `session_meta` payload says the thread is a subagent's. **The one rule** (the readers of `watch` and of `recall` share it): `thread_source` is `subagent`; or `parent_thread_id` is present (not null and not an
/// empty string; a number or an object counts as present); or `source` is an object with a `subagent` field. `originator` is not part of it (`is_interactive_codex_session` looks at that).
fn says_subagent(payload: &Map<String, Value>) -> bool {
    let parent_present = match payload.get("parent_thread_id") {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    };
    payload.get("thread_source").and_then(Value::as_str) == Some("subagent")
        || parent_present
        || payload
            .get("source")
            .and_then(Value::as_object)
            .is_some_and(|source| source.contains_key("subagent"))
}

/// Reads the first line: **the one reader of it** (the live sessions of `watch`, and the records `recall` lists and keeps). The line is fetched by each caller its own way (the windows differ and are left); only the reading of it is here. The id is `id`,
/// else `session_id` (a subagent's `session_id` is its parent's, so `id` wins). Without a readable thread id, or when the line is not a `session_meta`, it is not a session and returns None.
pub fn parse_codex_session_meta(line: &str) -> Option<CodexSessionMeta> {
    let record = parse_rollout_line(line)?;
    if record.kind != "session_meta" {
        return None;
    }
    let payload = &record.payload;
    let thread_id = text(payload.get("id")).or_else(|| text(payload.get("session_id")))?;
    Some(CodexSessionMeta {
        thread_id,
        cwd: text(payload.get("cwd")).unwrap_or_default(),
        cli_version: text(payload.get("cli_version")),
        originator: text(payload.get("originator")),
        thread_source: text(payload.get("thread_source")),
        parent_thread_id: text(payload.get("parent_thread_id")),
        subagent: says_subagent(payload),
        forked_from_id: text(payload.get("forked_from_id")),
        started_at_ms: text(payload.get("timestamp")).and_then(|at| iso::parse(&at)),
    })
}

/// Whether a thread belongs in the list: programmatic invocations (`originator`, which only `watch` looks at) and subagents (the one rule) are dropped.
pub fn is_interactive_codex_session(meta: &CodexSessionMeta) -> bool {
    meta.originator.as_deref() != Some("codex_exec") && !meta.subagent
}

/// Whether what a `/proc/<pid>/fd` link points at is a rollout (reading `/proc` already means Linux separators): `/sessions/…/rollout-*.jsonl`.
pub fn is_rollout_path(path: &str) -> bool {
    let Some(at) = path.find("/sessions/") else {
        return false;
    };
    let rest = &path[at + "/sessions/".len()..];
    match rest.rsplit_once('/') {
        Some((_, name)) => {
            name.starts_with("rollout-") && name.ends_with(".jsonl") && name.len() > "rollout-.jsonl".len()
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::sessions::codex::testing::{META, at, meta};

    /// The first line of a subagent, written by the same process at the same time. Its `session_id` is the parent's id.
    const SUBAGENT_META: &str = r#"{"timestamp":"2026-08-21T18:16:22.024Z","type":"session_meta","payload":{"session_id":"01a02588-fc7c-7070-b611-629df45b305e","id":"01a02588-fcdf-75d2-a2c8-d8bf27455d4d","parent_thread_id":"01a02588-fc7c-7070-b611-629df45b305e","cwd":"/home/user/site","originator":"codex-tui","cli_version":"0.149.0","source":{"subagent":{"other":"guardian"}},"thread_source":"subagent"}}"#;

    #[test]
    fn a_real_first_line_gives_the_cwd_the_version_and_the_origin() {
        let parsed = parse_codex_session_meta(META).expect("a session");
        assert_eq!(parsed, meta(|_| {}));
        assert!(parsed.started_at_ms.is_some());
        // The subagent's own id is taken, not its parent's, which would collapse two rows into one.
        let sub = parse_codex_session_meta(SUBAGENT_META).expect("a session");
        assert_eq!(sub.thread_id, "01a02588-fcdf-75d2-a2c8-d8bf27455d4d");
        assert_eq!(
            sub.parent_thread_id.as_deref(),
            Some("01a02588-fc7c-7070-b611-629df45b305e")
        );
    }

    #[test]
    fn what_is_not_a_session_meta_is_refused() {
        // Failing examples: not JSON, empty, a line of another type, no id. Passing: only `session_id`, which is taken when `id` is absent.
        for raw in [
            "not json".to_string(),
            String::new(),
            at("event_msg", serde_json::json!({ "type": "task_started" })),
            at("session_meta", serde_json::json!({ "cwd": "/x" })),
        ] {
            assert!(parse_codex_session_meta(&raw).is_none(), "{raw}");
        }
        let only = parse_codex_session_meta(&at("session_meta", serde_json::json!({ "session_id": "abc" }))).unwrap();
        assert_eq!(only.thread_id, "abc");
    }

    /// The reading of a first line made of these payload fields (and nothing else).
    fn read(payload: serde_json::Value) -> Option<CodexSessionMeta> {
        parse_codex_session_meta(&at("session_meta", payload))
    }

    #[test]
    fn only_a_terminal_with_a_person_at_it_is_listed() {
        assert!(is_interactive_codex_session(&meta(|_| {})));
        assert!(!is_interactive_codex_session(&meta(
            |m| m.originator = Some("codex_exec".to_string())
        )));
        let listed = |payload: serde_json::Value| is_interactive_codex_session(&read(payload).unwrap());
        assert!(!listed(
            serde_json::json!({ "id": "a", "thread_source": "subagent", "parent_thread_id": "p" })
        ));
        // A thread with a parent is a subagent even when `thread_source` was not written.
        assert!(!listed(serde_json::json!({ "id": "a", "parent_thread_id": "p" })));
    }

    #[test]
    fn the_first_line_says_a_subagent_by_one_rule_and_each_signal_is_enough() {
        // One sample per row of the rule. Failing examples (a subagent): each signal alone. Passing examples (a person's thread): none of them, or a signal that is empty or the wrong kind.
        for (payload, subagent) in [
            (serde_json::json!({ "id": "a" }), false),
            (serde_json::json!({ "id": "a", "parent_thread_id": "p" }), true),
            (serde_json::json!({ "id": "a", "parent_thread_id": null }), false),
            (serde_json::json!({ "id": "a", "parent_thread_id": "" }), false),
            (serde_json::json!({ "id": "a", "parent_thread_id": 7 }), true),
            (serde_json::json!({ "id": "a", "parent_thread_id": {} }), true),
            (
                serde_json::json!({ "id": "a", "source": { "subagent": { "other": "guardian" } } }),
                true,
            ),
            (serde_json::json!({ "id": "a", "source": "cli" }), false),
            (serde_json::json!({ "id": "a", "source": { "other": 1 } }), false),
            (serde_json::json!({ "id": "a", "thread_source": "subagent" }), true),
            (serde_json::json!({ "id": "a", "thread_source": "user" }), false),
            (
                serde_json::json!({ "id": "a", "thread_source": "guardian_review" }),
                false,
            ),
            (
                serde_json::json!({ "id": "a", "thread_source": "guardian_review", "parent_thread_id": "p" }),
                true,
            ),
        ] {
            assert_eq!(read(payload.clone()).unwrap().subagent, subagent, "{payload}");
        }
        // `originator` is not a signal of a subagent: it only keeps a thread out of the list.
        let exec = read(serde_json::json!({ "id": "a", "originator": "codex_exec" })).unwrap();
        assert!(!exec.subagent && !is_interactive_codex_session(&exec));
    }

    #[test]
    fn the_id_is_id_then_session_id_and_the_fork_is_read_when_the_line_says() {
        let id = |payload: serde_json::Value| read(payload).map(|meta| meta.thread_id);
        assert_eq!(id(serde_json::json!({ "id": "a" })).as_deref(), Some("a"));
        assert_eq!(id(serde_json::json!({ "session_id": "s" })).as_deref(), Some("s"));
        assert_eq!(
            id(serde_json::json!({ "id": "a", "session_id": "s" })).as_deref(),
            Some("a")
        );
        // An empty `id` is not an id.
        assert_eq!(
            id(serde_json::json!({ "id": "", "session_id": "s" })).as_deref(),
            Some("s")
        );
        assert_eq!(id(serde_json::json!({ "id": "" })), None);
        let fork = read(serde_json::json!({ "id": "a", "forked_from_id": "f" })).unwrap();
        assert_eq!(fork.forked_from_id.as_deref(), Some("f"));
        assert_eq!(read(serde_json::json!({ "id": "a" })).unwrap().forked_from_id, None);
    }

    #[test]
    fn the_rollout_is_told_from_other_files() {
        for (path, expected) in [
            (
                "/home/u/.codex/sessions/2026/08/21/rollout-2026-08-21T18-15-29-01a02588.jsonl",
                true,
            ),
            ("/home/u/.codex/sessions/rollout-x.jsonl", false),
            ("/home/u/.codex/sessions/2026/08/21/notes.jsonl", false),
            ("/home/u/.codex/history.jsonl", false),
            ("/home/u/.codex/sessions/2026/rollout-.jsonl", false),
            ("/home/u/.codex/sessions/2026/rollout-x.json", false),
        ] {
            assert_eq!(is_rollout_path(path), expected, "{path}");
        }
    }
}
