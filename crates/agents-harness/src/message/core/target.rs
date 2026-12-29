//! Who `--to` points at: the forms it takes, and the stops (more than one candidate, none, oneself, no pane).
//!
//! The forms are the canonical identifier (`claude-<id>`, `codex-<id>`), the start of a conversation id (8 characters or more), `organizer` (the Organizer in the sender's tmux session),
//! `worker:<number>` (counted as `restart --worker` counts them) and a pane id (`%17`). Every form is turned into the canonical identifier before anything is done with it
//! (→ docs/decisions/message.md#あて先の名前は-5-つの形を受け正規の識別子に解決する).

use std::path::Path;

use super::ids::{is_id_prefix, split_ident};
use super::organizer::{Scope, choose};
use super::pick::{Many, Pane, Stop, pick};
use super::tune::MIN_PREFIX;
use crate::msg;
use crate::role;
use crate::session_status::Status;

/// One live session as `--to` sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub ident: String,
    pub agent: String,
    pub session_id: String,
    pub pid: u32,
    pub pane: Option<String>,
    /// The name of the tmux session the pane is in.
    pub tmux_session: Option<String>,
    pub role: Option<String>,
    pub cwd: String,
    pub status: Status,
    pub status_at_ms: Option<i64>,
}

impl Peer {
    /// Whether this session works in `clone`: its working directory is the clone or below it. This is the one rule for "the session of Worker N" (`--to worker:N` and `tasks list`); what else a caller
    /// requires (the role, the tmux session) is written at the call. The paths are compared as written: the reader that makes the `Peer` (`message::io::peers`) resolves the links of `cwd`, and the clone is `worker_clone::clone_resolved`.
    pub fn works_in(&self, clone: &Path) -> bool {
        crate::worker_clone::inside(Path::new(&self.cwd), clone)
    }
}

/// The sender, as far as resolving a name needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Me {
    pub ident: String,
    pub tmux_session: Option<String>,
}

/// What the text of `--to` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    /// The agent is `None` for a bare conversation id.
    Ident {
        agent: Option<&'static str>,
        prefix: String,
    },
    Organizer,
    Worker(u32),
    Pane(String),
}

/// Reads the text of `--to`. Err is the reason it is not one of the forms.
pub fn parse_query(text: &str) -> Result<Query, String> {
    if text == "organizer" {
        return Ok(Query::Organizer);
    }
    if let Some(number) = text.strip_prefix("worker:") {
        return number
            .parse::<u32>()
            .ok()
            .filter(|number| *number >= 1)
            .map(Query::Worker)
            .ok_or_else(|| {
                msg!(
                    "message.to_worker",
                    "worker:<番号> の番号は 1 以上の整数（{text}）",
                    text = text
                )
            });
    }
    if let Some(digits) = text.strip_prefix('%') {
        return if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
            Ok(Query::Pane(text.to_string()))
        } else {
            Err(msg!(
                "message.to_pane",
                "ペイン id は %<数字> の形（{text}）",
                text = text
            ))
        };
    }
    let (agent, prefix) = match split_ident(text) {
        Some((agent, rest)) => (Some(agent), rest),
        None => (None, text),
    };
    if !is_id_prefix(prefix) {
        return Err(msg!(
            "message.to_unknown",
            "--to の形が読めない（{text}）。claude-<会話の id>・codex-<会話の id>・会話の id の先頭 {min} 桁以上・organizer・worker:<番号>・%<ペイン id> のどれか",
            text = text,
            min = MIN_PREFIX
        ));
    }
    if prefix.len() < MIN_PREFIX {
        return Err(msg!(
            "message.to_short",
            "会話の id の前置きが短い（{text}）。{min} 桁以上書く",
            text = text,
            min = MIN_PREFIX
        ));
    }
    Ok(Query::Ident {
        agent,
        prefix: prefix.to_ascii_lowercase(),
    })
}

/// The candidates `query` points at, other than the Organizer's (`organizer::choose` finds those). `worker_clone` is the directory of the clone that `worker:<number>` names (decided by the caller from the sender's clone).
fn candidates<'a>(query: &Query, peers: &'a [Peer], me: &Me, worker_clone: Option<&Path>) -> Vec<&'a Peer> {
    let same_session = |peer: &Peer| me.tmux_session.is_some() && peer.tmux_session == me.tmux_session;
    peers
        .iter()
        .filter(|peer| match query {
            Query::Ident { agent, prefix } => {
                agent.is_none_or(|agent| peer.agent == agent)
                    && peer.session_id.to_ascii_lowercase().starts_with(prefix)
            }
            // Never asked here: `resolve` hands the Organizer to `choose`, the one rule that finds and chooses it.
            Query::Organizer => false,
            Query::Worker(_) => {
                peer.role.as_deref() == Some(role::WORKER)
                    && same_session(peer)
                    && worker_clone.is_some_and(|clone| peer.works_in(clone))
            }
            Query::Pane(pane) => peer.pane.as_deref() == Some(pane.as_str()),
        })
        .collect()
}

