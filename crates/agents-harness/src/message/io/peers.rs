//! The live sessions as `--to` sees them. The reader is the one the dashboard and `harness sessions` run, so the three never disagree about which sessions are alive
//! (→ docs/package.md#watch-と-sessions-の設計); nothing is read here that it does not read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::message::core::ids::ident;
use crate::message::core::target::{Me, Peer, Query, parse_query, resolve};
use crate::process::tmux::{COMMAND_SECONDS, Tmux, Unanswered};
use crate::session_status::Status;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::sessions::SessionsReader;

use super::pane::pane_sessions;

/// The working directory of a session with its symbolic links resolved. A record keeps the directory as the CLI wrote it, and `Peer::works_in` compares paths as written, so the links are resolved here, once, where the peer is made.
/// It is compared with `worker_clone::clone_resolved`, which is the resolved form too. A directory that cannot be resolved stays as written.
fn resolved_cwd(cwd: &str) -> String {
    crate::config::repo_root::resolve(Path::new(cwd)).map_or_else(|| cwd.to_string(), |path| path.display().to_string())
}

/// The tmux session name of each pane, in the sessions list.
fn peer_of(row: &AgentSessionRow, sessions: &BTreeMap<String, String>) -> Option<Peer> {
    let session_id = row.session_id.clone().filter(|id| !id.is_empty())?;
    Some(Peer {
        ident: ident(&row.agent, &session_id),
        agent: row.agent.clone(),
        session_id,
        pid: row.pid,
        pane: row.pane.clone(),
        tmux_session: row.pane.as_ref().and_then(|pane| sessions.get(pane).cloned()),
        role: row.role.clone(),
        cwd: resolved_cwd(&row.cwd),
        status: row.status.clone(),
        status_at_ms: row.status_at_ms,
    })
}

/// One peer for each conversation. A process that forks itself shows up as several rows with one conversation id (a fake agent's subshells do, and so may a real CLI's helpers), and a conversation is one
/// target however many processes carry its name: the one in a pane, and among those the oldest (the lowest pid), is the one the user sees.
fn one_per_conversation(mut peers: Vec<Peer>) -> Vec<Peer> {
    peers.sort_by_key(|peer| (peer.ident.clone(), peer.pane.is_none(), peer.pid));
    peers.dedup_by(|later, first| later.ident == first.ident);
    peers
}

/// The live sessions, when tmux did not say where they are.
pub struct Incomplete {
    peers: Vec<Peer>,
    pub unanswered: Unanswered,
}

impl Incomplete {
    /// The sessions, for a use that does not look at their pane or tmux session.
    pub fn without_panes(self) -> Vec<Peer> {
        self.peers
    }
}

/// A reader of the live sessions that can be asked again (for the state of one session after a notice was typed).
pub struct Sessions {
    reader: SessionsReader,
}

impl Sessions {
    pub fn new() -> Sessions {
        Sessions {
            // A command or a hook asks, not a screen that is drawn every second.
            reader: SessionsReader::from_env().asking_each_time(Tmux::new(COMMAND_SECONDS)),
        }
    }

    /// A reader that has no home to read (the sessions of the machine that runs a test are not read).
    #[cfg(test)]
    pub fn without_homes() -> Sessions {
        Sessions {
            reader: SessionsReader::new(None, None),
        }
    }

    /// Every live interactive session that has a conversation id. Err when tmux did not say where they are: the sessions are all there, and some have no pane or no tmux session only because of that,
    /// so a caller that picks one by its pane must not go on. A caller that does not need the panes takes them (`Incomplete::without_panes`).
    pub fn peers(&mut self) -> Result<Vec<Peer>, Incomplete> {
        let rows = self.reader.read(crate::clock::now_ms(), std::process::id());
        // A tmux that did not answer the reader is not waited for a second time.
        let mut unanswered = self.reader.unanswered();
        let mut sessions = BTreeMap::new();
        if unanswered.is_none() {
            match pane_sessions() {
                Ok(found) => sessions = found,
                Err(late) => unanswered = Some(late),
            }
        }
        let peers = one_per_conversation(rows.iter().filter_map(|row| peer_of(row, &sessions)).collect());
        match unanswered {
            None => Ok(peers),
            Some(unanswered) => Err(Incomplete { peers, unanswered }),
        }
    }

    /// The state of the session with this pid now: (status, when it last changed). None when it is no longer among the live sessions.
    pub fn state_of(&mut self, pid: u32) -> Option<(Status, Option<i64>)> {
        let rows = self.reader.read(crate::clock::now_ms(), std::process::id());
        state_in(&rows, pid)
    }

