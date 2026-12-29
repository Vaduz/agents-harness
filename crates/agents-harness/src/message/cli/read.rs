//! `harness message read [<id>…] [--json]`: shows the messages the reader sent or received, and marks the received ones read.
//!
//! Only the reader's own messages are shown: one addressed to the reader, or sent by the reader. Another session's message is answered exactly as a message that does not exist is, so the id of a message
//! says nothing about who it is between. With no id, every received message not yet read is shown. Showing only reads; marking a message read writes the store, and where that cannot be written (inside
//! Codex's sandbox) it is given up in silence, so the command works there (→ docs/decisions/message.md#あて先の名前は-5-つの形を受け正規の識別子に解決する).

use serde_json::{Value, json};

use crate::iso;
use crate::message::core::record::Event;
use crate::message::core::schema::Message;
use crate::message::core::target::Peer;
use crate::message::io::deliver::HARNESS;
use crate::message::io::dirs;
use crate::message::io::log::Log;
use crate::message::io::me::reader;
use crate::message::io::peers::{Incomplete, Sessions};
use crate::message::io::store::Store;
use crate::msg;

use crate::message::io::settings;

/// The command that answers `message`, with the body to come from a file (a body on the command line would be read as part of the command).
pub fn reply_command(message: &Message) -> String {
    format!(
        "harness message send --to {} --reply-to {} --body-file <{}>",
        message.from,
        message.id,
        msg!("message.reply_file", "返信の本文を書いたファイル")
    )
}

/// Whether `message` can be answered with `send`: not when `harness` wrote it, because `send` does not accept `harness` as `--to`.
fn answerable(message: &Message) -> bool {
    message.from != HARNESS
}

/// What is known of the sender of a message: its role, its clone and its CLI, from the live sessions, or that it is not alive. `harness` is never a session.
fn sender_info(from: &str, peers: &[Peer]) -> String {
    if from == HARNESS {
        return msg!(
            "message.sender_harness",
            "{from}（ハーネス自身。セッションではない）",
            from = from
        );
    }
    let kind = from.split('-').next().unwrap_or_default();
    match peers.iter().find(|peer| peer.ident == from) {
        Some(peer) => {
            let clone = peer.cwd.rsplit('/').next().unwrap_or_default();
            msg!(
                "message.sender_info",
                "{from}（役割 {role}・clone {clone}・{kind}）",
                from = from,
                role = peer.role.clone().unwrap_or_else(|| "-".to_string()),
                clone = clone,
                kind = kind
            )
        }
        None => msg!(
            "message.sender_gone",
            "{from}（一覧に無い。終了したか、harness が起動していないセッション）",
            from = from
        ),
    }
}

/// The text of one message.
pub fn render(message: &Message, me: &str, peers: &[Peer]) -> String {
    let mut lines = vec![
        format!("id: {}", message.id),
        format!("from: {}", sender_info(&message.from, peers)),
        format!("to: {}", message.to),
        format!("sent: {}", message.sent_at),
    ];
    if let Some(reply_to) = &message.reply_to {
        lines.push(format!("reply-to: {reply_to}"));
    }
    lines.push("---".to_string());
    lines.push(message.body.trim_end_matches('\n').to_string());
    lines.push("---".to_string());
    if message.to == me {
        if answerable(message) {
            lines.push(msg!(
                "message.reply_with",
                "返信: {command}",
                command = reply_command(message)
            ));
        } else if message.reply_to.is_some() {
            // The answer to an entry of the outbox that could not be delivered.
            lines.push(msg!(
                "message.no_reply",
                "返信は要らない（harness からの答え）。reply-to の件の --to を直して、送り直す"
            ));
        } else {
            // A notice of the watch: nothing was sent that could be sent again.
            lines.push(msg!(
                "message.no_reply_notice",
                "返信は要らない（harness からの知らせ）"
            ));
        }
    }
    lines.join("\n")
}

/// The JSON of one message, with the sender's facts and the reply command (none for a message from `harness`).
fn render_json(message: &Message, me: &str, peers: &[Peer]) -> Value {
    let mut value = message.to_json();
    let from = peers.iter().find(|peer| peer.ident == message.from);
    value["fromInfo"] = json!({
        "agent": message.from.split('-').next(),
        "role": from.and_then(|peer| peer.role.clone()),
        "clone": from.map(|peer| peer.cwd.rsplit('/').next().unwrap_or_default().to_string()),
        "live": from.is_some(),
    });
    if message.to == me && answerable(message) {
        value["reply"] = json!(reply_command(message));
    }
    value
}

/// Marks `message` read by `me` and logs it. Given up in silence when the store cannot be written: reading must work where nothing can be written.
fn mark_read(store: &Store, log: &Log, lines: usize, message: &Message) {
    let Ok(_held) = store.lock_target(&message.to) else {
        return;
    };
    let Some(mut current) = store.read(&message.id) else {
        return;
    };
    if current.read_at.is_some() {
        return;
    }
    let now = crate::clock::now_ms();
    current.read_at = Some(iso::format(now));
    if store.write(&current).is_ok() {
        let _ = log.append(&Event::Read { id: message.id.clone() }, now, lines);
    }
}