/// The one session `text` points at. Err is the reason to stop, naming the candidates when there are several. `--to organizer` is the Organizer's session in the sender's tmux session, chosen by `organizer::choose` like every other
/// path that tells the Organizer; the others are chosen out of their candidates by `pick`, the same stops.
pub fn resolve<'a>(text: &str, peers: &'a [Peer], me: &Me, worker_clone: Option<&Path>) -> Result<&'a Peer, String> {
    let query = parse_query(text)?;
    let picked = match query {
        Query::Organizer => choose(
            peers,
            Scope::TmuxSession(me.tmux_session.as_deref()),
            Some(&me.ident),
            Many::Stop,
            Pane::Required,
        ),
        _ => pick(
            candidates(&query, peers, me, worker_clone),
            Some(&me.ident),
            Many::Stop,
            Pane::Required,
        ),
    };
    picked.map(|chosen| chosen.peer).map_err(|stop| match stop {
        Stop::None => not_found(text, &query, me),
        Stop::Several(many) => msg!(
            "message.to_ambiguous",
            "--to {text} に合うセッションが {count} 個ある: {list}。もっと長い先頭部分か、claude-<会話の id> の形で書く",
            text = text,
            count = many.len(),
            list = many
                .iter()
                .map(|peer| peer.ident.as_str())
                .collect::<Vec<_>>()
                .join(&msg!("message.list_separator", "、"))
        ),
        Stop::Sender(peer) => msg!("message.to_self", "宛先が自分（{ident}）自身", ident = peer.ident),
        Stop::NoPane(peer) => msg!(
            "message.to_no_pane",
            "宛先（{ident}）のペインが分からない（tmux の外か、送り手と別の tmux のサーバで動いている）",
            ident = peer.ident
        ),
    })
}

