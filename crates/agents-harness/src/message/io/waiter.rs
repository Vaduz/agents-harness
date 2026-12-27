//! What the Claude hook `message-wait` does while it waits: look for a pending message, mark what it found notified, and notice that the session it waits for is gone
//! (→ docs/decisions/message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける).
//!
//! The hook holds the waiter lock for as long as it waits (`Store::take_waiter`), and `send` sees that lock and leaves the waking to the hook. A look at the messages is cheap when nothing changed: the
//! store directory's modification time moves whenever a message is written (every write is a rename into it), so the messages are read in full only when it moved, and every `FULL_SCAN` otherwise.
//! A message found is marked notified by way `rewake` inside the target's lock, which `send` also takes to type a notice, so one message is woken for or typed for and not both.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use super::log::Log;
use super::notify::mark_notified;
use super::store::Store;
use crate::message::core::schema::{Message, Via};
use crate::message::core::tune::FULL_SCAN;
use crate::procstat::{self, parse_proc_start_ticks};
use crate::session_status::Status;

/// How the wait ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// These messages were found and marked notified.
    Delivered(Vec<Message>),
    /// The limit passed with nothing found.
    Expired,
    /// The session being waited for is gone.
    Gone,
}

/// Marks everything waiting for `ident` notified (way `rewake`), inside its lock, and returns what was marked, oldest first. Empty when nothing waits or the lock cannot be taken. The state is read again
/// inside the lock, because a `send` may have typed a notice for a message in the meantime.
pub fn claim(store: &Store, log: &Log, max_lines: usize, ident: &str) -> Vec<Message> {
    let Ok(_held) = store.lock_target(ident) else {
        return Vec::new();
    };
    let mut claimed = Vec::new();
    for mut message in store.pending_for(ident) {
        if mark_notified(store, log, max_lines, &mut message, Via::Rewake).is_err() {
            continue;
        }
        claimed.push(message);
    }
    claimed
}

/// Waits up to `limit` for a message for `ident`, looking every `step`. `alive` says whether the session is still there; it is asked at every look. A look is made at once, before the first wait: a message
/// that arrived while the session was busy is the main case.
pub fn wait(
    store: &Store,
    log: &Log,
    max_lines: usize,
    ident: &str,
    limit: Duration,
    step: Duration,
    alive: &mut dyn FnMut() -> bool,
) -> Ended {
    let start = Instant::now();
    let mut seen: Option<SystemTime> = None;
    let mut full_at: Option<Instant> = None;
    loop {
        if !alive() {
            return Ended::Gone;
        }
        let stamp = fs::metadata(store.dir()).and_then(|meta| meta.modified()).ok();
        let moved = stamp.is_none() || stamp != seen;
        if moved || full_at.is_none_or(|at| at.elapsed() >= FULL_SCAN) {
            seen = stamp;
            full_at = Some(Instant::now());
            if !store.pending_for(ident).is_empty() {
                let found = claim(store, log, max_lines, ident);
                if !found.is_empty() {
                    return Ended::Delivered(found);
                }
            }
        }
        if start.elapsed() >= limit {
            return Ended::Expired;
        }
        sleep(
            step.min(limit.saturating_sub(start.elapsed()))
                .max(Duration::from_millis(1)),
        );
    }
}

/// Whether the session that started the hook is still there: its process is alive and is the same process (not a pid that was used again), and its record still names the conversation the hook waits for
/// (`/clear` starts a new conversation in the same process).
pub struct Presence {
    agent: Option<(i64, Option<String>)>,
    session_id: String,
    claude_home: Option<PathBuf>,
    checked_record: Option<Instant>,
}

impl Presence {
    /// The presence of `agent_pid` (None: the agent could not be found above the hook, so it is taken to be there for as long as the hook runs) for the conversation `session_id`.
    pub fn of(agent_pid: Option<i64>, session_id: &str) -> Presence {
        Presence {
            agent: agent_pid.map(|pid| (pid, procstat::read(pid).as_deref().and_then(parse_proc_start_ticks))),
            session_id: session_id.to_string(),
            claude_home: crate::host_homes::from_env().claude,
            checked_record: None,
        }
    }

    /// What the conversation is doing now, as the record that names it says (the one changed last, when a record of a process that is gone names it too). The record is found by the conversation id, so it does
    /// not depend on which process above the hook was taken for the agent. None when no record names it.
    pub fn status(&self) -> Option<Status> {
        let entries = fs::read_dir(self.claude_home.as_deref()?.join("sessions")).ok()?;
        let newest = entries
            .flatten()
            .filter_map(|entry| read_record(&entry.path()))
            .filter(|record| record["sessionId"] == self.session_id.as_str())
            .max_by_key(|record| record["statusUpdatedAt"].as_i64())?;
        Some(Status::from_host(newest["status"].as_str()))
    }

