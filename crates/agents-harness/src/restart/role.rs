//! The two roles of `harness restart` (→ docs/decisions/restart.md#停止した-worker-のペインは-organizer-が-restart-で再起動する): the roles a pane can have, the role that may restart other panes and the role that is restarted,
//! and how the role of a pane to restart is decided.

use crate::msg;
use crate::role;

use super::either;
use crate::pane_caller::{require_organizer, shown};

pub(super) const ROLES: &[&str] = role::ALL;
/// The roles that can restart other panes, and the roles that are restarted.
pub(crate) const BY_ROLE: &str = role::ORGANIZER;
pub(crate) const TARGET_ROLE: &str = role::WORKER;

/// The role of the pane to restart. Decided from the value of `--role` (`given`) and the AGENT_ROLE of that agent. The error is the reason it cannot be decided.
pub(super) fn decide_role(given: Option<&str>, env_role: &str, hint: &str) -> Result<String, String> {
    if let Some(given) = given
        && !env_role.is_empty()
        && env_role != given
    {
        return Err(msg!(
            "restart.role_conflict",
            "--role {given} と、エージェントの AGENT_ROLE（{env_role}）が食い違う",
            given = given,
            env_role = env_role
        ));
    }
    let role = given.unwrap_or(env_role);
    if !ROLES.contains(&role) {
        return Err(msg!(
            "restart.role_unknown",
            "AGENT_ROLE が {roles} でない（{shown}）。{hint}",
            roles = either(ROLES),
            shown = shown(env_role),
            hint = hint
        ));
    }
    Ok(role.to_string())
}

/// The reason to stop if the side that ran the command is not an Organizer. This is judged only by the running side's AGENT_ROLE (`--role` is the role of the pane to restart).
pub(crate) fn check_caller_role(caller_role: &str) -> Result<(), String> {
    require_organizer(caller_role, || {
        msg!(
            "restart.only_by_role",
            "ほかのペインを再起動できるのは {by_role} のペインだけ（このペインの役割は {shown}）",
            by_role = BY_ROLE,
            shown = shown(caller_role)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_role_follows_the_option_and_the_environment() {
        // (value of --role, the agent's AGENT_ROLE, the role expected to be decided. If empty, it stops)
        let decide = [
            ("", "worker", "worker"),
            ("worker", "", "worker"),
            ("organizer", "", "organizer"),
            ("worker", "worker", "worker"),
            ("", "", ""),
            ("worker", "organizer", ""),
            ("", "reviewer", ""),
            ("worker", "reviewer", ""),
        ];
        for (given, env_role, want) in decide {
            let decided = decide_role(Some(given).filter(|given| !given.is_empty()), env_role, "ヒント");
            assert_eq!(
                decided.as_deref().unwrap_or(""),
                want,
                "--role {given}, AGENT_ROLE {env_role}"
            );
            assert_eq!(
                decided.is_ok(),
                !want.is_empty(),
                "--role {given}, AGENT_ROLE {env_role}"
            );
        }
        assert!(decide_role(None, "", "ヒント").unwrap_err().contains("ヒント"));
    }

    #[test]
    fn check_caller_role_lets_only_the_organizer_restart_another_pane() {
        assert!(check_caller_role(BY_ROLE).is_ok());
        for role in ["", TARGET_ROLE, "other"] {
            assert!(check_caller_role(role).is_err(), "{role:?}");
        }
    }
}
