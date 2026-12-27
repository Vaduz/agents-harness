//! The record of a session's failed turns in the store, and what `message-wait` does after one: wait, then take what the session has not read
//! (→ docs/decisions/message.md#api-の失敗で終わったターンの後は間隔を空けて読んでいないメッセージで動かし直す).
//!
//! The record is one file for each session (`failures/<ident>`), written under the target's lock. A turn that ends normally removes it. The hook that sleeps for a failure does not take the waiter lock, so a
//! `send` to the idle session types its notice as it does without a hook.

use std::fs;
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::log::Log;
use super::notify::{log_notified, mark_notified};
use super::store::{Store, write_private};
use super::waiter::Presence;
use crate::message::core::retry::{Failures, delay_after, puts_off};
use crate::message::core::schema::{Message, State, Via};

/// The record of `ident`. None when there is none.
pub fn recorded(store: &Store, ident: &str) -> Option<Failures> {
    Failures::parse(&fs::read_to_string(store.failure_path(ident)).ok()?)
}

/// Counts one more failure of `ident`, with a new token. The reason if the lock or the file could not be used.
pub fn count_failure(store: &Store, ident: &str) -> Result<Failures, String> {
    let _held = store.lock_target(ident)?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let failures = Failures {
        count: recorded(store, ident)
            .map_or(0, |before| before.count)
            .saturating_add(1),
        token: format!("{}-{nanos}", std::process::id()),
    };
    write_private(&store.failure_path(ident), failures.line().as_bytes())?;
    Ok(failures)
}

/// Forgets the failures of `ident`: a turn ended normally.
pub fn forget(store: &Store, ident: &str) {
    let _ = fs::remove_file(store.failure_path(ident));
}

/// Takes everything `ident` has not read, pending or notified, oldest first: the pending ones are marked notified (way `rewake`), and each is written to the log. Nothing is taken when `failures` is no
/// longer the record, which is looked at inside the same lock a newer failure takes.
pub fn claim_unread(store: &Store, log: &Log, max_lines: usize, ident: &str, failures: &Failures) -> Vec<Message> {
    let Ok(_held) = store.lock_target(ident) else {
        return Vec::new();
    };
    if recorded(store, ident).as_ref() != Some(failures) {
        return Vec::new();
    }
    let mut claimed = Vec::new();
    for mut message in store.all() {
        if message.to != ident || message.read_at.is_some() {
            continue;
        }
        if message.state == State::Pending {
            if mark_notified(store, log, max_lines, &mut message, Via::Rewake).is_err() {
                continue;
            }
        } else {
            log_notified(log, max_lines, &message.id, Via::Rewake, crate::clock::now_ms());
        }
        claimed.push(message);
    }
    claimed
}

/// What a failed turn leaves the hook to do.
pub struct AfterFailure<'a> {
    pub store: &'a Store,
    pub log: &'a Log,
    pub max_lines: usize,
    pub ident: &'a str,
    /// The delays between the failures in a row and the wake.
    pub delays: &'a [Duration],
    /// The longest the hook runs, and how often it looks.
    pub limit: Duration,
    pub step: Duration,
}

