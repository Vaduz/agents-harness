//! The agent of this pane: which agent runs above `harness restart`, the environment variable that carries its conversation id, the pane it runs in, and the reasons to stop when it cannot be
//! taken as this pane's own (a shared codex daemon, a codex outside this pane, a Codex sandbox)
//! (→ docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す).

use crate::agent_process::{AGENTS, descends, find_agent, parent_pid};
use crate::launch::CODEX;
use crate::msg;
use crate::process::tmux::{Tmux, Unanswered, here};
use crate::watch::core::sessions::codex::invocation::is_codex_app_server_command;
use crate::watch::io::processes::PsReader;
use crate::watch::io::sessions::codex::terminal_of_daemon;

/// An environment variable of this process (empty if absent. An unreadable value is read by replacing it).
pub(crate) fn env(name: &str) -> String {
    std::env::var_os(name).map_or(String::new(), |value| value.to_string_lossy().to_string())
}

/// Agent → the environment variable that passes the conversation id to the child. For claude, CLAUDE_CODE_SESSION_ID.
const SESSION_ENV: &str = "CLAUDE_CODE_SESSION_ID";
/// For codex, CODEX_THREAD_ID (measured on codex-cli 0.157.1. CODEX_SESSION_ID has the same value).
const CODEX_SESSION_ENV: &str = "CODEX_THREAD_ID";

/// Agent → the environment variable that passes the conversation id to the child.
pub(crate) fn session_env(agent: &str) -> &'static str {
    if agent == CODEX { CODEX_SESSION_ENV } else { SESSION_ENV }
}

/// The sentence added to the reason for stopping when it looks like the command was run from inside Codex's sandbox. None otherwise.
pub(crate) fn sandbox_hint() -> Option<String> {
    if env(CODEX_SESSION_ENV).is_empty() {
        return None;
    }
    Some(msg!(
        "restart.sandbox_hint",
        "Codex の sandbox の中で実行した場合、sandbox はプロセスの名前空間を分け、tmux のソケットにも接続できない（codex-cli 0.157.1 で実測）。承認を求めて、sandbox の外で実行する"
    ))
}

/// `text` with the sandbox hint added, if there is one.
pub(crate) fn with_hint(text: String, hint: Option<String>) -> String {
    match hint {
        Some(hint) => msg!("restart.with_hint", "{text}。{hint}", text = text, hint = hint),
        None => text,
    }
}

/// The agent of this pane that the command belongs to: its pid, its name, and whether it is a shared daemon that could not be
/// read over to a terminal.
pub(crate) struct OwnAgent {
    pub(crate) pid: i64,
    pub(crate) agent: &'static str,
    pub(crate) terminal: Terminal,
}

/// Whether the agent found is the pane's own, or a shared Codex daemon that could not be read over to the pane's terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Terminal {
    Own,
    SharedDaemon,
    /// A daemon was found, and tmux did not say which shell the pane has, so the terminal was not looked for.
    Unasked(Unanswered),
}

/// Finds the agent of this pane that the command belongs to. `find_agent` walks up the parents, and with codex-cli 0.162.1 a command run for a
/// terminal that uses a `codex app-server` daemon has the daemon above it and the terminal nowhere (measured 2026-10-16), so the first `codex` found is the daemon, whose pid, argv and start time are not the pane's. Then the terminal
/// of this pane that talks to the daemon is taken instead (`terminal_of_daemon`: one terminal below the pane's shell, joined by the unix socket). `daemon` is true when a daemon is left because no such terminal was found.
pub(crate) fn own_agent(pane: &str) -> Option<OwnAgent> {
    let (pid, agent) = find_agent(parent_pid())?;
    if agent != CODEX {
        return Some(OwnAgent {
            pid,
            agent,
            terminal: Terminal::Own,
        });
    }
    let snapshot = PsReader::new().snapshot();
    let daemon = u32::try_from(pid).ok().filter(|pid| {
        snapshot
            .procs
            .iter()
            .any(|proc| proc.pid == *pid && is_codex_app_server_command(&proc.command))
    });
    let Some(daemon) = daemon else {
        return Some(OwnAgent {
            pid,
            agent,
            terminal: Terminal::Own,
        });
    };
    let root = match here().pane_pid(pane) {
        Ok(root) => root,
        Err(unanswered) => {
            return Some(OwnAgent {
                pid,
                agent,
                terminal: Terminal::Unasked(unanswered),
            });
        }
    };
    let terminal = root
        .and_then(|root| u32::try_from(root).ok())
        .and_then(|root| terminal_of_daemon(&snapshot.procs, daemon, root));
    match terminal {
        Some(terminal) => Some(OwnAgent {
            pid: i64::from(terminal),
            agent,
            terminal: Terminal::Own,
        }),
        None => Some(OwnAgent {
            pid,
            agent,
            terminal: Terminal::SharedDaemon,
        }),
    }
}

/// The pane `harness restart` was run in and the agent found above it.
pub(crate) struct Running {
    pub(crate) pane: String,
    pub(crate) pid: i64,
    pub(crate) agent: &'static str,
    pub(crate) daemon: bool,
}

/// The pane of this process. The reason to stop if not inside a tmux pane.
pub(crate) fn current_pane() -> Result<String, String> {
    let pane = env("TMUX_PANE");
    if pane.is_empty() || env("TMUX").is_empty() {
        return Err(msg!(
            "restart.not_in_pane",
            "tmux のペインの中ではない（TMUX_PANE が無い）。harness start で起動したペインから実行する"
        ));
    }
    Ok(pane)
}

