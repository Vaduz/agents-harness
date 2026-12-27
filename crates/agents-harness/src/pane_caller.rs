//! The side that ran a command that works on other panes (`restart`, `workers`, `stop`): the pane it was typed in, the agent above it, and the check that it is an Organizer.
//! The steps and the judgement are here once; each command keeps its own sentence, and `stop` keeps its own order of steps (→ docs/decisions/restart.md#呼び手の確認と計画の組み立ては-1-か所に置く).

use crate::msg;
use crate::own_agent::{Running, find_running, require_in_pane};
use crate::role::ORGANIZER;
use crate::tmux_server::require_same_server;

/// The agent above this process in `pane`, when `pane` is on the tmux server this process came from and the agent is in it: the steps after `current_pane` that `restart` and `workers` take, in this order.
pub(crate) fn from_pane(pane: String) -> Result<Running, String> {
    require_same_server()?;
    let running = find_running(pane)?;
    require_in_pane(&running)?;
    Ok(running)
}

/// The reason to stop if the side that ran the command (`caller_role`) is not an Organizer. The judgement is here once; `refusal` is the sentence of the command that asks.
pub(crate) fn require_organizer(caller_role: &str, refusal: impl FnOnce() -> String) -> Result<(), String> {
    if caller_role == ORGANIZER {
        Ok(())
    } else {
        Err(refusal())
    }
}

/// The word for "absent", for the reasons that name a value that may not exist.
pub(crate) fn absent() -> String {
    msg!("restart.absent", "無い")
}

/// `value`, or the word for "absent" if it is empty.
pub(crate) fn shown(value: &str) -> String {
    if value.is_empty() { absent() } else { value.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_names_an_absent_value() {
        assert_eq!(shown("worker"), "worker");
        assert_eq!(shown(""), absent());
    }

    #[test]
    fn only_the_organizer_passes_and_the_sentence_is_the_askers() {
        assert_eq!(require_organizer(ORGANIZER, || unreachable!("not asked")), Ok(()));
        // Failing examples: a Worker, an unknown role and no role.
        for role in ["worker", "other", ""] {
            assert_eq!(
                require_organizer(role, || format!("refused {role}")),
                Err(format!("refused {role}"))
            );
        }
    }
}
