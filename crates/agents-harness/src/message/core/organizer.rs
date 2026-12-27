//! Which live session is the Organizer of a repository, for everything that tells it something: `harness tasks report`, the delivery of the outbox, the notices of the watch, and `harness message send --to organizer`. The candidates
//! differ by `Scope`; the choice among them is one function, `choose` (→ docs/decisions/architecture.md#セッションの状態は型で持ちorganizer-のセッションを選ぶ規則は-1-つにする).
//!
//! A pane started by hand has no role, so `--to organizer` (the session with the role `organizer` in the sender's tmux session) does not find it. The tasks name the session by the clone instead: among the live sessions inside the
//! Organizer's clone, those with the role `organizer` come first, and when there are none, those that run at the root of the clone
//! (→ docs/decisions/tasks.md#report-の宛先と-watch-の知らせの宛先はorganizer-の-clone-の中のセッションで決める).

use std::path::Path;

use super::pick::{Chosen, Many, Pane, Stop, pick};
use super::target::Peer;
use crate::msg;
use crate::role;

/// Where to look for the Organizer's session. The stops after that are the same for both (`choose`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope<'a> {
    /// Inside the Organizer's clone `root`: the sessions with the role `organizer`, or, if there are none, the ones that run at `root` itself. What the tasks use (`harness tasks report`, the outbox, the notices of the watch).
    Clone(&'a Path),
    /// The sender's tmux session (None for a sender outside tmux, which finds nothing): the sessions with the role `organizer` in it. What `harness message send --to organizer` uses. Its meaning is not widened to the clone
    /// (→ docs/decisions/tasks.md#report-の宛先と-watch-の知らせの宛先はorganizer-の-clone-の中のセッションで決める).
    TmuxSession(Option<&'a str>),
}

/// The candidates for the Organizer's session in `scope`.
pub fn candidates<'a>(peers: &'a [Peer], scope: Scope) -> Vec<&'a Peer> {
    match scope {
        Scope::Clone(root) => {
            let with_role: Vec<&Peer> = peers
                .iter()
                .filter(|peer| {
                    crate::worker_clone::inside(Path::new(&peer.cwd), root)
                        && peer.role.as_deref() == Some(role::ORGANIZER)
                })
                .collect();
            if !with_role.is_empty() {
                return with_role;
            }
            peers.iter().filter(|peer| Path::new(&peer.cwd) == root).collect()
        }
        Scope::TmuxSession(session) => peers
            .iter()
            .filter(|peer| {
                peer.role.as_deref() == Some(role::ORGANIZER)
                    && session.is_some()
                    && peer.tmux_session.as_deref() == session
            })
            .collect(),
    }
}

/// The one session to tell, or why there is none: the only rule that chooses the Organizer's session, whoever asks. `me` is the sender's identifier (None for a sender that is not a session: the watch), and `many` says what
/// several candidates mean and `pane` whether it needs a pane (`pick`).
pub fn choose<'a>(
    peers: &'a [Peer],
    scope: Scope,
    me: Option<&str>,
    many: Many,
    pane: Pane,
) -> Result<Chosen<'a>, Stop<'a>> {
    pick(candidates(peers, scope), me, many, pane)
}

/// `choose` for what the tasks tell (a report, the delivery of the outbox): in the Organizer's clone `root`, stopping on several and requiring a pane, with the reason worded.
pub fn choose_in_clone<'a>(peers: &'a [Peer], root: &Path, me: &str) -> Result<&'a Peer, String> {
    choose(peers, Scope::Clone(root), Some(me), Many::Stop, Pane::Required)
        .map(|chosen| chosen.peer)
        .map_err(|stop| say_in_clone(&stop, root))
}

