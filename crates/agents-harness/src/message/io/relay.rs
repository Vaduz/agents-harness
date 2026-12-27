//! Writes a message to a resolved live target and notifies it when it can be reached: the part of `harness message send` that another command (`harness tasks`) uses to tell a session something.

use super::log::Log;
use super::notify::{Outcome, notify_oldest};
use super::peers::Sessions;
use super::salt::salt;
use super::settings;
use super::store::Store;
use crate::message::core::record::Event;
use crate::message::core::schema::Message;
use crate::message::core::target::Peer;
use crate::message::io::dirs::Dirs;

/// Writes the message from `from` to `target` (pending), logs it, and notifies the target's oldest pending message when the target is idle. The message and what the notice did, or the reason it could not be written.
/// A log line that cannot be written is told on the standard error and does not stop it: the message is the thing that matters.
pub fn relay(
    dirs: &Dirs,
    from: &str,
    target: &Peer,
    body: String,
    reply_to: Option<String>,
    sessions: &mut Sessions,
) -> Result<(Message, Outcome), String> {
    let retention = settings::read();
    let store = Store::at(&dirs.store);
    store.prepare()?;
    store.prune(retention.days);
    let now = crate::clock::now_ms();
    let message = Message::pending(now, salt(), from.to_string(), target.ident.clone(), body, reply_to);
    store.write(&message)?;
    let log = Log::in_dir(store.dir());
    if let Err(why) = log.append(&Event::Sent(message.clone()), now, retention.lines) {
        eprintln!("message: {why}");
    }
    let outcome = notify_oldest(&store, &log, retention.lines, sessions, target)?;
    Ok((message, outcome))
}
