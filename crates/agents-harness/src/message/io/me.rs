//! Who is running the command: the agent above it, its identifier, and whether it is inside Codex's sandbox.
//!
//! The agent is found the way `harness restart` finds it (`own_agent::own_agent`: the first `claude` or `codex` among the parents, a shared Codex daemon read over to the pane's terminal), and its row in the
//! sessions list gives the identifier. `--from` does not exist: the sender is whatever the processes say, so one session cannot send in another's name. Where the processes cannot be seen (inside
//! Codex's sandbox, and on an OS with no `/proc`) the conversation id in the environment (`CODEX_THREAD_ID`, `CLAUDE_CODE_SESSION_ID`) names the sender, which is enough for `read` and `list`
//! and for the outbox (→ docs/decisions/message.md#送り手は-harness-がプロセスから決め-from-フラグは置かない).

use crate::agent_process::AGENTS;
use crate::launch::{CLAUDE, CODEX};
use crate::message::core::ids::ident;
use crate::message::core::sandbox::in_sandbox;
use crate::message::core::target::Me;
use crate::message::core::target::Peer;
use crate::message::io::pane::pane_sessions;
use crate::msg;
use crate::own_agent::{OwnAgent, Terminal, own_agent, sandbox_hint, session_env, with_hint};
use crate::process::tmux::Unanswered;

use super::pane::reachable;

/// The sender.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sender {
    pub ident: String,
    /// The pane the command was typed in, when it is in tmux.
    pub pane: Option<String>,
    /// True when the command is inside Codex's sandbox.
    pub sandboxed: bool,
}

impl Sender {
    /// The sender as the one that names a target: the identifier and the tmux session of its pane.
    pub fn me(&self) -> Result<Me, Unanswered> {
        let tmux_session = match self.pane.as_ref() {
            Some(pane) => pane_sessions()?.get(pane).cloned(),
            None => None,
        };
        Ok(Me {
            ident: self.ident.clone(),
            tmux_session,
        })
    }
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// The pane of this command, when `TMUX` and `TMUX_PANE` are both set.
fn own_pane() -> Option<String> {
    let pane = env("TMUX_PANE");
    (!pane.is_empty() && !env("TMUX").is_empty()).then_some(pane)
}

/// The identifier the environment names (`get` reads a variable), preferring the agent the processes found. None when the environment names none.
fn ident_from(agent: Option<&str>, get: &dyn Fn(&str) -> String) -> Option<String> {
    let named = |agent: &str| {
        Some(get(session_env(agent)))
            .filter(|id| !id.is_empty())
            .map(|id| ident(agent, &id))
    };
    match agent {
        Some(agent) => named(agent),
        None => named(CODEX).or_else(|| named(CLAUDE)),
    }
}

/// The reason the sender cannot be decided.
fn unknown_sender() -> String {
    with_hint(
        msg!(
            "message.no_sender",
            "送り手を決められない（親のプロセスに {agents} が無く、環境にも会話の id が無い）。セッションの中の Bash で実行する",
            agents = AGENTS.join(&msg!("restart.nor", " も "))
        ),
        sandbox_hint(),
    )
}

/// The sender of this command, with `peers` (the live sessions) as the source of identifiers. The reason if there is none.
pub fn sender(peers: &[Peer]) -> Result<Sender, String> {
    let pane = own_pane();
    let own: Option<OwnAgent> = own_agent(pane.as_deref().unwrap_or(""));
    let codex_env = !env(session_env(CODEX)).is_empty();
    let sandboxed = in_sandbox(codex_env, own.is_some(), pane.is_some() && reachable());
    // A daemon whose terminal was not found, or not looked for, is not the session: the environment names it then.
    let found = own.filter(|own| own.terminal == Terminal::Own);
    let by_pid = found
        .as_ref()
        .and_then(|own| peers.iter().find(|peer| i64::from(peer.pid) == own.pid))
        .map(|peer| peer.ident.clone());
    let ident = by_pid
        .or_else(|| ident_from(found.as_ref().map(|own| own.agent), &env))
        .ok_or_else(unknown_sender)?;
    Ok(Sender { ident, pane, sandboxed })
}

/// Who is reading, for `read` and `list`: the same as `sender`, without the sessions list (so it also works where the processes cannot be listed).
pub fn reader(peers: &[Peer]) -> Result<String, String> {
    sender(peers).map(|sender| sender.ident)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_names_the_sender_by_the_agent_found_or_by_codex_first() {
        // (variables set, the agent the processes found) → the identifier. Codex is looked at first when no agent was found.
        let get = |codex: &'static str, claude: &'static str| {
            move |name: &str| match name {
                "CODEX_THREAD_ID" => codex.to_string(),
                "CLAUDE_CODE_SESSION_ID" => claude.to_string(),
                _ => String::new(),
            }
        };
        let both = get("019a", "a81b");
        assert_eq!(ident_from(Some("claude"), &both), Some("claude-a81b".to_string()));
        assert_eq!(ident_from(Some("codex"), &both), Some("codex-019a".to_string()));
        assert_eq!(ident_from(None, &both), Some("codex-019a".to_string()));
        let claude_only = get("", "a81b");
        assert_eq!(ident_from(None, &claude_only), Some("claude-a81b".to_string()));
        assert_eq!(ident_from(Some("codex"), &claude_only), None);
        assert_eq!(ident_from(None, &get("", "")), None);
    }
}