/// Runs `harness message read`.
pub fn run(ids: &[String], json_form: bool) -> i32 {
    let dirs = match dirs::current() {
        Ok(dirs) => dirs,
        Err(why) => {
            eprintln!("message: {why}");
            return 1;
        }
    };
    let mut sessions = Sessions::new();
    // Reading shows who sent what; no pane is looked at.
    let peers = sessions.peers().unwrap_or_else(Incomplete::without_panes);
    let me = match reader(&peers) {
        Ok(me) => me,
        Err(why) => {
            eprintln!("message: {why}");
            return 1;
        }
    };
    let store = Store::at(&dirs.store);
    let mut code = 0;
    let shown: Vec<Message> = if ids.is_empty() {
        store
            .all()
            .into_iter()
            .filter(|message| message.to == me && message.read_at.is_none())
            .collect()
    } else {
        ids.iter()
            .filter_map(|id| {
                let found = store.read(id).filter(|message| message.to == me || message.from == me);
                if found.is_none() {
                    code = 1;
                    eprintln!(
                        "message: {}",
                        msg!(
                            "message.not_yours",
                            "{id} は無い（無いか、自分宛てでも自分が送ったものでもない）",
                            id = id
                        )
                    );
                }
                found
            })
            .collect()
    };
    if json_form {
        let list: Vec<Value> = shown.iter().map(|message| render_json(message, &me, &peers)).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "messages": list })).unwrap_or_default()
        );
    } else if shown.is_empty() {
        println!("{}", msg!("message.none_unread", "読んでいないメッセージは無い"));
    } else {
        let blocks: Vec<String> = shown.iter().map(|message| render(message, &me, &peers)).collect();
        println!("{}", blocks.join("\n\n"));
    }
    let retention = settings::read();
    let log = Log::in_dir(store.dir());
    for message in shown.iter().filter(|message| message.to == me) {
        mark_read(&store, &log, retention.lines, message);
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::State;

    fn message() -> Message {
        Message {
            id: "m-1-12345678".into(),
            from: "codex-019a".into(),
            to: "claude-a81b".into(),
            body: "完了した\n2 行目\n".into(),
            sent_at: "2026-11-02T00:00:00.000Z".into(),
            reply_to: Some("m-0-aaaaaaaa".into()),
            state: State::Pending,
            read_at: None,
        }
    }

    fn peer() -> Peer {
        Peer {
            ident: "codex-019a".into(),
            agent: "codex".into(),
            session_id: "019a".into(),
            pid: 1,
            pane: Some("%2".into()),
            tmux_session: Some("main".into()),
            role: Some("worker".into()),
            cwd: "/w/site2".into(),
            status: crate::session_status::Status::Idle,
            status_at_ms: None,
        }
    }

    #[test]
    fn a_received_message_shows_everything_and_how_to_answer_and_a_sent_one_does_not_offer_to_answer() {
        let text = render(&message(), "claude-a81b", &[peer()]);
        for want in [
            "id: m-1-12345678",
            "役割 worker",
            "clone site2",
            "codex",
            "to: claude-a81b",
            "sent: 2026-11-02T00:00:00.000Z",
            "reply-to: m-0-aaaaaaaa",
            "完了した\n2 行目\n---",
            "harness message send --to codex-019a --reply-to m-1-12345678 --body-file",
        ] {
            assert!(text.contains(want), "{want}: {text}");
        }
        let sent = render(&message(), "codex-019a", &[peer()]);
        assert!(!sent.contains("--body-file"), "{sent}");
        // A sender no longer alive is named as such.
        assert!(render(&message(), "claude-a81b", &[]).contains("一覧に無い"));
    }

    #[test]
    fn the_json_carries_the_sender_facts_and_the_reply_only_for_a_received_message() {
        let received = render_json(&message(), "claude-a81b", &[peer()]);
        assert_eq!(received["fromInfo"]["role"], "worker");
        assert_eq!(received["fromInfo"]["clone"], "site2");
        assert_eq!(received["fromInfo"]["live"], true);
        assert!(
            received["reply"]
                .as_str()
                .unwrap()
                .starts_with("harness message send --to codex-019a")
        );
        let sent = render_json(&message(), "codex-019a", &[]);
        assert!(sent.get("reply").is_none() && sent["fromInfo"]["live"] == false);
        assert_eq!(received["body"], "完了した\n2 行目\n");
    }

    #[test]
    fn a_message_from_harness_offers_no_reply_command_and_one_from_a_session_offers_one_that_send_accepts() {
        // `send` takes no `harness` as `--to`, so the command must not be shown for it.
        assert!(crate::message::core::target::parse_query(HARNESS).is_err());
        // The pair: an answer to an entry of the outbox (with `reply-to`) asks for it to be sent again; a notice of the watch (without) does not.
        for (reply_to, resend) in [(Some("m-0-aaaaaaaa"), true), (None, false)] {
            let mut answer = message();
            answer.from = HARNESS.to_string();
            answer.reply_to = reply_to.map(str::to_string);
            let text = render(&answer, "claude-a81b", &[]);
            assert!(!text.contains("--body-file") && !text.contains("send --to"), "{text}");
            assert!(text.contains("返信は要らない"), "{text}");
            assert_eq!(text.contains("送り直す"), resend, "{text}");
            assert_eq!(text.contains("reply-to"), resend, "{text}");
            assert!(
                text.contains("harness（ハーネス自身") && !text.contains("一覧に無い"),
                "{text}"
            );
            let json = render_json(&answer, "claude-a81b", &[]);
            assert!(json.get("reply").is_none(), "{json}");
        }
        // The command shown for a session names a `--to` that `send` accepts.
        let mut session = message();
        session.from = "codex-019a1b2c-0000-7000-8000-000000000000".to_string();
        let shown = reply_command(&session);
        let to = shown.split_whitespace().nth(4).unwrap();
        assert!(crate::message::core::target::parse_query(to).is_ok(), "{shown}");
    }
}
