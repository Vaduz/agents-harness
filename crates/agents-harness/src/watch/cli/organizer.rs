//! Telling an Organizer from the watch (the notices about the disk and the tasks, and the scheduled requests): the one rule that chooses the session, `message::core::organizer::choose`, with the choice the watch makes for several candidates
//! (→ docs/decisions/tasks.md#report-の宛先と-watch-の知らせの宛先はorganizer-の-clone-の中のセッションで決める), and the sending of the message as `harness` (`Teller`).
//!
//! A notice is sent once, and a refusal would push it to the next pass, so with several candidates the watch takes the first and says so. It needs no pane: the message is written as pending first, and the Organizer's Stop hook
//! delivers it to a session outside tmux (→ docs/decisions/message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける). With no candidate it is silent, as a clone with no session is ordinary (the tasks
//! have their own notice for it). Each reason is said once for as long as the watch runs.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;

use crate::message::core::organizer::{Scope, choose};
use crate::message::core::pick::{Many, Pane, Stop};
use crate::message::core::target::Peer;
use crate::message::io::deliver::HARNESS;
use crate::message::io::dirs::Dirs;
use crate::message::io::peers::{Incomplete, Sessions};
use crate::message::io::relay::relay;
use crate::msg;

use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::io::stream_command::Emit;

/// What the watch has said about the Organizer's session, for as long as it runs (the three notices run in threads of their own, so the memory is the process's).
static SAID: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Says `text` on the screen, once for as long as `said` remembers it (a mistake in the settings stays in the file and would be read every pass).
pub fn say_once(said: &Mutex<BTreeSet<String>>, emit: &Emit, text: String) {
    if said.lock().is_ok_and(|mut said| said.insert(text.clone())) {
        emit(Mark::Warn, text, Some(Tone::Dim));
    }
}

/// The live sessions and the sending of a message, for one thread that tells: make it in that thread.
pub struct Teller {
    sessions: Sessions,
    emit: Emit,
}

impl Teller {
    pub fn new(emit: Emit) -> Teller {
        Teller {
            sessions: Sessions::new(),
            emit,
        }
    }

    /// The session to tell for the Organizer's clone `root`, or None (nothing is sent). The reasons that are not ordinary are said on the screen.
    pub fn organizer(&mut self, root: &Path) -> Option<Peer> {
        // The Organizer is chosen by its clone, and a notice that cannot be typed yet is stored.
        let peers = self.sessions.peers().unwrap_or_else(Incomplete::without_panes);
        find(&peers, root, &self.emit, &SAID)
    }

    /// Sends `body` to `target` as `harness`, and returns the id of the message.
    pub fn send(&mut self, dirs: &Dirs, target: &Peer, body: String) -> Result<String, String> {
        relay(dirs, HARNESS, target, body, None, &mut self.sessions).map(|(message, _)| message.id)
    }
}

fn find(peers: &[Peer], root: &Path, emit: &Emit, said: &Mutex<BTreeSet<String>>) -> Option<Peer> {
    match choose(peers, Scope::Clone(root), None, Many::TakeFirst, Pane::NotNeeded) {
        Ok(chosen) => {
            if chosen.among > 1 {
                say_once(
                    said,
                    emit,
                    msg!(
                        "watch.organizer_picked",
                        "Organizer の clone {root} の中に、Organizer のセッションが {count} 個ある。知らせは {ident} に送る（1 つにする）",
                        root = root.display(),
                        count = chosen.among,
                        ident = chosen.peer.ident
                    ),
                );
            }
            Some(chosen.peer.clone())
        }
        // No session: ordinary, said by nobody. The others cannot happen: the watch takes the first of several, is not a session, and needs no pane.
        Err(Stop::None | Stop::Several(_) | Stop::Sender(_) | Stop::NoPane(_)) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::session_status::Status;

    fn peer(ident: &str, role: Option<&str>, cwd: &str, pane: Option<&str>) -> Peer {
        Peer {
            ident: ident.to_string(),
            agent: "claude".to_string(),
            session_id: ident.to_string(),
            pid: 1,
            pane: pane.map(str::to_string),
            tmux_session: None,
            role: role.map(str::to_string),
            cwd: cwd.to_string(),
            status: Status::Idle,
            status_at_ms: None,
        }
    }

    /// What `find` returns and what it said, for the peers and the memory given.
    fn asked(peers: &[Peer], said: &Mutex<BTreeSet<String>>) -> (Option<String>, Vec<String>) {
        let told = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&told);
        let emit: Emit = Arc::new(move |_, text, _| sink.lock().unwrap().push(text));
        let found = find(peers, Path::new("/w/repo"), &emit, said).map(|peer| peer.ident);
        let told = told.lock().unwrap().clone();
        (found, told)
    }

    #[test]
    fn the_watch_takes_the_first_of_several_and_says_so_once() {
        let said = Mutex::new(BTreeSet::new());
        let one = [peer("claude-a", Some("organizer"), "/w/repo", Some("%1"))];
        // Passing: one candidate, nothing to say.
        assert_eq!(asked(&one, &said), (Some("claude-a".to_string()), vec![]));
        // Several: the first is taken, and it is said the first time only.
        let two = [
            peer("claude-a", Some("organizer"), "/w/repo", Some("%1")),
            peer("claude-b", Some("organizer"), "/w/repo", Some("%2")),
        ];
        let (found, told) = asked(&two, &said);
        assert_eq!(found.as_deref(), Some("claude-a"));
        assert!(
            told.len() == 1 && told[0].contains('2') && told[0].contains("claude-a"),
            "{told:?}"
        );
        assert_eq!(asked(&two, &said), (Some("claude-a".to_string()), vec![]));
    }

    #[test]
    fn the_watch_needs_no_pane_and_is_silent_without_a_session() {
        let said = Mutex::new(BTreeSet::new());
        // Passing: a candidate with no pane is still the one to tell (the message is stored and the hook delivers it), and nothing is said.
        let bare = [peer("claude-a", Some("organizer"), "/w/repo", None)];
        assert_eq!(asked(&bare, &said), (Some("claude-a".to_string()), vec![]));
        // Failing: no session in the clone, and one that belongs to another repository: nothing is found and nothing is said.
        assert_eq!(asked(&[], &said), (None, vec![]));
        let other = [peer("claude-x", Some("organizer"), "/w/other", Some("%1"))];
        assert_eq!(asked(&other, &said), (None, vec![]));
    }
}
