//! Whether the agent sessions in a clone allow a phase to run there (→ docs/decisions/phases.md#動いているセッションがある-clone-では回さない).
//!
//! A command of a phase may delete what a build uses, so it must not run in a clone where an agent could be building. The sessions are read by the caller (`harness sessions`' reader); this only decides.

use super::spec::Phase;
use crate::msg;
use crate::session_status::Status;

/// What a phase asks of the sessions in the clone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// Nothing: the caller has just made sure there is no agent (the pane was closed).
    Free,
    /// No session at all.
    Empty,
    /// Every session is idle: nobody is building.
    Idle,
    /// No session other than the one that runs this (the session that is starting).
    OnlyThisOne,
}

impl Guard {
    /// The name `harness phases list --json` gives it.
    pub fn name(self) -> &'static str {
        match self {
            Guard::Free => "free",
            Guard::Empty => "empty",
            Guard::Idle => "idle",
            Guard::OnlyThisOne => "only_this_one",
        }
    }

    /// What it asks, in a sentence.
    pub fn text(self) -> String {
        match self {
            Guard::Free => msg!(
                "phases.guard_free_text",
                "セッションの確認はしない（ペインを閉じた後に実行する）"
            ),
            Guard::Empty => msg!(
                "phases.guard_empty_text",
                "その clone にエージェントのセッションが無いときだけ実行する"
            ),
            Guard::Idle => msg!(
                "phases.guard_idle_text",
                "その clone のセッションがすべて idle のときだけ実行する"
            ),
            Guard::OnlyThisOne => msg!(
                "phases.guard_only_text",
                "始まるセッションのほかに、その clone にセッションが無いときだけ実行する"
            ),
        }
    }
}

/// The guard of a phase.
pub fn guard_of(phase: Phase) -> Guard {
    match phase {
        Phase::WorkerAdd => Guard::Empty,
        Phase::WorkerRemove => Guard::Free,
        Phase::TaskAccept => Guard::Idle,
        Phase::SessionStart => Guard::OnlyThisOne,
    }
}

/// An agent session whose working directory is in the clone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub pid: u32,
    /// busy / idle / waiting / `?` …
    pub status: Status,
    /// The session that runs this command.
    pub is_self: bool,
}

/// Ok when the sessions allow the phase to run, or the reason it does not run.
pub fn judge(guard: Guard, sessions: &[Seen]) -> Result<(), String> {
    match guard {
        Guard::Free => Ok(()),
        Guard::Empty if sessions.is_empty() => Ok(()),
        Guard::Empty => Err(msg!(
            "phases.guard_occupied",
            "この clone に、エージェントのセッションが {count} 個ある",
            count = sessions.len()
        )),
        Guard::Idle => match sessions.iter().find(|seen| !seen.status.is_idle()) {
            None => Ok(()),
            Some(seen) => Err(msg!(
                "phases.guard_not_idle",
                "この clone のセッション（pid {pid}）の状態が {status} で、idle と確認できない",
                pid = seen.pid,
                status = seen.status
            )),
        },
        Guard::OnlyThisOne => {
            let others = sessions.iter().filter(|seen| !seen.is_self).count();
            if others == 0 {
                Ok(())
            } else {
                Err(msg!(
                    "phases.guard_others",
                    "この clone に、始まるセッションのほかに、エージェントのセッションが {count} 個ある",
                    count = others
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests;
