//! `read`: what a reader sees, who may see it, and that it works where nothing can be written
//! (→ docs/decisions/message.md#あて先の名前は-5-つの形を受け正規の識別子に解決する).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::setup::organizer_and_worker;
use crate::agent_world::{Agent, Kind, World, wait_until};

fn send(from: &Agent, to: &str, body: &str, more: &str) -> (i32, String) {
    let file = from.dir.join("body.txt");
    fs::write(&file, body).unwrap();
    from.run(&format!("message send --to {to} --body-file {} {more}", file.display()))
}

#[test]
fn the_addressee_reads_the_body_and_the_way_to_reply_and_a_second_read_finds_nothing_new() {
    let Some(mut world) = World::new("msg-read") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    assert_eq!(send(&worker, "organizer", "報告: 完了\n詳細は Issue に書いた", "").0, 0);
    assert!(wait_until(|| organizer.received().len() == 1));
    let id = world.messages()[0]["id"].as_str().unwrap().to_string();
    // The addressee reads by the id in the notice.
    let (code, out) = organizer.run(&format!("message read {id}"));
    assert_eq!(code, 0, "{out}");
    for want in [
        format!("id: {id}"),
        "from: codex-019a1b2c-cccc-dddd (role worker, clone site2, codex)".to_string(),
        "報告: 完了\n詳細は Issue に書いた".to_string(),
        format!("harness message send --to codex-019a1b2c-cccc-dddd --reply-to {id} --body-file"),
    ] {
        assert!(out.contains(&want), "{want}: {out}");
    }
    // It is marked read, and the log says so; a read with no id then has nothing unread to show.
    assert!(world.messages()[0]["readAt"].is_string(), "{:?}", world.messages());
    assert!(
        world
            .log()
            .iter()
            .any(|line| line["event"] == "read" && line["id"] == id.as_str())
    );
    let (code, out) = organizer.run("message read");
    assert_eq!((code, out.trim()), (0, "no unread messages"), "{out}");
    // The JSON form carries the sender's facts and the command.
    let (_, json) = organizer.run(&format!("message read {id} --json"));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["messages"][0]["fromInfo"]["role"], "worker");
    assert!(json["messages"][0]["reply"].as_str().unwrap().contains("--reply-to"));
}

#[test]
fn a_reply_names_the_message_it_answers_and_the_sender_can_read_what_it_sent() {
    let Some(mut world) = World::new("msg-reply") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    assert_eq!(send(&organizer, "worker:2", "Issue を渡す", "").0, 0);
    assert!(wait_until(|| worker.received().len() == 1));
    let first = world.messages()[0]["id"].as_str().unwrap().to_string();
    assert!(world.wait_status(&worker.ident(), "idle"));
    let (code, out) = send(&worker, "organizer", "受けた", &format!("--reply-to {first}"));
    assert_eq!(code, 0, "{out}");
    let reply = world
        .messages()
        .into_iter()
        .find(|m| m["replyTo"] == first.as_str())
        .expect("the reply");
    assert_eq!(reply["to"], "claude-a81b0311-aaaa-bbbb");
    // The sender of the first message can read it back, and sees no way to reply to itself.
    let (code, out) = organizer.run(&format!("message read {first}"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Issue を渡す") && !out.contains("--body-file"), "{out}");
}

#[test]
fn a_session_that_is_neither_end_of_a_message_cannot_read_it_and_is_told_nothing_about_it() {
    let Some(mut world) = World::new("msg-private") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let other = world.agent(
        Kind::Claude,
        "t",
        "77770000-eeee-ffff",
        Some("worker"),
        &world.clone_dir("site3"),
    );
    assert_eq!(send(&worker, "organizer", "二人だけの話", "").0, 0);
    let id = world.messages()[0]["id"].as_str().unwrap().to_string();
    // Passing: both ends read it. Failing: a third session, whether the id exists or not, gets the same answer.
    assert_eq!(organizer.run(&format!("message read {id}")).0, 0);
    assert_eq!(worker.run(&format!("message read {id}")).0, 0);
    let (code_real, real) = other.run(&format!("message read {id}"));
    let (code_none, none) = other.run("message read m-1-00000000");
    assert_eq!((code_real, code_none), (1, 1), "{real} {none}");
    assert!(!real.contains("二人だけの話"), "{real}");
    assert_eq!(real.replace(&id, "X"), none.replace("m-1-00000000", "X"));
    // Nor does `list` show it, and nothing is unread for the third session.
    let (_, listed) = other.run("message list");
    assert!(!listed.contains(&id), "{listed}");
    assert_eq!(other.run("message read").1.trim(), "no unread messages");
}

#[test]
fn read_works_where_the_store_cannot_be_written_and_the_message_stays_unread() {
    let Some(mut world) = World::new("msg-readonly") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    assert_eq!(send(&organizer, "worker:2", "読むだけ", "").0, 0);
    assert!(wait_until(|| worker.received().len() == 1));
    let id = world.messages()[0]["id"].as_str().unwrap().to_string();
    let store = world.store();
    for dir in [store.join("locks"), store.clone()] {
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    }
    // The command as Codex's sandbox sees it: no agent above it, the conversation id only in the environment.
    let (code, out) = world.orphan(&["message", "read", &id], &[("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")]);
    for dir in [store.clone(), store.join("locks")] {
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("読むだけ"), "{out}");
    assert!(
        world.messages()[0].get("readAt").is_none(),
        "does not count as read where it cannot be written"
    );
}