/// Why there is no agent to work with: none above this process, or tmux did not say enough to find it. A caller that goes on without an agent goes on only for the first.
pub(crate) enum NoRunning {
    Agent(String),
    Tmux(Unanswered),
}

impl From<NoRunning> for String {
    fn from(why: NoRunning) -> String {
        match why {
            NoRunning::Agent(reason) => reason,
            NoRunning::Tmux(unanswered) => with_hint(unanswered.into(), sandbox_hint()),
        }
    }
}

/// The agent above this process in `pane`. The reason to stop if there is none (with the sandbox hint if it looks like Codex's sandbox).
pub(crate) fn find_running(pane: String) -> Result<Running, NoRunning> {
    let Some(OwnAgent { pid, agent, terminal }) = own_agent(&pane) else {
        let text = msg!(
            "restart.no_agent",
            "親プロセスをたどっても {agents} が無い。セッションの中の Bash から実行する",
            agents = AGENTS.join(&msg!("restart.nor", " も "))
        );
        return Err(NoRunning::Agent(with_hint(text, sandbox_hint())));
    };
    let daemon = match terminal {
        Terminal::Own => false,
        Terminal::SharedDaemon => true,
        Terminal::Unasked(unanswered) => return Err(NoRunning::Tmux(unanswered)),
    };
    Ok(Running {
        pane,
        pid,
        agent,
        daemon,
    })
}

/// The reason to stop if the codex found is not the pane's own terminal codex. The shared daemon of codex also claims "codex", so its
/// argv is not reused. `daemon` is whether it was left as the daemon.
pub(crate) fn check_codex(running: &Running) -> Result<(), String> {
    if running.agent == CODEX && running.daemon {
        return Err(msg!(
            "restart.codex_daemon",
            "見つかった codex（pid {pid}）は共有の daemon（app-server）で、このペイン（{pane}）のターミナルの codex を特定できない（ペインのシェルの下で、この daemon に接続するターミナルがちょうど 1 つではない）。ターミナルの codex の Bash から実行する",
            pid = running.pid,
            pane = running.pane
        ));
    }
    Ok(())
}

/// The reason to stop if the agent found is not in the pane `TMUX_PANE` names on the server `TMUX` reaches. `owner` is the pid of that pane's shell (None if the pane cannot be read),
/// and `below(pid, owner)` is whether `pid` is below it. The pane id of `TMUX_PANE` is only unique per server, so an agent in another server's pane with the same id
/// is not this pane. A shared daemon is left to `check_codex`, which gives the reason for it.
pub(crate) fn check_in_pane(
    running: &Running,
    owner: Option<i64>,
    below: impl FnOnce(i64, i64) -> bool,
) -> Result<(), String> {
    if running.daemon || owner.is_some_and(|owner| owner == running.pid || below(running.pid, owner)) {
        return Ok(());
    }
    Err(msg!(
        "restart.agent_outside",
        "見つかった {agent}（pid {pid}）は、このペイン（TMUX のソケットのサーバの {pane}）の中に無い。ペインの中の {agent} の Bash から実行する",
        agent = running.agent,
        pid = running.pid,
        pane = running.pane
    ))
}

/// `check_in_pane` against the tmux this process reaches.
pub(crate) fn require_in_pane(running: &Running) -> Result<(), String> {
    require_in_pane_on(&here(), running)
}

/// `require_in_pane`, asking `tmux`. A tmux that does not answer stops it: the agent is not said to be outside the pane.
pub(crate) fn require_in_pane_on(tmux: &Tmux, running: &Running) -> Result<(), String> {
    if running.daemon {
        return Ok(());
    }
    check_in_pane(running, tmux.pane_pid(&running.pane)?, descends)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::CLAUDE;

    #[test]
    fn the_sandbox_hint_is_added_only_when_there_is_one() {
        assert_eq!(with_hint("止めた".to_string(), None), "止めた");
        let text = with_hint("止めた".to_string(), Some("ヒント".to_string()));
        assert!(text.contains("止めた") && text.contains("ヒント"), "{text}");
    }

    fn running(agent: &'static str, daemon: bool) -> Running {
        Running {
            pane: "%3".to_string(),
            pid: 100,
            agent,
            daemon,
        }
    }

    #[test]
    fn check_codex_stops_only_for_a_daemon() {
        assert!(check_codex(&running(CLAUDE, true)).is_ok());
        assert!(check_codex(&running(CODEX, true)).is_err());
        assert!(check_codex(&running(CODEX, false)).is_ok());
    }

    #[test]
    fn check_in_pane_stops_for_an_agent_outside_the_pane_of_either_agent() {
        // (agent, shell pid of the pane, whether the agent is below it, stops)
        let rows: &[(&str, Option<i64>, bool, bool)] = &[
            // Failing: the same pane id on another server holds another agent, or the pane cannot be read.
            (CLAUDE, Some(50), false, true),
            (CODEX, Some(50), false, true),
            (CLAUDE, None, true, true),
            (CODEX, None, true, true),
            // Passing: in the pane, or the pane's own process (the agent started directly as the pane's command).
            (CLAUDE, Some(50), true, false),
            (CODEX, Some(50), true, false),
            (CLAUDE, Some(100), false, false),
        ];
        for (agent, owner, below, stops) in rows {
            let got = check_in_pane(&running(agent, false), *owner, |_, _| *below);
            assert_eq!(got.is_err(), *stops, "{agent} {owner:?} {below}: {got:?}");
        }
        // A daemon is left to check_codex without asking tmux.
        assert!(check_in_pane(&running(CODEX, true), None, |_, _| unreachable!()).is_ok());
    }
}