    /// The status of the agent with this pid now. This is how every caller asks for "the state of the agent in a pane": by the pid of the agent, never by the pane id. The pane id of a session is looked up
    /// on the default tmux server (a pane of a server chosen by `-L` / `-S` is not found, or is another pane with the same id).
    pub fn status_of(&mut self, pid: i64) -> Option<Status> {
        self.state_of(u32::try_from(pid).ok()?).map(|(status, _)| status)
    }

    /// `status_of` for several agents out of one read: the function it returns answers for any pid from the rows read now.
    pub fn status_reader(&mut self) -> impl Fn(i64) -> Option<Status> + use<> {
        let rows = self.reader.read(crate::clock::now_ms(), std::process::id());
        move |pid| state_in(&rows, u32::try_from(pid).ok()?).map(|(status, _)| status)
    }

    /// The live session of the agent with this pid, with the pane the caller found it in (`pane`), whatever pane the reader found (it looks on the default tmux server only). None when the agent is not among
    /// the live interactive sessions.
    pub fn peer_of(&mut self, pid: i64, pane: &str) -> Option<Peer> {
        let pid = u32::try_from(pid).ok()?;
        // The caller looked the pane up itself.
        let peers = self.peers().unwrap_or_else(Incomplete::without_panes);
        peers.into_iter().find(|peer| peer.pid == pid).map(|peer| Peer {
            pane: Some(pane.to_string()),
            ..peer
        })
    }
}

/// The state of the session with this pid among `rows`: (status, when it last changed). The one place a pid is turned into a state.
fn state_in(rows: &[AgentSessionRow], pid: u32) -> Option<(Status, Option<i64>)> {
    rows.iter()
        .find(|row| row.pid == pid)
        .map(|row| (row.status.clone(), row.status_at_ms))
}

/// The live session `text` names (`--to`), seen by `me`. `root` is the repository `worker:<number>` is asked from (`worker_clone_in`).
pub fn resolve_to<'a>(text: &str, peers: &'a [Peer], me: &Me, root: Option<&Path>) -> Result<&'a Peer, String> {
    let query = parse_query(text)?;
    let clone = root.and_then(|root| worker_clone_in(&query, root));
    resolve(text, peers, me, clone.as_deref())
}

