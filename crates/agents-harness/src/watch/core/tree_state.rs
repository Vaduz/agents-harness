//! The decisions of the clone group that follow from state alone: not repeating a message, and whether an agent is working in the clone. Pure.

use std::path::Path;

use super::types::session::AgentSessionRow;

/// Remembers what was already said, so the same state is not announced every tick. Repeating the same five lines every minute buries
/// **the next thing that actually changes**. It remembers only the last key: a different one is fresh again, and the same one stays quiet until `clear`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaidOnce {
    last: String,
}

impl SaidOnce {
    pub fn new() -> SaidOnce {
        SaidOnce::default()
    }

    /// True when this has not been said yet, and records that it now has been.
    pub fn fresh(&mut self, key: &str) -> bool {
        if self.last == key {
            return false;
        }
        self.last = key.to_string();
        true
    }

    pub fn clear(&mut self) {
        self.last.clear();
    }
}

/// Whether the clone may be pulled into, as far as the agent sessions of this machine say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Occupancy {
    /// No agent has this clone as its working directory.
    Clear,
    /// The sessions have not been read yet (`None`). **Not clear**: a merge into a clone an agent is editing is the thing this exists to prevent, so nothing is pulled until the
    /// list has been read.
    Unread,
    /// These sessions work in the clone and are not allowed to (see `occupancy`).
    Occupied(Vec<Occupant>),
}

/// An agent session that keeps a pull out of a clone: who it is, where it works, and its role (`AGENT_ROLE`; None when the session does not carry one or it cannot be read).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occupant {
    pub agent: String,
    pub pid: u32,
    pub cwd: String,
    pub role: Option<String>,
}

