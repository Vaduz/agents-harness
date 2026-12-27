//! Whether the command was typed inside Codex's sandbox.
//!
//! Inside the sandbox the process namespace is separate (about 5 processes are visible, so no ancestor is) and the tmux socket is refused (measured on codex-cli 0.166.0, `workspace-write` and `read-only`
//! alike). `CODEX_THREAD_ID` is also set outside the sandbox, so it only says that Codex is the agent; the sandbox is told by what the process can then reach
//! (→ docs/decisions/message.md#codex-の-sandbox-の中の-send-は送り箱に書いて-hook-が届ける).

/// True when Codex is the agent and either its process or the tmux server cannot be reached.
pub fn in_sandbox(codex_env: bool, agent_found: bool, tmux_reachable: bool) -> bool {
    codex_env && !(agent_found && tmux_reachable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_codex_that_cannot_reach_its_process_or_tmux_is_in_the_sandbox() {
        // (CODEX_THREAD_ID set, agent found above the command, tmux reached, inside)
        let rows = [
            (true, false, false, true),
            (true, false, true, true),
            (true, true, false, true),
            (true, true, true, false),
            (false, false, false, false),
            (false, true, true, false),
        ];
        for (codex_env, found, tmux, inside) in rows {
            assert_eq!(in_sandbox(codex_env, found, tmux), inside, "{codex_env} {found} {tmux}");
        }
    }
}
