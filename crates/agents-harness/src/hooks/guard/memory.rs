//! Blocks writes to the agent's memory location (→
//! src/agents_harness/docs/agent-rules.md#知識はリポジトリに置く).
//!
//! The rule itself is "do not use the agent's memory feature". An environment-local location is outside the
//! repository, so neither hooks, pre-commit, nor the document checks look at it. If writing there were possible,
//! "knowledge that can be read only from that environment and that nobody checks" would arise, and the decisions of
//! agents that have memory and agents that do not would diverge (this is exactly the background of that rule). Because
//! the rule loses to instructions on the system prompt side, it is closed off at the entrance, not in a document. Only
//! for Claude Code is the feature itself turned off (autoMemoryEnabled: false in .claude/settings.json; user decision,
//! 2026-08-19). This decision is kept regardless. That setting is specific to the Claude Code host, and does not work
//! for the memory of Codex / Gemini / Cursor or for other hosts that do not read the setting.
//!
//! If only Bash were looked at, the same forbidden forms would pass through the tools, so the write target of Write /
//! Edit tools and the header of Codex's apply_patch are also looked at.
//!
//! A segment whose write targets are all inside the scratch area (`SCRATCH_DIRS`) is excluded from this decision (user
//! decision, 2026-09-20). It had been blocked in cases such as quoting in an audit, where the memory path appears as
//! data and the destination is inside the scratch area. The rule that blocks writing to memory itself is unchanged: if
//! the destination is the memory path, it is denied as before. When `SCRATCH_DIRS` is empty, the relaxation does not
//! take effect.

use std::sync::OnceLock;

use regex::Regex;

use super::common::Guard;
use super::protected::{Protected, READ_ONLY_COMMANDS, redirect_targets, writes_directly};
use crate::msg;

/// The path of the memory location. The tail is delimited by the end or one character other than `[\w.-]` (the regex
/// has no negative lookahead, so the next one character is used. Only whether it matches is looked at, so the answer
/// is the same).
fn agent_memory() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:^|/)\.(?:claude|codex|gemini|cursor)/(?:[^/\s]+/)*(?:memory|MEMORY\.md)(?:$|[^\w.-])").unwrap()
    })
}

/// Commands added to `READ_ONLY_COMMANDS` that may touch the memory path (cleanup is not blocked).
const MEMORY_CLEANUP: &[&str] = &["rm", "rmdir"];

fn memory_reason(guard: &Guard) -> String {
    let place = match guard.entry("DOCS", "memory") {
        Some(found) if found.truthy() => {
            msg!(
                "guard.memory.place",
                "覚えておくべきことは {place} に書いて commit すること。",
                place = found.python_str()
            )
        }
        _ => String::new(),
    };
    msg!(
        "guard.memory.reason",
        "エージェントのメモリ機能は使わない（知識はリポジトリに置く）。環境ローカルな保存先はリポジトリ外なので hook も pre-commit も\
         検査も見ず、その環境からしか読めない知識が残って、メモリを持つエージェントと持たないエージェントで判断が食い違う。{place}",
        place = place
    )
}

/// Whether the destination points inside the scratch area (judged only by the first component of the relative path).
fn under_scratch(target: &str, roots: &[String]) -> bool {
    if target.starts_with('/') || target.starts_with('~') || target.split('/').any(|part| part == "..") {
        return false;
    }
    roots.iter().any(|root| target.split('/').next() == Some(root.as_str()))
}

/// Whether all the write targets of this segment are inside the scratch area. Always false when `SCRATCH_DIRS` is
/// empty.
fn writes_only_to_scratch(guard: &Guard, seg: &[String]) -> bool {
    let roots = guard.strs("SCRATCH_DIRS");
    if guard.texts("SCRATCH_DIRS").is_empty() {
        return false;
    }
    let targets = redirect_targets(seg);
    !targets.is_empty() && targets.iter().all(|target| under_scratch(target, &roots))
}

/// Whether a segment that touches the memory path only reads or deletes.
fn memory_read_only(seg: &[String]) -> bool {
    !writes_directly(seg, agent_memory())
        && (READ_ONLY_COMMANDS.contains(&seg[0].as_str()) || MEMORY_CLEANUP.contains(&seg[0].as_str()))
}

/// The decision that blocks writes to the memory location (reading or deleting only is passed through).
pub struct AgentMemory;

impl Protected for AgentMemory {
    fn path(&self) -> &'static Regex {
        agent_memory()
    }

    fn reason(&self, guard: &Guard) -> String {
        memory_reason(guard)
    }

    fn blocks(&self, guard: &Guard, seg: &[String]) -> bool {
        !(memory_read_only(seg) || writes_only_to_scratch(guard, seg))
    }

    /// Deletion is cleanup, so it is allowed.
    fn delete_is_write(&self) -> bool {
        false
    }
}