/// The agent sessions whose working directory is this clone (or a directory under it) and that do not allow the pull, from the same list the panel shows (so the list and the
/// refusal cannot disagree). A session in a sibling directory whose name merely starts the same (`/work/app2` for the root `/work/app`) is not in the clone.
///
/// A session whose role is one of `allow_roles` (`[watch] pull_allow_roles`) allows it; with `allow_roles` empty (the default) none does. **A session without a readable role
/// never allows it**, whatever `allow_roles` holds: it may be a Worker started by hand, and the merge must not change the files it is editing on a guess.
pub fn occupancy(sessions: Option<&[AgentSessionRow]>, root: &str, allow_roles: &[String]) -> Occupancy {
    let Some(sessions) = sessions else {
        return Occupancy::Unread;
    };
    let inside: Vec<Occupant> = sessions
        .iter()
        .filter(|session| crate::worker_clone::inside(Path::new(&session.cwd), Path::new(root)))
        .filter(|session| {
            !session
                .role
                .as_deref()
                .is_some_and(|role| allow_roles.iter().any(|allowed| allowed == role))
        })
        .map(|session| Occupant {
            agent: session.agent.clone(),
            pid: session.pid,
            cwd: session.cwd.clone(),
            role: session.role.clone(),
        })
        .collect();
    if inside.is_empty() {
        Occupancy::Clear
    } else {
        Occupancy::Occupied(inside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(agent: &str, pid: u32, cwd: &str) -> AgentSessionRow {
        let mut row = crate::test_support::session_row();
        row.pid = pid;
        row.agent = agent.to_string();
        row.name = "x".to_string();
        row.tree = cwd.rsplit('/').next().unwrap_or("").to_string();
        row.cwd = cwd.to_string();
        row
    }

    #[test]
    fn a_message_is_said_once_until_something_else_is_said_or_it_is_cleared() {
        let mut said = SaidOnce::new();
        assert!(said.fresh("refuse:abc"));
        assert!(!said.fresh("refuse:abc"), "the same state stays quiet");
        assert!(said.fresh("refuse:def"), "another state is news");
        assert!(said.fresh("refuse:abc"), "only the last key is remembered");
        said.clear();
        assert!(said.fresh("refuse:abc"), "cleared: it may be said again");
    }

    #[test]
    fn an_agent_in_the_tree_or_under_it_occupies_it_and_a_neighbour_does_not() {
        let sessions = vec![
            session("claude", 10, "/work/app"),
            session("codex", 11, "/work/app/crates/x"),
            session("claude", 12, "/work/app2"),
            session("claude", 13, "/elsewhere"),
        ];
        let root = "/work/app";
        assert_eq!(
            occupancy(Some(&sessions), root, &[]),
            Occupancy::Occupied(vec![
                occupant("claude", 10, "/work/app", None),
                occupant("codex", 11, "/work/app/crates/x", None),
            ])
        );
        // Passing examples: no sessions at all, and only neighbours. Failing example: the sessions are not read yet, which is not clear.
        assert_eq!(occupancy(Some(&[]), root, &[]), Occupancy::Clear);
        assert_eq!(occupancy(Some(&sessions[2..]), root, &[]), Occupancy::Clear);
        assert_eq!(occupancy(None, root, &[]), Occupancy::Unread);
        // A trailing slash on either side does not change the answer.
        assert_eq!(
            occupancy(Some(&sessions[..1]), "/work/app/", &[]),
            occupancy(Some(&sessions[..1]), root, &[])
        );
    }

    fn with_role(role: Option<&str>, mut row: AgentSessionRow) -> AgentSessionRow {
        row.role = role.map(str::to_string);
        row
    }

    fn occupant(agent: &str, pid: u32, cwd: &str, role: Option<&str>) -> Occupant {
        Occupant {
            agent: agent.to_string(),
            pid,
            cwd: cwd.to_string(),
            role: role.map(str::to_string),
        }
    }

    fn allowing(roles: &[&str]) -> Vec<String> {
        roles.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn only_a_session_with_a_listed_role_allows_the_pull_and_the_default_allows_none() {
        let root = "/work/app";
        let organizer = with_role(Some("organizer"), session("claude", 10, "/work/app"));
        let worker = with_role(Some("worker"), session("claude", 11, "/work/app"));
        let unreadable = session("codex", 12, "/work/app/sub");
        let allow = allowing(&["organizer"]);
        // Passing examples: only an Organizer is in the clone, with the role listed; sessions of a neighbour and a far directory do not count whatever their role.
        let outside = with_role(Some("worker"), session("claude", 13, "/work/app2"));
        assert_eq!(
            occupancy(Some(std::slice::from_ref(&organizer)), root, &allow),
            Occupancy::Clear
        );
        assert_eq!(
            occupancy(Some(&[organizer.clone(), outside]), root, &allow),
            Occupancy::Clear
        );
        // Failing examples. The default (nothing listed) refuses an Organizer too, as before. A Worker next to the Organizer is named, and the Organizer is not. A session whose
        // role cannot be read is named with no role, and listing roles does not allow it. A role that is not listed refuses.
        assert_eq!(
            occupancy(Some(std::slice::from_ref(&organizer)), root, &[]),
            Occupancy::Occupied(vec![occupant("claude", 10, "/work/app", Some("organizer"))])
        );
        assert_eq!(
            occupancy(Some(&[organizer.clone(), worker.clone()]), root, &allow),
            Occupancy::Occupied(vec![occupant("claude", 11, "/work/app", Some("worker"))])
        );
        assert_eq!(
            occupancy(Some(&[organizer.clone(), unreadable]), root, &allow),
            Occupancy::Occupied(vec![occupant("codex", 12, "/work/app/sub", None)])
        );
        assert_eq!(
            occupancy(Some(std::slice::from_ref(&worker)), root, &allowing(&["reviewer"])),
            Occupancy::Occupied(vec![occupant("claude", 11, "/work/app", Some("worker"))])
        );
        // Writing `worker` is the user's choice and is honoured; the roles are compared whole, not by prefix.
        assert_eq!(
            occupancy(Some(&[worker]), root, &allowing(&["worker"])),
            Occupancy::Clear
        );
        let lookalike = with_role(Some("organizer2"), session("claude", 14, "/work/app"));
        assert!(matches!(
            occupancy(Some(&[lookalike]), root, &allow),
            Occupancy::Occupied(_)
        ));
    }
}