/// The directory of the clone that `worker:<number>` names, asked from the Organizer's clone `root`. None for any other query. `root` is the repository of the session that asks, which is not always the
/// directory the process runs in: the hook that delivers an outbox entry asks from the repository its session works in. The rule that makes the directory is `worker_clone`'s, and the form is the
/// resolved one, because the answer is compared with the directories of live sessions.
pub fn worker_clone_in(query: &Query, root: &Path) -> Option<PathBuf> {
    let Query::Worker(number) = query else {
        return None;
    };
    Some(crate::worker_clone::clone_resolved(root, *number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_worker_query_names_a_clone_and_it_is_asked_from_the_given_root() {
        let base = crate::tempdir::TempDir::new("peers-worker-clone-").unwrap();
        let parent = std::fs::canonicalize(&base.path).unwrap();
        // Two repositories side by side: the process's own (`mine`) and the one of the session a hook delivers for (`theirs`).
        let (mine, theirs) = (parent.join("mine"), parent.join("theirs"));
        for dir in [&mine, &theirs, &parent.join("theirs2")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let worker = Query::Worker(2);
        // Passing examples: the clone that exists, and one that does not (the answer is the place it would be).
        assert_eq!(worker_clone_in(&worker, &theirs), Some(parent.join("theirs2")));
        assert_eq!(
            worker_clone_in(&Query::Worker(3), &theirs),
            Some(parent.join("theirs3"))
        );
        // The root given decides it, not the directory of the process: the same number gives another clone from another root.
        assert_eq!(worker_clone_in(&worker, &mine), Some(parent.join("mine2")));
        // Failing examples: a query that is not a Worker.
        for query in [Query::Organizer, Query::Pane("%3".to_string())] {
            assert_eq!(worker_clone_in(&query, &theirs), None);
        }
    }

    #[test]
    fn the_state_of_an_agent_is_found_by_its_pid_whatever_the_row_says_of_its_pane() {
        let row = |pid: u32, pane: Option<&str>, status: Status| {
            let mut row = crate::test_support::session_row();
            row.pid = pid;
            row.pane = pane.map(str::to_string);
            row.status = status;
            row
        };
        let rows = vec![
            // A pane that the reader left out (the shell and the CLI have the same name), and a pane of the same id on another server.
            row(10, None, Status::Busy),
            row(20, Some("%3"), Status::Idle),
        ];
        // Passing examples: the row is found by its pid even with no pane.
        assert_eq!(state_in(&rows, 10).map(|found| found.0), Some(Status::Busy));
        assert_eq!(state_in(&rows, 20).map(|found| found.0), Some(Status::Idle));
        // Failing examples: no such pid.
        assert_eq!(state_in(&rows, 30), None);
        // What it decides for `workers remove`: a busy Codex agent in a pane the reader left out is held (by its pid), where no row at all lets it through (a Codex agent's state may be unreadable).
        let state = |pid| state_in(&rows, pid).map(|found| found.0);
        assert_eq!(
            crate::unsaved_work::state_hold(Some(crate::launch::CODEX), state(10).as_ref()),
            Some(crate::unsaved_work::Held::Active(Status::Busy))
        );
        assert_eq!(
            crate::unsaved_work::state_hold(Some(crate::launch::CODEX), state(30).as_ref()),
            None
        );
    }

    #[test]
    fn a_conversation_carried_by_several_processes_is_one_peer_the_oldest_one_in_a_pane() {
        let make = |pid: u32, pane: Option<&str>, ident: &str| {
            let mut row = crate::test_support::session_row();
            row.pid = pid;
            row.agent = ident.split('-').next().unwrap().to_string();
            row.session_id = Some(ident.split_once('-').unwrap().1.to_string());
            row.pane = pane.map(str::to_string);
            peer_of(&row, &BTreeMap::new()).unwrap()
        };
        let peers = one_per_conversation(vec![
            make(300, Some("%1"), "codex-aaaa"),
            make(100, None, "codex-aaaa"),
            make(200, Some("%1"), "codex-aaaa"),
            make(50, Some("%2"), "claude-bbbb"),
        ]);
        let got: Vec<(String, u32)> = peers.iter().map(|peer| (peer.ident.clone(), peer.pid)).collect();
        assert_eq!(got, [("claude-bbbb".to_string(), 50), ("codex-aaaa".to_string(), 200)]);
    }

    #[test]
    fn a_row_becomes_a_peer_only_with_a_conversation_id() {
        let mut row = crate::test_support::session_row();
        row.agent = "codex".to_string();
        row.session_id = Some("019a".to_string());
        row.pane = Some("%4".to_string());
        row.role = Some("worker".to_string());
        let sessions = BTreeMap::from([("%4".to_string(), "main".to_string())]);
        let peer = peer_of(&row, &sessions).unwrap();
        assert_eq!(
            (peer.ident.as_str(), peer.tmux_session.as_deref(), peer.role.as_deref()),
            ("codex-019a", Some("main"), Some("worker"))
        );
        // Failing: no id, an empty id. A pane tmux does not list has no session name.
        for id in [None, Some(String::new())] {
            row.session_id = id;
            assert!(peer_of(&row, &sessions).is_none());
        }
        row.session_id = Some("019a".to_string());
        assert_eq!(peer_of(&row, &BTreeMap::new()).unwrap().tmux_session, None);
    }

    #[test]
    fn a_session_whose_record_names_the_clone_through_a_link_works_in_the_clone_and_a_neighbour_with_the_same_start_does_not()
     {
        let base = crate::tempdir::TempDir::new("peers-cwd-link-").unwrap();
        let parent = std::fs::canonicalize(&base.path).unwrap();
        let (real, neighbour) = (parent.join("repo2"), parent.join("repo22"));
        std::fs::create_dir_all(real.join("sub")).unwrap();
        std::fs::create_dir_all(&neighbour).unwrap();
        let link = parent.join("link");
        std::os::unix::fs::symlink(&parent, &link).unwrap();
        let clone = worker_clone_in(&Query::Worker(2), &parent.join("repo")).unwrap();
        assert_eq!(clone, real);
        let peer_in = |cwd: &Path| {
            let mut row = crate::test_support::session_row();
            row.cwd = cwd.display().to_string();
            row.session_id = Some("sess".to_string());
            peer_of(&row, &BTreeMap::new()).unwrap()
        };
        // Passing examples: the clone as written, below it, and the same directories through a link.
        for cwd in [
            real.clone(),
            real.join("sub"),
            link.join("repo2"),
            link.join("repo2/sub"),
        ] {
            assert!(peer_in(&cwd).works_in(&clone), "{}", cwd.display());
        }
        // Failing examples: a neighbour whose name only starts the same, below it, and the directory above.
        for cwd in [neighbour.clone(), link.join("repo22"), parent.clone()] {
            assert!(!peer_in(&cwd).works_in(&clone), "{}", cwd.display());
        }
    }
}