/// The sentence for a stop of `choose` in the Organizer's clone `root`.
pub fn say_in_clone(stop: &Stop, root: &Path) -> String {
    match stop {
        Stop::None => msg!(
            "tasks.no_organizer",
            "Organizer の clone {root} の中に、生きているセッションが無い（役割 organizer のセッションか、その clone のルートで動くセッションを探した。harness sessions で確認する）",
            root = root.display()
        ),
        Stop::Several(many) => msg!(
            "tasks.organizer_ambiguous",
            "Organizer の clone {root} の中に、Organizer のセッションが {count} 個ある: {list}。1 つにする",
            root = root.display(),
            count = many.len(),
            list = many
                .iter()
                .map(|peer| peer.ident.as_str())
                .collect::<Vec<_>>()
                .join(&msg!("tasks.list_separator", "、"))
        ),
        Stop::Sender(peer) => msg!("tasks.organizer_is_me", "宛先が自分（{ident}）自身", ident = peer.ident),
        Stop::NoPane(peer) => msg!(
            "tasks.organizer_no_pane",
            "Organizer のセッション（{ident}）のペインが分からない（tmux の外か、別の tmux のサーバで動いている）",
            ident = peer.ident
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(ident: &str, role: Option<&str>, cwd: &str, pane: Option<&str>) -> Peer {
        Peer {
            ident: ident.to_string(),
            agent: "claude".to_string(),
            session_id: ident.to_string(),
            pid: 1,
            pane: pane.map(str::to_string),
            tmux_session: Some("main".to_string()),
            role: role.map(str::to_string),
            cwd: cwd.to_string(),
            status: crate::session_status::Status::Idle,
            status_at_ms: None,
        }
    }

    fn idents(found: Vec<&Peer>) -> Vec<&str> {
        found.iter().map(|peer| peer.ident.as_str()).collect()
    }

    #[test]
    fn the_organizers_session_is_found_by_the_clone_with_the_role_first() {
        let root = Path::new("/work/repo");
        let pane = Some("%1");
        let peers = [
            // A pane started by hand: no role, at the root.
            peer("claude-a", None, "/work/repo", pane),
            // A Worker (the role is not the Organizer's) in the same clone's neighbour, and a session of another repository with the role.
            peer("claude-w", Some("worker"), "/work/repo2", pane),
            peer("claude-other", Some("organizer"), "/work/other", pane),
            // A session deeper in the clone, with no role.
            peer("claude-deep", None, "/work/repo/src", pane),
        ];
        let clone = Scope::Clone(root);
        // Passing: with no role anywhere, the session at the root.
        assert_eq!(idents(candidates(&peers, clone)), ["claude-a"]);
        // Failing: no session in the clone (another repository's Organizer and a neighbour do not count).
        assert!(candidates(&peers[1..3], clone).is_empty());
        // The one with the role comes first, even when another session runs at the root.
        let mut with_role = peers.to_vec();
        with_role.push(peer("claude-org", Some("organizer"), "/work/repo/src", pane));
        assert_eq!(idents(candidates(&with_role, clone)), ["claude-org"]);
    }

    #[test]
    fn a_role_that_is_not_the_organizers_word_is_not_the_organizer() {
        let root = Path::new("/work/repo");
        let pane = Some("%1");
        // Passing: the word itself. Failing: another spelling of it.
        let exact = [peer("claude-org", Some("organizer"), "/work/repo/src", pane)];
        assert_eq!(idents(candidates(&exact, Scope::Clone(root))), ["claude-org"]);
        for other in ["Organizer", "ORGANIZER", "organizers", ""] {
            let peers = [peer("claude-x", Some(other), "/work/repo/src", pane)];
            assert!(candidates(&peers, Scope::Clone(root)).is_empty(), "{other:?}");
            assert!(
                candidates(&peers, Scope::TmuxSession(Some("main"))).is_empty(),
                "{other:?}"
            );
        }
    }

    #[test]
    fn the_tmux_scope_finds_only_the_role_in_the_senders_tmux_session() {
        let pane = Some("%1");
        let in_session = |ident: &str, role: Option<&str>, session: Option<&str>| Peer {
            tmux_session: session.map(str::to_string),
            ..peer(ident, role, "/work/repo", pane)
        };
        let peers = [
            in_session("claude-org", Some("organizer"), Some("main")),
            // Failing: the role in another tmux session, no role, another role, and a session outside tmux.
            in_session("claude-far", Some("organizer"), Some("other")),
            in_session("claude-bare", None, Some("main")),
            in_session("claude-w", Some("worker"), Some("main")),
            in_session("claude-out", Some("organizer"), None),
        ];
        assert_eq!(
            idents(candidates(&peers, Scope::TmuxSession(Some("main")))),
            ["claude-org"]
        );
        assert_eq!(
            idents(candidates(&peers, Scope::TmuxSession(Some("other")))),
            ["claude-far"]
        );
        // A sender outside tmux has no session to look in, so it finds nothing, even for a session outside tmux.
        assert!(candidates(&peers, Scope::TmuxSession(None)).is_empty());
    }

    #[test]
    fn the_choice_is_one_rule_for_both_scopes_and_every_caller() {
        let root = Path::new("/work/repo");
        let pane = Some("%1");
        let org = |ident: &str, pane: Option<&str>| Peer {
            tmux_session: Some("main".to_string()),
            ..peer(ident, Some("organizer"), "/work/repo", pane)
        };
        let scopes = [Scope::Clone(root), Scope::TmuxSession(Some("main"))];
        for scope in scopes {
            // Passing: one candidate, asked by someone else, and by the watch (no sender).
            let one = [org("claude-a", pane)];
            assert_eq!(
                choose(&one, scope, Some("claude-w"), Many::Stop, Pane::Required)
                    .unwrap()
                    .peer
                    .ident,
                "claude-a"
            );
            assert_eq!(
                choose(&one, scope, None, Many::TakeFirst, Pane::Required)
                    .unwrap()
                    .among,
                1
            );
            // Failing: none; the sender itself; a session with no pane.
            assert_eq!(
                choose(&[], scope, Some("claude-w"), Many::Stop, Pane::Required),
                Err(Stop::None)
            );
            assert!(matches!(
                choose(&one, scope, Some("claude-a"), Many::Stop, Pane::Required),
                Err(Stop::Sender(_))
            ));
            assert!(matches!(
                choose(&[org("claude-a", None)], scope, None, Many::TakeFirst, Pane::Required),
                Err(Stop::NoPane(_))
            ));
            // Two candidates: stopped on and listed when the caller says so, the first taken when it says so.
            let two = [org("claude-a", pane), org("claude-b", pane)];
            assert!(matches!(
                choose(&two, scope, Some("claude-w"), Many::Stop, Pane::Required),
                Err(Stop::Several(listed)) if listed.len() == 2
            ));
            let first = choose(&two, scope, None, Many::TakeFirst, Pane::Required).unwrap();
            assert_eq!((first.peer.ident.as_str(), first.among), ("claude-a", 2));
        }
    }

    #[test]
    fn the_stops_in_the_clone_are_worded_with_where_they_looked() {
        let root = Path::new("/work/repo");
        let pane = Some("%1");
        let one = [peer("claude-a", None, "/work/repo", pane)];
        assert_eq!(choose_in_clone(&one, root, "claude-w").unwrap().ident, "claude-a");
        // Failing: no session names the clone it looked in.
        let none = choose_in_clone(&[], root, "claude-w").unwrap_err();
        assert!(none.contains("/work/repo"), "{none}");
        // Failing: two Organizers are listed, not picked from.
        let two = [
            peer("claude-a", Some("organizer"), "/work/repo", pane),
            peer("claude-b", Some("organizer"), "/work/repo", pane),
        ];
        let ambiguous = choose_in_clone(&two, root, "claude-w").unwrap_err();
        assert!(
            ambiguous.contains("claude-a") && ambiguous.contains("claude-b"),
            "{ambiguous}"
        );
        // Failing: the sender itself, and a session with no pane.
        assert!(choose_in_clone(&one, root, "claude-a").is_err());
        assert!(choose_in_clone(&[peer("claude-a", None, "/work/repo", None)], root, "claude-w").is_err());
    }
}
