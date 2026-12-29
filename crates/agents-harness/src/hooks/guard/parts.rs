//! What a refusal says about the rest of a Bash command with several parts: the hosts stop the whole command, so nothing
//! of it ran, and a reader who only repairs the refused part leaves the others undone (→
//! docs/decisions/guard.md#複数の部分があるコマンドの拒否はどの部分も実行されていないと言う).

use super::common::{self, Decision};
use crate::msg;

/// Adds the sentence, on a line of its own (a reason may end in text quoted from the command), when `command` (already through `command_text`) has two or more parts. The parts are
/// those before `common::peel`, so that an assignment counts (`MSG=x; git commit -m "$MSG"`).
pub fn note(decision: Decision, command: &str) -> Decision {
    if common::segments(command).len() < 2 {
        return decision;
    }
    match decision {
        Decision::Deny(reason) => Decision::Deny(msg!(
            "guard.parts.denied",
            "{reason}\nこのコマンドは、どの部分も実行されていない（止めた部分より前の部分も含む）。必要な部分は、もう一度実行する。",
            reason = reason
        )),
        // Approving runs the whole command, so the sentence is conditional.
        Decision::Ask(reason) => Decision::Ask(msg!(
            "guard.parts.asked",
            "{reason}\n承認されなければ、このコマンドはどの部分も実行されない。",
            reason = reason
        )),
    }
}
