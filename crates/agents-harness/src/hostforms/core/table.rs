//! What is known about the hosts' forms, in one place: the version of each host that the readers were last checked against, and the kinds of lines the readers read and the kinds they leave alone on purpose.
//!
//! A reader is changed to read a new form in the same commit that raises the version here and lists the kind (→ docs/decisions/doctor.md#t18-はホストの記録の形を読めなくなったことを注つきの-pass-で知らせる). A kind that is in neither list is
//! a new one, and is named in the note of T18 when there is a note.

/// The host a record comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Claude,
    Codex,
}

/// The version of Claude Code whose records the readers were checked against (2026-11-11, `claude --version` 2.1.322).
pub const MEASURED_CLAUDE: &str = "2.1.322";

/// The version of Codex whose records the readers were checked against (2026-11-11, `codex --version` codex-cli 0.167.1).
pub const MEASURED_CODEX: &str = "0.167.1";

/// The kinds of lines (`type`) of a record of Claude that a reader takes something from.
const CLAUDE_READ: &[&str] = &["assistant", "user"];

/// The kinds of lines of Claude that the readers leave alone on purpose: state, requests, attachments and titles (measured 2026-11-11 over the 805 records of this machine: 24 kinds).
const CLAUDE_LEFT: &[&str] = &[
    "agent-name",
    "ai-title",
    "api-request",
    "api-request-blob",
    "api-request-shape",
    "artifact-autoreact-ledger",
    "artifact-comment-monitor",
    "atis-latch",
    "attachment",
    "bridge-session",
    "cost-state",
    "custom-title",
    "file-history-delta",
    "file-history-snapshot",
    "frame-link",
    "last-prompt",
    "mode",
    "permission-mode",
    "pr-link",
    "queue-operation",
    "relocated",
    "session-owner",
    "system",
    "tools-used",
];

/// The kinds of lines of a record of Codex that a reader takes something from, as `type`, or `type/payload.type`, or `type/payload.type/item.type`.
const CODEX_READ: &[&str] = &[
    "event_msg/agent_message",
    "event_msg/item_completed/AgentMessage",
    "event_msg/item_completed/CommandExecution",
    "event_msg/item_completed/FileChange",
    "event_msg/item_completed/UserMessage",
    "event_msg/token_count",
    "event_msg/user_message",
    "response_item/custom_tool_call",
    "response_item/function_call",
    "response_item/function_call_output",
    "session_meta",
];

/// The kinds of lines of Codex that the readers leave alone on purpose (measured 2026-11-11 over the 387 records of this machine: 27 kinds).
const CODEX_LEFT: &[&str] = &[
    "compacted",
    "event_msg/context_compacted",
    "event_msg/image_generation_end",
    "event_msg/item_completed/ContextCompaction",
    "event_msg/item_completed/Extension",
    "event_msg/item_completed/McpToolCall",
    "event_msg/item_completed/Plan",
    "event_msg/item_completed/Reasoning",
    "event_msg/mcp_tool_call_end",
    "event_msg/patch_apply_end",
    "event_msg/task_complete",
    "event_msg/task_started",
    "event_msg/thread_goal_updated",
    "event_msg/thread_settings_applied",
    "event_msg/turn_aborted",
    "event_msg/web_search_end",
    "response_item/additional_tools",
    "response_item/custom_tool_call_output",
    "response_item/image_generation_call",
    "response_item/message",
    "response_item/reasoning",
    "response_item/tool_search_call",
    "response_item/tool_search_output",
    "response_item/web_search_call",
    "token_usage_record",
    "turn_context",
    "world_state",
];

impl Host {
    /// The version of the host that the readers were checked against.
    pub fn measured(self) -> &'static str {
        match self {
            Host::Claude => MEASURED_CLAUDE,
            Host::Codex => MEASURED_CODEX,
        }
    }

    /// Whether the kind of line is one the table knows (read, or left alone on purpose).
    pub fn knows(self, kind: &str) -> bool {
        let (read, left) = match self {
            Host::Claude => (CLAUDE_READ, CLAUDE_LEFT),
            Host::Codex => (CODEX_READ, CODEX_LEFT),
        };
        read.contains(&kind) || left.contains(&kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_have_no_kind_twice_and_are_in_order() {
        for (read, left) in [(CLAUDE_READ, CLAUDE_LEFT), (CODEX_READ, CODEX_LEFT)] {
            for list in [read, left] {
                let mut sorted = list.to_vec();
                sorted.sort_unstable();
                sorted.dedup();
                assert_eq!(sorted, list, "a list is in order and has no kind twice");
            }
            assert!(
                read.iter().all(|kind| !left.contains(kind)),
                "a kind is read or left, not both"
            );
        }
    }

    #[test]
    fn a_kind_is_known_when_it_is_read_or_left_and_new_otherwise() {
        // Passing: a kind that is read, and one that is left alone.
        assert!(Host::Claude.knows("assistant") && Host::Claude.knows("attachment"));
        assert!(Host::Codex.knows("event_msg/item_completed/UserMessage") && Host::Codex.knows("turn_context"));
        // Failing: a kind of the other host, and one that is new.
        assert!(!Host::Claude.knows("turn_context") && !Host::Codex.knows("assistant"));
        assert!(!Host::Claude.knows("brand-new") && !Host::Codex.knows("event_msg/brand_new"));
        assert_eq!(
            (Host::Claude.measured(), Host::Codex.measured()),
            ("2.1.322", "0.167.1")
        );
    }
}
