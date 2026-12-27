//! Sending and delivering while tmux does not answer one question: nothing is typed, and what waits is kept.

use std::fs;

use super::hooks::payload;
use super::setup::organizer_and_worker;
use crate::agent_world::World;
use crate::common::silent_tmux::{LOST, answer_lost, refuse};

#[test]
fn nothing_is_typed_while_tmux_does_not_say_when_a_key_was_last_pressed() {
    let Some(mut world) = World::new("msg-silent-clients") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    answer_lost(&world.scratch.path.join("bin"), "list-clients");
    let (code, out) = organizer.run("message send --to 019a1b2c --body hello");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(LOST), "{out}");
    assert!(worker.received().is_empty(), "{:?}", worker.received());
    assert_eq!(world.messages()[0]["state"], "pending", "{:?}", world.messages());
}

#[test]
fn an_outbox_entry_stays_and_its_sender_is_told_while_tmux_does_not_say_where_the_sessions_are() {
    let Some(mut world) = World::new("msg-silent-outbox") else {
        return;
    };
    let (organizer, codex) = organizer_and_worker(&mut world);
    let sandbox = [("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")];
    let (code, out) = world.orphan(&["message", "send", "--to", "organizer", "--body", "done"], &sandbox);
    assert_eq!(code, 0, "{out}");
    answer_lost(&world.scratch.path.join("bin"), "list-panes -a");
    codex.spawn("stop", "hook message-stop step=200", &payload(&codex));
    let ended = codex.wait_ended("stop");
    let dir = world.outbox().join("codex-019a1b2c-cccc-dddd");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "{ended:?}");
    assert!(organizer.received().is_empty(), "{:?}", organizer.received());
    let messages = world.messages();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0]["from"], "harness");
    assert_eq!(messages[0]["to"], "codex-019a1b2c-cccc-dddd");
    assert!(messages[0]["body"].as_str().unwrap().contains(LOST), "{messages:?}");
}

#[test]
fn a_line_whose_keys_got_no_answer_is_not_typed_again_and_stays_unread() {
    let Some(mut world) = World::new("msg-silent-keys") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    answer_lost(&world.scratch.path.join("bin"), "send-keys");
    let (code, out) = organizer.run("message send --to 019a1b2c --body hello");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(LOST), "{out}");
    // Nothing delivers it later, so it is not called held.
    assert!(!out.contains("held"), "{out}");
    assert!(worker.received().is_empty(), "{:?}", worker.received());
    // Notified, so no later turn types it; not read, so the target still has it.
    assert_eq!(world.messages()[0]["state"], "notified", "{:?}", world.messages());
}

#[test]
fn a_line_that_tmux_refused_is_held_and_stays_pending() {
    let Some(mut world) = World::new("msg-refused-keys") else {
        return;
    };
    let (organizer, _worker) = organizer_and_worker(&mut world);
    refuse(&world.scratch.path.join("bin"), "send-keys", "can't find pane: gone");
    let (code, out) = organizer.run("message send --to 019a1b2c --body hello");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("held"), "{out}");
    assert_eq!(world.messages()[0]["state"], "pending", "{:?}", world.messages());
}

#[test]
fn a_new_message_is_still_held_when_the_keys_for_an_older_one_got_no_answer() {
    let Some(mut world) = World::new("msg-silent-older") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    assert!(world.tmux(&["copy-mode", "-t", &worker.pane]).status.success());
    let (code, out) = organizer.run("message send --to 019a1b2c --body first");
    assert_eq!(code, 0, "{out}");
    assert!(
        world
            .tmux(&["send-keys", "-t", &worker.pane, "-X", "cancel"])
            .status
            .success()
    );
    let older = world.messages()[0]["id"].as_str().unwrap().to_string();
    answer_lost(&world.scratch.path.join("bin"), "send-keys");
    let (code, out) = organizer.run("message send --to 019a1b2c --body second");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("held") && out.contains(&older), "{out}");
    let messages = world.messages();
    let state = |body: &str| messages.iter().find(|m| m["body"] == body).unwrap()["state"].clone();
    assert_eq!(state("first"), "notified", "{messages:?}");
    assert_eq!(state("second"), "pending", "{messages:?}");
}

#[test]
fn nothing_is_sent_while_tmux_does_not_say_where_the_sessions_are() {
    let Some(mut world) = World::new("msg-silent-send") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    answer_lost(&world.scratch.path.join("bin"), "list-panes -a");
    let (code, out) = organizer.run("message send --to 019a1b2c --body hello");
    assert_ne!(code, 0, "{out}");
    assert!(out.contains(LOST), "{out}");
    assert!(world.messages().is_empty(), "{:?}", world.messages());
    assert!(worker.received().is_empty(), "{:?}", worker.received());
}

#[test]
fn a_check_says_that_the_target_pane_did_not_answer() {
    let Some(mut world) = World::new("msg-silent-check") else {
        return;
    };
    let (organizer, _worker) = organizer_and_worker(&mut world);
    answer_lost(&world.scratch.path.join("bin"), "list-clients");
    let (code, out) = organizer.run("message send --to 019a1b2c --body hello --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(LOST), "{out}");
}