/// The reason nothing matched.
fn not_found(text: &str, query: &Query, me: &Me) -> String {
    match query {
        Query::Organizer | Query::Worker(_) if me.tmux_session.is_none() => msg!(
            "message.to_no_session",
            "{text} は送り手と同じ tmux セッションの中で探すが、送り手が tmux の中に居ない（TMUX_PANE が無い）",
            text = text
        ),
        _ => msg!(
            "message.to_none",
            "--to {text} に合う、動いている対話のセッションが無い（harness sessions で確認する）",
            text = text
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(agent: &str, id: &str, role: Option<&str>, pane: Option<&str>, session: &str, cwd: &str) -> Peer {
        Peer {
            ident: format!("{agent}-{id}"),
            agent: agent.to_string(),
            session_id: id.to_string(),
            pid: 100,
            pane: pane.map(str::to_string),
            tmux_session: Some(session.to_string()),
            role: role.map(str::to_string),
            cwd: cwd.to_string(),
            status: Status::Idle,
            status_at_ms: None,
        }
    }

    fn world() -> Vec<Peer> {
        vec![
            peer(
                "claude",
                "a81b0311-aaaa",
                Some("organizer"),
                Some("%1"),
                "main",
                "/w/site",
            ),
            peer("codex", "019a1b2c-bbbb", Some("worker"), Some("%2"), "main", "/w/site2"),
            peer(
                "claude",
                "019a1b2c-cccc",
                Some("worker"),
                Some("%3"),
                "main",
                "/w/site3/sub",
            ),
            peer(
                "claude",
                "ffff0000-dddd",
                Some("organizer"),
                Some("%9"),
                "other",
                "/x/app",
            ),
            peer("codex", "77770000-eeee", None, None, "main", "/w/loose"),
        ]
    }

    #[test]
    fn a_session_works_in_a_clone_when_its_directory_is_the_clone_or_below_it() {
        let clone = Path::new("/home/me/Code/repo2");
        // (cwd, works in the clone)
        let rows: &[(&str, bool)] = &[
            // Passing examples: the clone itself and a directory below it.
            ("/home/me/Code/repo2", true),
            ("/home/me/Code/repo2/src/x", true),
            // Failing examples: a sibling whose name only starts the same, another number, and the Organizer's clone.
            ("/home/me/Code/repo20", false),
            ("/home/me/Code/repo3", false),
            ("/home/me/Code/repo", false),
        ];
        for (cwd, want) in rows {
            let peer = peer("claude", "aaaaaaaa", Some("worker"), Some("%1"), "main", cwd);
            assert_eq!(peer.works_in(clone), *want, "{cwd}");
        }
    }

    fn me() -> Me {
        Me {
            ident: "claude-a81b0311-aaaa".into(),
            tmux_session: Some("main".into()),
        }
    }

    #[test]
    fn every_form_resolves_to_one_canonical_identifier_or_stops_with_a_reason() {
        let peers = world();
        let site3 = Path::new("/w/site3");
        let site2 = Path::new("/w/site2");
        // (text, worker clone, the identifier it resolves to, or None when it stops)
        let rows: Vec<(&str, Option<&Path>, Option<&str>)> = vec![
            // Passing: the canonical form, a unique prefix with and without the agent, the pane id, the Organizer and a Worker by number.
            ("codex-019a1b2c-bbbb", None, Some("codex-019a1b2c-bbbb")),
            ("codex-019a1b2c", None, Some("codex-019a1b2c-bbbb")),
            ("019a1b2c-c", None, Some("claude-019a1b2c-cccc")),
            ("FFFF0000", None, Some("claude-ffff0000-dddd")),
            ("%3", None, Some("claude-019a1b2c-cccc")),
            ("worker:2", Some(site2), Some("codex-019a1b2c-bbbb")),
            ("worker:3", Some(site3), Some("claude-019a1b2c-cccc")),
            // Failing: two candidates, none, oneself (by prefix and by the Organizer name), a prefix that is too short, a form that is not one,
            // a session with no pane, the Organizer of another tmux session, a Worker no clone matches.
            ("019a1b2c", None, None),
            ("12345678", None, None),
            ("a81b0311", None, None),
            ("organizer", None, None),
            ("019a", None, None),
            ("somebody", None, None),
            ("worker:0", None, None),
            ("%x", None, None),
            ("codex-77770000", None, None),
            ("worker:9", Some(Path::new("/w/site9")), None),
            ("worker:2", None, None),
        ];
        for (text, clone, want) in rows {
            let got = resolve(text, &peers, &me(), clone);
            assert_eq!(
                got.as_ref().ok().map(|peer| peer.ident.as_str()),
                want,
                "{text}: {got:?}"
            );
        }
    }

    #[test]
    fn the_organizer_is_found_only_in_the_senders_tmux_session_and_a_worker_is_a_stop_for_the_organizer_itself() {
        let peers = world();
        let worker = Me {
            ident: "codex-019a1b2c-bbbb".into(),
            tmux_session: Some("main".into()),
        };
        let got = resolve("organizer", &peers, &worker, None).map(|peer| peer.ident.clone());
        assert_eq!(got, Ok("claude-a81b0311-aaaa".to_string()));
        let outside = Me {
            ident: "codex-019a1b2c-bbbb".into(),
            tmux_session: None,
        };
        assert!(resolve("organizer", &peers, &outside, None).is_err());
        // Failing: two Organizers in the sender's tmux session are listed, not picked from (the stop every path that tells the Organizer shares). A session with no pane is a stop too.
        let mut two = peers.clone();
        two.push(peer(
            "claude",
            "b92c1422-dddd",
            Some("organizer"),
            Some("%9"),
            "main",
            "/w/site3",
        ));
        let many = resolve("organizer", &two, &worker, None).unwrap_err();
        assert!(
            many.contains("claude-a81b0311-aaaa") && many.contains("claude-b92c1422-dddd"),
            "{many}"
        );
        let bare = vec![peer(
            "claude",
            "c03d2533-eeee",
            Some("organizer"),
            None,
            "main",
            "/w/site4",
        )];
        assert!(
            resolve("organizer", &bare, &worker, None)
                .unwrap_err()
                .contains("claude-c03d2533-eeee")
        );
    }

    #[test]
    fn the_reason_for_several_candidates_lists_them_and_the_reason_for_oneself_names_it() {
        let peers = world();
        let many = resolve("019a1b2c", &peers, &me(), None).unwrap_err();
        assert!(
            many.contains("codex-019a1b2c-bbbb") && many.contains("claude-019a1b2c-cccc"),
            "{many}"
        );
        let own = resolve("a81b0311", &peers, &me(), None).unwrap_err();
        assert!(own.contains("claude-a81b0311-aaaa"), "{own}");
        let no_pane = resolve("77770000", &peers, &me(), None).unwrap_err();
        assert!(no_pane.contains("codex-77770000-eeee"), "{no_pane}");
    }
}
