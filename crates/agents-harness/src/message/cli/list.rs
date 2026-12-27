//! `harness message list [--pending] [--with <宛先>] [--json]`: the messages the reader sent or received, without their bodies.

use serde_json::{Value, json};

use crate::message::core::schema::{Message, State};
use crate::message::core::target::{Me, Peer, parse_query, resolve};
use crate::message::io::dirs;
use crate::message::io::me::reader;
use crate::message::io::peers::{Incomplete, Sessions, worker_clone_in};
use crate::message::io::store::Store;
use crate::msg;

/// How the message stands for the reader: pending (no notice yet), notified, or read.
fn stand(message: &Message) -> &'static str {
    if message.read_at.is_some() {
        "read"
    } else if message.state == State::Pending {
        "pending"
    } else {
        "notified"
    }
}

/// The identifier `--with` names: `text` resolved against the live sessions, and when it names none of them (the other side may have ended), the text itself, which then matches an identifier by its start.
fn with_filter(text: &str, me: &str, peers: &[Peer]) -> String {
    let session = peers
        .iter()
        .find(|peer| peer.ident == me)
        .and_then(|peer| peer.tmux_session.clone());
    let me = Me {
        ident: me.to_string(),
        tmux_session: session,
    };
    let clone = match parse_query(text) {
        Ok(query) => worker_clone_in(&query, crate::config::repo_root::root()),
        Err(_) => None,
    };
    resolve(text, peers, &me, clone.as_deref()).map_or_else(|_| text.to_string(), |peer| peer.ident.clone())
}

/// The messages of `me` that pass the filters, oldest first.
fn pick(all: Vec<Message>, me: &str, pending: bool, with: Option<&str>) -> Vec<Message> {
    all.into_iter()
        .filter(|message| message.from == me || message.to == me)
        .filter(|message| !pending || stand(message) == "pending")
        .filter(|message| {
            with.is_none_or(|other| {
                let side = if message.from == me { &message.to } else { &message.from };
                side.starts_with(other)
            })
        })
        .collect()
}

/// One line for a person: the direction, the other side, the time, how it stands, and the id.
fn line(message: &Message, me: &str) -> String {
    let (arrow, other) = if message.from == me {
        ("→", &message.to)
    } else {
        ("←", &message.from)
    };
    [
        message.id.as_str(),
        arrow,
        other.as_str(),
        message.sent_at.as_str(),
        stand(message),
        message.reply_to.as_deref().unwrap_or("-"),
    ]
    .join("\t")
}

/// The JSON of one message without its body.
fn without_body(message: &Message) -> Value {
    let mut value = message.to_json();
    if let Some(object) = value.as_object_mut() {
        object.remove("body");
        object.insert("stand".into(), json!(stand(message)));
    }
    value
}

/// Runs `harness message list`.
pub fn run(pending: bool, with: Option<&str>, json_form: bool) -> i32 {
    let dirs = match dirs::current() {
        Ok(dirs) => dirs,
        Err(why) => {
            eprintln!("message: {why}");
            return 1;
        }
    };
    // With tmux silent, `--with` still matches identifiers; only the names that need a pane or a tmux session find nothing.
    let peers = Sessions::new().peers().unwrap_or_else(Incomplete::without_panes);
    let me = match reader(&peers) {
        Ok(me) => me,
        Err(why) => {
            eprintln!("message: {why}");
            return 1;
        }
    };
    let filter = with.map(|text| with_filter(text, &me, &peers));
    let shown = pick(Store::at(&dirs.store).all(), &me, pending, filter.as_deref());
    if json_form {
        let list: Vec<Value> = shown.iter().map(without_body).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "messages": list })).unwrap_or_default()
        );
    } else if shown.is_empty() {
        println!("{}", msg!("message.list_none", "該当するメッセージは無い"));
    } else {
        println!("{}", msg!("message.list_columns", "id\t向き\t相手\t時刻\t状態\t返信先"));
        for message in &shown {
            println!("{}", line(message, &me));
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::Via;

    fn message(id: &str, from: &str, to: &str, state: State, read: bool) -> Message {
        Message {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            body: "秘密の本文".into(),
            sent_at: format!("2026-11-02T00:00:0{}.000Z", &id[2..3]),
            reply_to: None,
            state,
            read_at: read.then(|| "t".to_string()),
        }
    }

    fn notified() -> State {
        State::Notified {
            at: "t".into(),
            via: Via::Pane,
        }
    }

    #[test]
    fn only_the_readers_own_messages_pass_and_the_filters_narrow_them() {
        let all = vec![
            message("m-1-00000001", "codex-a", "claude-me", State::Pending, false),
            message("m-2-00000002", "claude-me", "codex-a", notified(), false),
            message("m-3-00000003", "codex-b", "claude-me", notified(), true),
            message("m-4-00000004", "codex-a", "codex-b", State::Pending, false),
        ];
        let ids = |pending, with: Option<&str>| -> Vec<String> {
            pick(all.clone(), "claude-me", pending, with)
                .into_iter()
                .map(|m| m.id)
                .collect()
        };
        // Passing: mine only (the 4th is between two others and never appears); --pending keeps what has no notice and is unread; --with keeps one other side.
        assert_eq!(ids(false, None), ["m-1-00000001", "m-2-00000002", "m-3-00000003"]);
        assert_eq!(ids(true, None), ["m-1-00000001"]);
        assert_eq!(ids(false, Some("codex-a")), ["m-1-00000001", "m-2-00000002"]);
        assert_eq!(ids(false, Some("codex-b")), ["m-3-00000003"]);
        assert!(ids(true, Some("codex-b")).is_empty());
    }

    #[test]
    fn a_line_shows_the_direction_and_the_state_and_the_json_has_no_body() {
        let sent = message("m-2-00000002", "claude-me", "codex-a", notified(), false);
        let got = message("m-3-00000003", "codex-b", "claude-me", notified(), true);
        assert_eq!(
            line(&sent, "claude-me").split('\t').collect::<Vec<_>>()[1..3],
            ["→", "codex-a"]
        );
        let columns: Vec<String> = line(&got, "claude-me").split('\t').map(str::to_string).collect();
        assert_eq!(
            (columns[1].as_str(), columns[2].as_str(), columns[4].as_str()),
            ("←", "codex-b", "read")
        );
        let json = without_body(&sent);
        assert!(json.get("body").is_none() && json["stand"] == "notified" && json["id"] == "m-2-00000002");
        assert!(!line(&sent, "claude-me").contains("秘密"));
    }
}