    /// Whether the session is still there. The record is read at most every `FULL_SCAN`; the process is looked at every time, which is one `stat`.
    pub fn here(&mut self) -> bool {
        let Some((pid, ticks)) = &self.agent else {
            return true;
        };
        match procstat::read(*pid) {
            None => return false,
            Some(stat) if ticks.is_some() && parse_proc_start_ticks(&stat) != *ticks => return false,
            Some(_) => {}
        }
        if self.checked_record.is_none_or(|at| at.elapsed() >= FULL_SCAN) {
            self.checked_record = Some(Instant::now());
            let named = self
                .claude_home
                .as_deref()
                .and_then(|home| recorded_session(home, *pid));
            if named.is_some_and(|named| named != self.session_id) {
                return false;
            }
        }
        true
    }
}

/// The conversation `<Claude home>/sessions/<pid>.json` names. None when the record is missing or has none.
fn recorded_session(claude_home: &Path, pid: i64) -> Option<String> {
    let record = read_record(&claude_home.join("sessions").join(format!("{pid}.json")))?;
    record.get("sessionId")?.as_str().map(str::to_string)
}

/// A session record. None when it is missing or not JSON.
fn read_record(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::State;
    use crate::tempdir::TempDir;

    fn pending(id: &str, sent_at: &str, to: &str) -> Message {
        Message {
            id: id.to_string(),
            from: "codex-a".into(),
            to: to.to_string(),
            body: "本文".into(),
            sent_at: sent_at.to_string(),
            reply_to: None,
            state: State::Pending,
            read_at: None,
        }
    }

    fn store(scratch: &TempDir) -> (Store, Log) {
        let store = Store::at(&scratch.path.join("m"));
        store.prepare().unwrap();
        let log = Log::in_dir(store.dir());
        (store, log)
    }

    const SHORT: Duration = Duration::from_millis(10);

    #[test]
    fn a_pending_message_ends_the_wait_and_is_marked_notified_by_rewake_in_the_store_and_the_log() {
        // Passing: a message for the session is there before the wait starts (the busy turn's case). Failing: the same wait when the message is for another session, or was typed for already.
        let scratch = TempDir::new("message-waiter-").unwrap();
        let (store, log) = store(&scratch);
        store
            .write(&pending("m-1-00000001", "2026-11-02T00:00:01.000Z", "claude-b"))
            .unwrap();
        let mut other = pending("m-2-00000002", "2026-11-02T00:00:02.000Z", "claude-b");
        other.state = State::Notified {
            at: "t".into(),
            via: Via::Pane,
        };
        store.write(&other).unwrap();
        store
            .write(&pending("m-3-00000003", "2026-11-02T00:00:03.000Z", "claude-c"))
            .unwrap();
        let ended = wait(
            &store,
            &log,
            100,
            "claude-b",
            Duration::from_secs(5),
            SHORT,
            &mut || true,
        );
        let Ended::Delivered(found) = ended else {
            panic!("{ended:?}");
        };
        let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["m-1-00000001"]);
        let after = store.read("m-1-00000001").unwrap();
        assert!(
            matches!(&after.state, State::Notified { via, .. } if *via == Via::Rewake),
            "{:?}",
            after.state
        );
        assert!(
            log.lines()
                .iter()
                .any(|line| line.contains("\"notified\"") && line.contains("rewake")),
            "{:?}",
            log.lines()
        );
        // The message for another session is untouched, and a second claim finds nothing.
        assert_eq!(store.read("m-3-00000003").unwrap().state, State::Pending);
        assert!(claim(&store, &log, 100, "claude-b").is_empty());
    }

    #[test]
    fn nothing_pending_keeps_the_wait_going_until_the_limit_and_a_message_written_meanwhile_ends_it() {
        let scratch = TempDir::new("message-waiter-").unwrap();
        let (store, log) = store(&scratch);
        let start = Instant::now();
        let ended = wait(
            &store,
            &log,
            100,
            "claude-b",
            Duration::from_millis(400),
            SHORT,
            &mut || true,
        );
        assert_eq!(ended, Ended::Expired);
        assert!(start.elapsed() >= Duration::from_millis(400), "{:?}", start.elapsed());
        // A message written while it waits is found by the next look, not by the full scan that comes every `FULL_SCAN`. The write is made from inside the third look, so the order is fixed and no clock decides it; the
        // limit is only the bound that ends a wait that failed.
        let looks = std::cell::Cell::new(0);
        let mut alive = || {
            looks.set(looks.get() + 1);
            if looks.get() == 3 {
                store
                    .write(&pending("m-9-00000009", "2026-11-02T00:00:09.000Z", "claude-b"))
                    .unwrap();
            }
            true
        };
        let ended = wait(
            &store,
            &log,
            100,
            "claude-b",
            Duration::from_secs(20),
            SHORT,
            &mut alive,
        );
        assert!(matches!(ended, Ended::Delivered(_)), "{ended:?}");
        assert_eq!(looks.get(), 3, "found by the look after the write");
    }

    #[test]
    fn a_session_that_is_gone_ends_the_wait_at_once_even_with_a_message_waiting() {
        let scratch = TempDir::new("message-waiter-").unwrap();
        let (store, log) = store(&scratch);
        store
            .write(&pending("m-1-00000001", "2026-11-02T00:00:01.000Z", "claude-b"))
            .unwrap();
        let ended = wait(
            &store,
            &log,
            100,
            "claude-b",
            Duration::from_secs(5),
            SHORT,
            &mut || false,
        );
        assert_eq!(ended, Ended::Gone);
        assert_eq!(store.read("m-1-00000001").unwrap().state, State::Pending);
    }

    #[test]
    fn the_status_is_that_of_the_record_that_names_the_conversation_and_was_changed_last() {
        // Passing: the one record that names it, and of two the one changed last. Failing: records that name another conversation, and no record at all.
        let scratch = TempDir::new("message-status-").unwrap();
        let sessions = scratch.path.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let mut presence = Presence::of(None, "abc");
        presence.claude_home = Some(scratch.path.clone());
        assert_eq!(presence.status(), None);
        let write = |pid: u32, sid: &str, status: &str, at: u32| {
            let text = format!(r#"{{"sessionId": "{sid}", "status": "{status}", "statusUpdatedAt": {at}}}"#);
            fs::write(sessions.join(format!("{pid}.json")), text).unwrap();
        };
        write(1, "other", "busy", 9);
        assert_eq!(presence.status(), None);
        write(2, "abc", "busy", 1);
        assert_eq!(presence.status(), Some(Status::Busy));
        write(3, "abc", "idle", 2);
        assert_eq!(presence.status(), Some(Status::Idle));
    }

    #[test]
    fn the_start_time_is_counted_from_the_last_closing_parenthesis() {
        let stat = "123 (a b) c) S 1 123 123 0 -1 4194560 100 0 0 0 1 2 0 0 20 0 1 0 987654 1000 100 18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";
        assert_eq!(parse_proc_start_ticks(stat), Some("987654".to_string()));
        assert_eq!(parse_proc_start_ticks("garbage"), None);
        assert_eq!(parse_proc_start_ticks("1 (x) S 1"), None);
        let own = procstat::read(std::process::id()).unwrap();
        assert!(parse_proc_start_ticks(&own).is_some_and(|ticks| ticks.chars().all(|c| c.is_ascii_digit())));
    }

    #[test]
    fn a_session_is_here_while_its_process_is_the_same_and_its_record_names_the_conversation() {
        // Passing: this process (alive, same start time), no agent to look for, a record that names the conversation or none. Failing: a pid that does not exist, a start time that differs, a record that names another conversation.
        let pid = i64::from(std::process::id());
        let scratch = TempDir::new("message-presence-").unwrap();
        let mut presence = Presence::of(Some(pid), "abc");
        presence.claude_home = Some(scratch.path.join(".claude"));
        assert!(presence.here());
        assert!(Presence::of(None, "abc").here());
        assert!(!Presence::of(Some(2_000_000_000), "abc").here());
        let mut wrong = Presence::of(Some(pid), "abc");
        wrong.agent = Some((pid, Some("1".to_string())));
        assert!(!wrong.here());
        let sessions = scratch.path.join(".claude/sessions");
        fs::create_dir_all(&sessions).unwrap();
        fs::write(sessions.join(format!("{pid}.json")), r#"{"sessionId": "abc"}"#).unwrap();
        let mut named = Presence::of(Some(pid), "abc");
        named.claude_home = Some(scratch.path.join(".claude"));
        assert!(named.here());
        fs::write(sessions.join(format!("{pid}.json")), r#"{"sessionId": "after-clear"}"#).unwrap();
        let mut cleared = Presence::of(Some(pid), "abc");
        cleared.claude_home = Some(scratch.path.join(".claude"));
        assert!(!cleared.here());
        // The replaced place: the record is read in the Claude home that is given (here a place that `CLAUDE_CONFIG_DIR` would name), not in `.claude` under the user's home, where a record that names another conversation lies.
        let replaced = scratch.path.join("replaced");
        fs::create_dir_all(replaced.join("sessions")).unwrap();
        fs::write(
            replaced.join("sessions").join(format!("{pid}.json")),
            r#"{"sessionId": "abc"}"#,
        )
        .unwrap();
        let mut elsewhere = Presence::of(Some(pid), "abc");
        elsewhere.claude_home = Some(replaced);
        assert!(elsewhere.here());
        let mut none = Presence::of(Some(pid), "abc");
        none.claude_home = None;
        assert!(
            none.here(),
            "no home to read means no record that names another conversation"
        );
    }
}