/// Counts this failure, waits its delay, and returns what to wake the session for. Empty, so that nothing wakes, when there is no delay for this many failures, when the session is gone, when another
/// failure or a normal turn replaced the record meanwhile, when the session has nothing unread, or when the limit passed while the wake was put off.
pub fn wait_after_failure(after: &AfterFailure, presence: &mut Presence) -> Vec<Message> {
    let Ok(failures) = count_failure(after.store, after.ident) else {
        return Vec::new();
    };
    let Some(delay) = delay_after(failures.count, after.delays) else {
        return Vec::new();
    };
    let start = Instant::now();
    loop {
        if !presence.here() || recorded(after.store, after.ident).as_ref() != Some(&failures) {
            return Vec::new();
        }
        let elapsed = start.elapsed();
        if elapsed >= delay && !puts_off(presence.status().as_ref()) {
            return claim_unread(after.store, after.log, after.max_lines, after.ident, &failures);
        }
        if elapsed >= after.limit {
            return Vec::new();
        }
        let left = delay.saturating_sub(elapsed);
        let nap = if left.is_zero() {
            after.step
        } else {
            after.step.min(left)
        };
        sleep(nap.max(Duration::from_millis(1)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    fn store(scratch: &TempDir) -> (Store, Log) {
        let store = Store::at(&scratch.path.join("m"));
        store.prepare().unwrap();
        let log = Log::in_dir(store.dir());
        (store, log)
    }

    fn message(id: &str, to: &str, state: State, read_at: Option<&str>) -> Message {
        Message {
            id: id.to_string(),
            from: "codex-a".into(),
            to: to.to_string(),
            body: "本文".into(),
            sent_at: format!("2026-12-07T00:00:00.{}Z", &id[2..3]),
            reply_to: None,
            state,
            read_at: read_at.map(str::to_string),
        }
    }

    fn typed() -> State {
        State::Notified {
            at: "t".into(),
            via: Via::Pane,
        }
    }

    #[test]
    fn the_failures_are_counted_in_a_row_and_a_normal_turn_starts_them_again() {
        let scratch = TempDir::new("message-retry-").unwrap();
        let (store, _) = store(&scratch);
        assert_eq!(recorded(&store, "claude-b"), None);
        let first = count_failure(&store, "claude-b").unwrap();
        let second = count_failure(&store, "claude-b").unwrap();
        assert_eq!((first.count, second.count), (1, 2));
        assert_ne!(first.token, second.token);
        // Another session has its own count.
        assert_eq!(count_failure(&store, "claude-c").unwrap().count, 1);
        forget(&store, "claude-b");
        assert_eq!(recorded(&store, "claude-b"), None);
        let again = count_failure(&store, "claude-b").unwrap();
        assert_eq!(again.count, 1);
        // The same count with another token: a hook that slept for the first one sees that it was replaced.
        assert_ne!(again, first);
    }

    #[test]
    fn everything_unread_is_taken_and_what_was_read_or_is_for_another_session_is_not() {
        let scratch = TempDir::new("message-retry-").unwrap();
        let (store, log) = store(&scratch);
        // Passing: pending, and notified but never read. Failing: read, for another session.
        for one in [
            message("m-1-00000001", "claude-b", State::Pending, None),
            message("m-2-00000002", "claude-b", typed(), None),
            message("m-3-00000003", "claude-b", typed(), Some("t")),
            message("m-4-00000004", "claude-c", State::Pending, None),
        ] {
            store.write(&one).unwrap();
        }
        let failures = count_failure(&store, "claude-b").unwrap();
        let ids: Vec<String> = claim_unread(&store, &log, 100, "claude-b", &failures)
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["m-1-00000001", "m-2-00000002"]);
        let marked = store.read("m-1-00000001").unwrap().state;
        assert!(matches!(marked, State::Notified { via: Via::Rewake, .. }), "{marked:?}");
        // The one typed before keeps the way it was notified.
        assert_eq!(store.read("m-2-00000002").unwrap().state, typed());
        assert_eq!(store.read("m-4-00000004").unwrap().state, State::Pending);
        assert_eq!(log.lines().len(), 2, "{:?}", log.lines());
        // A record that was replaced takes nothing.
        count_failure(&store, "claude-b").unwrap();
        assert!(claim_unread(&store, &log, 100, "claude-b", &failures).is_empty());
    }

    /// One run of the wait with short delays. `meanwhile` runs on another thread while the hook sleeps.
    fn run(store: &Store, log: &Log, delays: &[Duration], meanwhile: impl FnOnce(&Store) + Send) -> Vec<String> {
        let after = AfterFailure {
            store,
            log,
            max_lines: 100,
            ident: "claude-b",
            delays,
            limit: Duration::from_secs(20),
            step: Duration::from_millis(10),
        };
        std::thread::scope(|scope| {
            let before = recorded(store, "claude-b");
            scope.spawn(move || {
                while recorded(store, "claude-b") == before {
                    sleep(Duration::from_millis(5));
                }
                meanwhile(store);
            });
            wait_after_failure(&after, &mut Presence::of(None, "b"))
                .into_iter()
                .map(|m| m.id)
                .collect()
        })
    }

    #[test]
    fn the_wake_comes_after_the_delay_and_not_when_something_replaced_the_failure_meanwhile() {
        let scratch = TempDir::new("message-retry-").unwrap();
        let (store, log) = store(&scratch);
        let delays = [Duration::from_millis(600)];
        let held = message("m-1-00000001", "claude-b", State::Pending, None);
        store.write(&held).unwrap();
        // Passing: nothing else happens, so the held message wakes the session once the delay passed.
        let start = Instant::now();
        assert_eq!(run(&store, &log, &delays, |_| {}), ["m-1-00000001"]);
        assert!(start.elapsed() >= delays[0], "{:?}", start.elapsed());
        // Failing: a normal turn cleared the record while the hook slept; a newer failure replaced it; the message was read; this many failures have no delay.
        forget(&store, "claude-b");
        assert!(run(&store, &log, &delays, |store| forget(store, "claude-b")).is_empty());
        assert!(
            run(&store, &log, &delays, |store| {
                count_failure(store, "claude-b").unwrap();
            })
            .is_empty()
        );
        forget(&store, "claude-b");
        let read = held.clone();
        assert!(
            run(&store, &log, &delays, move |store| {
                store
                    .write(&Message {
                        read_at: Some("t".into()),
                        ..read
                    })
                    .unwrap();
            })
            .is_empty()
        );
        store.write(&held).unwrap();
        // Failing: the session is gone (no process has this pid), so the hook ends without taking the message.
        forget(&store, "claude-b");
        let after = AfterFailure {
            store: &store,
            log: &log,
            max_lines: 100,
            ident: "claude-b",
            delays: &delays,
            limit: Duration::from_secs(20),
            step: Duration::from_millis(10),
        };
        assert!(wait_after_failure(&after, &mut Presence::of(Some(2_000_000_000), "b")).is_empty());
        assert_eq!(store.read("m-1-00000001").unwrap().state, State::Pending);
        // The count is 1 now, so this failure is the second, and there is only one delay.
        assert!(run(&store, &log, &delays, |_| {}).is_empty());
        assert_eq!(store.read("m-1-00000001").unwrap().state, State::Pending);
    }
}
