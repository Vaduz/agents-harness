//! Notifying a target of its oldest pending message: under the target's lock, type the notice, and on success mark the message notified and log it.
//!
//! One notice is typed per call, for the oldest message waiting for that target. The target answers it with `harness message read`, which with no id shows every message it has not read, so one
//! notice is enough for all of them; and after a line is typed the target is no longer idle, so a second line would be held anyway. The lock makes a message get one notice even when two senders
//! try at once: the second finds it already notified (→ docs/decisions/message.md#通知はあて先が-idle-のときだけ決まった-1-行をペインへ打つ).

use super::log::Log;
use super::peers::Sessions;
use super::store::Store;
use super::type_in::{Typed, type_notice};
use crate::iso;
use crate::launch::CLAUDE;
use crate::message::core::notify::{Hold, notice_line};
use crate::message::core::record::Event;
use crate::message::core::schema::{Message, State, Via};
use crate::message::core::target::Peer;

/// What a try came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// This message got the notice.
    Notified(String),
    /// Nothing was typed, with the message that stays pending and why.
    Held(String, Hold),
    /// The notice was typed but not seen to arrive. The message stays pending.
    Failed(String, String),
    /// tmux did not say what became of the keys, so whether the notice arrived is not known. The message does not stay pending: nothing types it again.
    Unknown(String, String),
    /// Nothing was typed because a hook is waiting for the target (Claude's `message-wait`) and wakes it by itself. The message stays pending until the hook marks it notified.
    Waiting(String),
    /// No message is waiting for the target.
    Nothing,
}

/// Writes `message` as notified by `via` and logs it. The reason if the store could not be written; a log line that cannot be written does not stop it. The caller holds the lock of the target.
pub fn mark_notified(
    store: &Store,
    log: &Log,
    max_lines: usize,
    message: &mut Message,
    via: Via,
) -> Result<(), String> {
    let now = crate::clock::now_ms();
    message.state = State::Notified {
        at: iso::format(now),
        via,
    };
    store.write(message)?;
    log_notified(log, max_lines, &message.id, via, now);
    Ok(())
}

/// Logs that the addressee of `id` was notified by `via` at `now_ms`.
pub fn log_notified(log: &Log, max_lines: usize, id: &str, via: Via, now_ms: i64) {
    let _ = log.append(
        &Event::Notified {
            id: id.to_string(),
            via,
        },
        now_ms,
        max_lines,
    );
}

fn log_failed(log: &Log, max_lines: usize, id: &str, reason: &str) {
    let _ = log.append(
        &Event::Failed {
            id: id.to_string(),
            reason: reason.to_string(),
        },
        crate::clock::now_ms(),
        max_lines,
    );
}

/// Tries to notify `target` of its oldest pending message. The reason if the lock or the store could not be used.
pub fn notify_oldest(
    store: &Store,
    log: &Log,
    max_lines: usize,
    sessions: &mut Sessions,
    target: &Peer,
) -> Result<Outcome, String> {
    let _held = store.lock_target(&target.ident)?;
    let Some(mut message) = store.pending_for(&target.ident).into_iter().next() else {
        return Ok(Outcome::Nothing);
    };
    // A Claude that has a hook waiting is woken by the hook, which is not stopped by a busy or a waiting state and does not touch the screen. The probe is made inside the target's lock, and the hook marks
    // its messages notified inside the same lock, so a message is woken for or typed for, never both.
    if target.agent == CLAUDE && store.waiter_held(&target.ident) {
        return Ok(Outcome::Waiting(message.id));
    }
    let line = notice_line(&message.id, &message.from);
    let pid = target.pid;
    let typed = type_notice(target, &line, &message.id, &mut || sessions.state_of(pid));
    match typed {
        Typed::Held(hold) => Ok(Outcome::Held(message.id, hold)),
        Typed::Failed(reason) | Typed::Unconfirmed(reason) => {
            log_failed(log, max_lines, &message.id, &reason);
            Ok(Outcome::Failed(message.id, reason))
        }
        // No later try may type it again, so it stops being pending; it stays unread, and the log and the caller have the reason.
        Typed::Unknown(reason) => {
            mark_notified(store, log, max_lines, &mut message, Via::Pane)?;
            log_failed(log, max_lines, &message.id, &reason);
            Ok(Outcome::Unknown(message.id, reason))
        }
        Typed::Sent => {
            mark_notified(store, log, max_lines, &mut message, Via::Pane)?;
            Ok(Outcome::Notified(message.id))
        }
    }
}
