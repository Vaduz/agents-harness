//! The sessions section: one live agent session.

use serde_json::{Value, json};

use crate::session_status::Status;

/// One live agent session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSessionRow {
    /// The process id: the key that points at the same session for as long as the watcher runs.
    pub pid: u32,
    /// Which CLI the session belongs to (`claude`, `codex`). `VER` is compared against that CLI's version.
    pub agent: String,
    pub name: String,
    /// The working tree (the last segment of its cwd).
    pub tree: String,
    /// The working directory as an absolute path. `tree` is only its last segment, which cannot tell two clones of one repository apart.
    pub cwd: String,
    /// The conversation id: claude's `sessionId`, codex's thread id. None when it cannot be read. `restart` and `tmp-owners` read the id from this row.
    pub session_id: Option<String>,
    /// `AGENT_ROLE` of the process (from `/proc/<pid>/environ`): whether the launcher started the pane, and as what. None when it is not set or cannot be read (an OS
    /// with no `/proc`).
    pub role: Option<String>,
    /// busy / idle / shell / waiting / `?`, or a word the harness does not know (printed as read).
    pub status: Status,
    pub model: Option<String>,
    /// Context tokens carried by the most recent response, or None when unreadable.
    pub context_tokens: Option<u64>,
    pub idle_seconds: Option<u64>,
    /// When the status last changed. The same `busy` with a new timestamp is a new prompt, so this is part of the key.
    pub status_at_ms: Option<i64>,
    /// The version the session started with. A CLI that has since been upgraded keeps running the old one.
    pub version: Option<String>,
    /// Whether this is the watcher's own session, so it can be left out.
    pub is_self: bool,
    /// The tmux pane it runs in (`%3`), or None when it is not under tmux.
    pub pane: Option<String>,
    /// Whether the session can be restarted in `pane`. False without a pane, and for a pane that stopping the session would close (`tmux_panes::Placement`). Whoever restarts asks `restart_pane`, not `pane`.
    pub restartable: bool,
    /// True when the CLI wrote no session record for this process, so the row was built from `ps` alone.
    pub unrecorded: bool,
    pub started_seconds_ago: Option<u64>,
    /// The line to type into the pane to bring it back (`claude --resume <id>`). None when the CLI cannot resume or its transcript cannot be read.
    pub resume: Option<String>,
}

impl AgentSessionRow {
    /// The canonical identifier `<agent>-<conversation id>` that `harness message` takes in `--to` and writes in `from` and `to`. None when the conversation id cannot be read.
    pub fn identifier(&self) -> Option<String> {
        self.session_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(|id| crate::message::core::ids::ident(&self.agent, id))
    }

    /// The pane to restart the session in: `pane`, when it can be used for that.
    pub fn restart_pane(&self) -> Option<&str> {
        self.pane.as_deref().filter(|_| self.restartable)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "pid": self.pid,
            "agent": self.agent,
            "identifier": self.identifier(),
            "name": self.name,
            "tree": self.tree,
            "cwd": self.cwd,
            "sessionId": self.session_id,
            "role": self.role,
            "status": self.status.as_str(),
            "model": self.model,
            "contextTokens": self.context_tokens,
            "idleSeconds": self.idle_seconds,
            "statusAtMs": self.status_at_ms,
            "version": self.version,
            "self": self.is_self,
            "pane": self.pane,
            "restartable": self.restartable,
            "unrecorded": self.unrecorded,
            "startedSecondsAgo": self.started_seconds_ago,
            "resume": self.resume,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_session_row_renders_every_key_and_the_self_key_is_named_self() {
        let mut row = crate::test_support::session_row();
        row.pid = 42;
        row.name = "worker".to_string();
        row.tree = "agents-harness2".to_string();
        row.cwd = "/home/u/agents-harness2".to_string();
        row.session_id = Some("abc".to_string());
        row.status = crate::session_status::Status::Busy;
        row.model = Some("sonnet".to_string());
        row.context_tokens = Some(1200);
        row.status_at_ms = Some(5);
        row.is_self = true;
        row.pane = Some("%3".to_string());
        row.resume = Some("claude --resume x".to_string());
        let json = row.to_json();
        assert_eq!(json["self"], true);
        assert_eq!(json["pid"], 42);
        assert!(json["idleSeconds"].is_null());
        assert_eq!(json.as_object().unwrap().len(), 20);
        assert_eq!(json["identifier"], "claude-abc");
        assert_eq!(
            (json["cwd"].as_str(), json["sessionId"].as_str()),
            (Some("/home/u/agents-harness2"), Some("abc"))
        );
        assert!(json["role"].is_null());
    }
}
