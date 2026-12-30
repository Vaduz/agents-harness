//! What every verb that writes needs: where it was typed, the disk places, the live sessions, the sender, and the two steps they share (telling a session, and the stage-by-stage error).

use super::args::{Common, Extra};
use crate::clone_place::{Here, here};
use crate::message::cli::args::BodySource;
use crate::message::cli::body::read_body;
use crate::message::core::body::check_body;
use crate::message::core::schema::Message;
use crate::message::core::target::Peer;
use crate::message::core::tune::BODY_MAX_BYTES;
use crate::message::io::dirs::{self, Dirs};
use crate::message::io::me::{Sender, sender};
use crate::message::io::notify::Outcome;
use crate::message::io::peers::{Sessions, resolve_to};
use crate::message::io::relay::relay;
use crate::msg;
use crate::process::tmux::Unanswered;
use crate::records::io::access::{Use, access};
use crate::tasks::core::event::{By, Role};
use crate::tasks::io::store::TaskLog;

/// The place, the disk and the sessions of one command.
pub struct Setup {
    pub here: Here,
    pub dirs: Dirs,
    pub log: TaskLog,
    pub sessions: Sessions,
    peers: Result<Vec<Peer>, Unanswered>,
    pub sender: Sender,
}

/// Decides all of it. Err is the reason to stop.
pub fn setup() -> Result<Setup, String> {
    let dirs = dirs::current()?;
    let here = here();
    let mut sessions = Sessions::new();
    // Who typed it does not need the panes; a command that sends asks for them (`located`).
    let (sender, peers) = match sessions.peers() {
        Ok(peers) => (sender(&peers)?, Ok(peers)),
        Err(incomplete) => {
            let unanswered = incomplete.unanswered.clone();
            (sender(&incomplete.without_panes())?, Err(unanswered))
        }
    };
    Ok(Setup {
        log: TaskLog::of(&dirs, &here.repo),
        here,
        dirs,
        sessions,
        peers,
        sender,
    })
}

impl Setup {
    /// Says what there is to say about the records of this repository, claiming them on the way. Err is the reason they may not be used.
    pub fn records(&self, used: Use) -> Result<(), String> {
        let access = access(&self.dirs, &self.here, used);
        for note in &access.notes {
            eprintln!("{note}");
        }
        access.refusal.map_or(Ok(()), Err)
    }

    /// Who typed it, for the log.
    pub fn by(&self, role: Role) -> By {
        By {
            role,
            clone: self.here.name.clone(),
            session: Some(self.sender.ident.clone()),
        }
    }

    /// The live session `text` names (`organizer`, `worker:<number>`, …), resolved as `harness message send --to` resolves it.
    pub fn target(&self, text: &str) -> Result<Peer, String> {
        resolve_to(text, self.located()?, &self.sender.me()?, Some(&self.here.root)).cloned()
    }

    /// The live sessions with their panes, or the reason they are not known.
    pub fn located(&self) -> Result<&[Peer], String> {
        match &self.peers {
            Ok(peers) => Ok(peers),
            Err(unanswered) => Err(unanswered.clone().into()),
        }
    }

    /// Writes and sends the message to `target`.
    pub fn tell(
        &mut self,
        target: &Peer,
        body: String,
        reply_to: Option<String>,
    ) -> Result<(Message, Outcome), String> {
        check_body(&body, BODY_MAX_BYTES)?;
        relay(
            &self.dirs,
            &self.sender.ident,
            target,
            body,
            reply_to,
            &mut self.sessions,
        )
    }
}

/// The language of the text the command writes into a message: the one of the messages between agents (`[language] message`), not the display language, which the screen output keeps.
pub fn message_language() -> crate::i18n::Lang {
    crate::i18n::language::message()
}

/// What the user gave besides the text the command writes (`--body-file`, `--stdin`), read once; None when neither was given.
pub fn extra_text(common: &Common) -> Result<Option<String>, String> {
    match &common.extra {
        Extra::None => Ok(None),
        Extra::File(path) => read_body(&BodySource::File(path.clone())).map(Some),
        Extra::Stdin => read_body(&BodySource::Stdin).map(Some),
    }
}

/// The text of a message: what the command writes, and the extra the user gave after a blank line.
pub fn join_body(own: &str, extra: Option<&str>) -> String {
    match extra {
        None => own.to_string(),
        Some(extra) => format!("{own}\n\n{}", extra.trim_end()),
    }
}

/// The text of a message: what the command writes, and the extra the user gave (`--body-file`, `--stdin`) after a blank line.
pub fn body_with(own: &str, common: &Common) -> Result<String, String> {
    sendable(join_body(own, extra_text(common)?.as_deref()))
}

/// `body` as it is when it can be sent, or why not (empty, too large, a character that is refused). A command asks before the
/// send, so that it says that nothing was sent; a failure of `tell` says to look for the message and to run the command again,
/// which cannot help with a body that is never accepted.
pub fn sendable(body: String) -> Result<String, String> {
    check_body(&body, BODY_MAX_BYTES).map(|()| body)
}

/// The error for a command whose message was sent but whose record could not be written: which stage is done, and how to mend it without sending again (a retyped command would send the message twice).
fn sent_but_not_recorded(message_id: &str, why: &str, mend: &str) -> String {
    msg!(
        "tasks.sent_not_recorded",
        "メッセージは送った（{id}）が、担当の記録に書けなかった: {why}。同じコマンドをもう一度実行すると、2 回送られる。記録だけを足すには、次を実行する: {mend}",
        id = message_id,
        why = why,
        mend = mend
    )
}

/// The end of a command whose record could not be written: the stage that is done and the way to write only the record when this command sent the message, the bare reason with `--record-only` (nothing was sent).
pub fn not_recorded(common: &Common, message_id: &str, why: &str, mend: &str) -> i32 {
    if common.record_only.is_none() {
        stop(&sent_but_not_recorded(message_id, why, mend))
    } else {
        refused(why)
    }
}

/// The plan of `--check`: what would be done, and that nothing was.
pub fn plan(text: &str) -> i32 {
    println!("{text}");
    println!(
        "{}",
        msg!("tasks.checked", "--check なので何も書かず、何も送っていない。")
    );
    0
}

/// A stop before anything was sent or recorded: the reason, and that nothing was.
pub fn refused(reason: &str) -> i32 {
    stop(reason);
    eprintln!("{}", msg!("tasks.nothing_done", "何も送らず、何も記録していない。"));
    1
}

/// A send that failed: the message may already be in the store, and nothing was recorded.
pub fn send_failed(reason: &str) -> i32 {
    stop(reason);
    eprintln!(
        "{}",
        msg!(
            "tasks.send_failed",
            "担当の記録には何も書いていない。harness message list で、メッセージが残っているかを確認する。残っていれば、同じコマンドに --record-only <その id> を付けて実行する。無ければ、同じコマンドをもう一度実行する。"
        )
    );
    1
}

/// The reason printed for a stop, with the command's name.
pub fn stop(reason: &str) -> i32 {
    eprintln!("tasks: {reason}");
    1
}
