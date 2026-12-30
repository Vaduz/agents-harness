//! The sentence SessionStart gives to a session that runs in a clone of the repository without a role (→ docs/decisions/hooks.md#役割の無い-pane-が-clone-で動いていることをセッションの頭で知らせる).
//!
//! A session the launcher started has the role in its environment (`AGENT_ROLE`) and has been given the role prompt. One started by hand (`claude --resume <id>` and the like) has neither, so
//! `workers add` and `workers remove` refuse it and nothing says why. It is told when all of these hold: it runs in a tmux pane (`harness restart`, which fixes it, works only there; a session in another terminal is the user's own use,
//! and the launcher makes only panes), the role is empty, and the clone is a Worker's, or the Organizer's with a Worker clone next to it (a repository that has one clone has nobody to give a role to). The role in the sentence is
//! read from the clone's place; it is a suggestion in the text, and no check of the harness uses it. `[advisory] role_notice = false` turns it off. Codex has no SessionStart wiring, so it is not told.

use std::env;
use std::path::Path;

use super::util::Advisory;
use crate::clone_place::here_of;
use crate::msg;
use crate::role;
use crate::worker_clone::Place;

/// What the hook can see of the session and its clone.
pub struct Facts {
    pub in_pane: bool,
    /// The value of the role variable, trimmed.
    pub role: String,
    pub place: Place,
    /// How many Worker clones are next to the Organizer's clone.
    pub workers: usize,
}

/// The role to suggest when the session is to be told, None when it is not.
pub fn judge(facts: &Facts) -> Option<&'static str> {
    if !facts.in_pane || !facts.role.is_empty() {
        return None;
    }
    match facts.place {
        Place::Worker { .. } => Some(role::WORKER),
        Place::Organizer if facts.workers > 0 => Some(role::ORGANIZER),
        Place::Organizer | Place::Outside => None,
    }
}

/// The sentence for the session of `root`, empty when it is not to be told. Nothing about the clone is read unless the session is in a pane and has no role.
pub fn note(advisory: &Advisory, root: &Path) -> String {
    if !advisory.cfg("ROLE_NOTICE").truthy() {
        return String::new();
    }
    let in_pane = !env::var("TMUX_PANE").unwrap_or_default().is_empty();
    let role = env::var(role::ENV).unwrap_or_default().trim().to_string();
    if !in_pane || !role.is_empty() {
        return String::new();
    }
    let here = here_of(root);
    let facts = Facts {
        in_pane,
        role,
        place: here.place.clone(),
        workers: here.numbers.len(),
    };
    if judge(&facts).is_none() {
        return String::new();
    }
    let place = match here.place {
        Place::Worker { .. } => msg!("session_start.role_place_worker", "Worker の clone"),
        _ => msg!(
            "session_start.role_place_organizer",
            "Worker の clone を隣に持つ Organizer の clone"
        ),
    };
    // The way to repair differs by role: an Organizer rebuilds its flags from the committed settings and continues the conversation, while a Worker may not use `--from-config` on its own pane, so the Organizer is asked to restart it
    // (`--worker <number>` names it by the number of its clone, which is known from the place).
    let fix = match &here.place {
        Place::Worker { number, .. } => msg!(
            "session_start.role_fix_worker",
            "ユーザに伝えて了承を得てから、Organizer に harness restart --worker {number} --resume --from-config の実行を依頼する（役割プロンプトと commit した設定のフラグを付けて、会話を続けて再起動する。\
             Worker は自分のペインを --from-config で再起動できない）",
            number = number
        ),
        _ => msg!(
            "session_start.role_fix_organizer",
            "ユーザに伝えて了承を得てから、harness restart --role organizer --resume --from-config を実行する（役割プロンプトと commit した設定のフラグを付けて、会話を続けて再起動する）"
        ),
    };
    msg!(
        "session_start.no_role",
        "このセッションのペインには役割（{env}）が無く、役割プロンプトも渡されていない（{clone} は {place}）。\
         harness workers add・harness workers remove など、役割が必要な操作は使えない。直し方: {fix}。",
        env = role::ENV,
        clone = here.name,
        place = place,
        fix = fix
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(in_pane: bool, role: &str, place: Place, workers: usize) -> Facts {
        Facts {
            in_pane,
            role: role.into(),
            place,
            workers,
        }
    }

    fn worker() -> Place {
        Place::Worker {
            number: 2,
            organizer: "repo".into(),
        }
    }

    #[test]
    fn a_pane_in_a_clone_without_a_role_is_told_with_the_role_the_place_reads_as() {
        // Failing: a Worker's clone, and an Organizer's clone with a Worker next to it, each in a pane with no role.
        assert_eq!(judge(&facts(true, "", worker(), 0)), Some("worker"));
        assert_eq!(judge(&facts(true, "", Place::Organizer, 1)), Some("organizer"));
        assert_eq!(judge(&facts(true, "", Place::Organizer, 3)), Some("organizer"));
    }

    #[test]
    fn a_session_with_a_role_outside_a_pane_or_outside_the_clones_is_not_told() {
        // Passing: the role is there; not in a tmux pane; an Organizer's clone with no Worker clone (one clone, nobody to give a role to); neither an Organizer's nor a Worker's clone.
        for (label, given) in [
            (
                "a role is there (organizer)",
                facts(true, "organizer", Place::Organizer, 1),
            ),
            ("a role is there (worker)", facts(true, "worker", worker(), 0)),
            ("outside a pane", facts(false, "", worker(), 0)),
            ("an Organizer's clone alone", facts(true, "", Place::Organizer, 0)),
            ("neither", facts(true, "", Place::Outside, 2)),
        ] {
            assert_eq!(judge(&given), None, "{label}");
        }
    }
}
