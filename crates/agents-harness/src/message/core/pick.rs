//! The one session out of the candidates a name points at, or the reason there is none: the stops (none, several, oneself, no pane) that `--to`, `harness tasks report`, the delivery of the outbox, and the notices of the watch share
//! (→ docs/decisions/architecture.md#セッションの状態は型で持ちorganizer-のセッションを選ぶ規則は-1-つにする).
//!
//! What a stop is worded as is the caller's: each path has its own sentences, since each names a different thing it looked for.

use super::target::Peer;

/// What to do when there are several candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Many {
    /// Stop and list them. A message to be sent once is not sent to a session picked by chance.
    Stop,
    /// Take the first. For a notice that is sent once and that a stop would push to the next pass (the notices of the watch).
    TakeFirst,
}

/// Whether the chosen session must have a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// A pane to type the notice into is required, as `harness message` requires of a target it resolves.
    Required,
    /// Not needed: the message is written as pending and the target's Stop hook delivers it, pane or not (the notices of the watch, which are stored first and typed only when the pane can be reached).
    NotNeeded,
}

/// Why no session is chosen.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop<'a> {
    /// No candidate.
    None,
    /// Several candidates (only with `Many::Stop`).
    Several(Vec<&'a Peer>),
    /// The candidate is the sender itself.
    Sender(&'a Peer),
    /// The candidate has no pane to type into (outside tmux, or on another tmux server), where one is required.
    NoPane(&'a Peer),
}

/// The chosen session, and how many candidates there were (more than 1 only with `Many::TakeFirst`).
#[derive(Debug, PartialEq, Eq)]
pub struct Chosen<'a> {
    pub peer: &'a Peer,
    pub among: usize,
}

/// The session to tell out of `found`. `me` is the sender's identifier: a session does not tell itself (`None` for a sender that is not a session, the watch). The order of the stops is the order they are checked in: the number of
/// candidates, then oneself, then the pane (only where `pane` requires one).
pub fn pick<'a>(found: Vec<&'a Peer>, me: Option<&str>, many: Many, pane: Pane) -> Result<Chosen<'a>, Stop<'a>> {
    let among = found.len();
    let peer = match (found.as_slice(), many) {
        ([], _) => return Err(Stop::None),
        ([one], _) => *one,
        (_, Many::TakeFirst) => found[0],
        (_, Many::Stop) => return Err(Stop::Several(found)),
    };
    if me == Some(peer.ident.as_str()) {
        return Err(Stop::Sender(peer));
    }
    if pane == Pane::Required && peer.pane.is_none() {
        return Err(Stop::NoPane(peer));
    }
    Ok(Chosen { peer, among })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_status::Status;

    fn peer(ident: &str, pane: Option<&str>) -> Peer {
        Peer {
            ident: ident.to_string(),
            agent: "claude".to_string(),
            session_id: ident.to_string(),
            pid: 1,
            pane: pane.map(str::to_string),
            tmux_session: None,
            role: None,
            cwd: "/w".to_string(),
            status: Status::Idle,
            status_at_ms: None,
        }
    }

    #[test]
    fn the_candidates_give_one_session_or_the_reason_they_do_not() {
        let (a, b, bare) = (peer("a", Some("%1")), peer("b", Some("%2")), peer("c", None));
        let (stop, first, need, free) = (Many::Stop, Many::TakeFirst, Pane::Required, Pane::NotNeeded);
        // Passing: one candidate (the sender being someone else, or not a session); several, when the first is to be taken; a session with no pane where none is needed.
        assert_eq!(pick(vec![&a], Some("z"), stop, need), Ok(Chosen { peer: &a, among: 1 }));
        assert_eq!(pick(vec![&a], None, stop, need), Ok(Chosen { peer: &a, among: 1 }));
        assert_eq!(pick(vec![&a, &b], None, first, need), Ok(Chosen { peer: &a, among: 2 }));
        assert_eq!(
            pick(vec![&bare], None, first, free),
            Ok(Chosen { peer: &bare, among: 1 })
        );
        // Failing: none, several to stop on, oneself, no pane where one is required (also when it is the first of several).
        assert_eq!(pick(vec![], None, stop, need), Err(Stop::None));
        assert_eq!(pick(vec![], None, first, free), Err(Stop::None));
        assert_eq!(
            pick(vec![&a, &b], Some("z"), stop, free),
            Err(Stop::Several(vec![&a, &b]))
        );
        assert_eq!(pick(vec![&a], Some("a"), stop, need), Err(Stop::Sender(&a)));
        assert_eq!(pick(vec![&a, &b], Some("a"), first, free), Err(Stop::Sender(&a)));
        assert_eq!(pick(vec![&bare], None, stop, need), Err(Stop::NoPane(&bare)));
        assert_eq!(pick(vec![&bare, &a], None, first, need), Err(Stop::NoPane(&bare)));
    }
}
