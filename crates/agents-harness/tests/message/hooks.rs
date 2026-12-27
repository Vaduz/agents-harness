//! The two Stop hooks: `message-wait` (Claude, asyncRewake) and `message-stop` (Codex, async)
//! (→ docs/decisions/message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける).
//!
//! A hook runs as a background child of the fake agent (`Agent::spawn`), with a Stop payload on its standard input, as the host starts it. Each case is a pair: the hook waits and ends 2 with the notice when a message
//! is pending, and keeps waiting when none is; it takes the lock when it is free and ends at once when it is not.

use std::fs;
use std::thread::sleep;
use std::time::Duration;

use super::setup::organizer_and_worker;
use crate::agent_world::{Agent, Kind, World, wait_until};

pub(super) fn payload(agent: &Agent) -> String {
    format!(r#"{{"session_id": "{}", "hook_event_name": "Stop"}}"#, agent.sid)
}

fn body_args(from: &Agent, to: &str, body: &str) -> String {
    let file = from.dir.join("body.txt");
    fs::write(&file, body).unwrap();
    format!("message send --to {to} --body-file {}", file.display())
}

/// Waits until a hook holds the lock of the waiter for `agent`: it is in its loop of looks. (Looking takes a free lock for an instant, as a `send` does, and a hook that takes it at that moment tries again.)
fn waiter_is_held(world: &World, agent: &Agent) -> bool {
    let path = world.store().join("waiters").join(format!("{}.lock", agent.ident()));
    wait_until(|| {
        fs::File::open(&path).is_ok_and(|file| match file.try_lock() {
            Err(fs::TryLockError::WouldBlock) => true,
            // Released by name: a child that another test thread has just forked holds a copy of the descriptor until it execs, so closing alone would leave the lock taken by the look for that long.
            Ok(()) => {
                let _ = file.unlock();
                false
            }
            Err(fs::TryLockError::Error(_)) => false,
        })
    })
}

/// Waits until the failed turn of `agent` is recorded, which a hook does before it starts its delay.
fn failure_is_recorded(world: &World, agent: &Agent) -> bool {
    let path = world.store().join("failures").join(agent.ident());
    wait_until(|| path.exists())
}

#[test]
fn a_waiting_hook_wakes_claude_for_a_message_and_a_second_waiter_ends_at_once() {
    let Some(mut world) = World::new("msg-wait") else {
        return;
    };
    let claude = world.agent(
        Kind::Claude,
        "t",
        "c1c1c1c1-aaaa-bbbb",
        Some("worker"),
        &world.clone_dir("w1"),
    );
    let codex = world.agent(
        Kind::Codex,
        "t",
        "019a1b2c-cccc-dddd",
        Some("worker"),
        &world.clone_dir("w2"),
    );
    let check = format!("message send --to {} --body x --check", claude.ident());
    // Before any hook: the notice would be typed.
    let (_, out) = codex.run(&check);
    assert!(
        out.contains("one notice line is typed into its pane") && !out.contains("a hook is waiting"),
        "{out}"
    );
    claude.spawn("first", "hook message-wait", &payload(&claude));
    assert!(
        wait_until(|| codex.run(&check).1.contains("a hook is waiting")),
        "the hook did not take its lock"
    );
    // A second waiter for the same session finds the lock held and ends at once, with nothing to say.
    claude.spawn("second", "hook message-wait", &payload(&claude));
    assert_eq!(claude.wait_ended("second"), Some((0, String::new())));
    assert!(claude.ended("first").is_none(), "the first waiter must keep waiting");
    // The session is busy, which does not stop the hook from waking it; nothing is typed.
    claude.show(Some("busy"));
    assert!(world.wait_status(&claude.ident(), "busy"));
    let (code, out) = codex.run(&body_args(&codex, &claude.ident(), "完了した"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("a hook is waiting for the target"), "{out}");
    let (rc, woke) = claude.wait_ended("first").expect("the waiter ended");
    assert_eq!(rc, 2, "{woke}");
    assert!(
        woke.contains("[harness message] m-")
            && woke.contains("codex-019a1b2c-cccc-dddd")
            && woke.contains("harness message read m-")
            && !woke.contains("完了した"),
        "{woke}"
    );
    assert!(claude.received().is_empty(), "{:?}", claude.received());
    let messages = world.messages();
    assert_eq!(messages.len(), 1);
    assert_eq!(
        (messages[0]["state"].as_str(), messages[0]["via"].as_str()),
        (Some("notified"), Some("rewake"))
    );
    assert!(
        world
            .log()
            .iter()
            .any(|line| line["event"] == "notified" && line["via"] == "rewake"),
        "{:?}",
        world.log()
    );
    // With the waiter gone, the same send types the notice itself (the case without a hook).
    claude.show(None);
    assert!(world.wait_status(&claude.ident(), "idle"));
    let (code, out) = codex.run(&body_args(&codex, &claude.ident(), "次の連絡"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("notified"), "{out}");
    assert!(wait_until(|| !claude.received().is_empty()));
}

#[test]
fn a_hook_with_nothing_to_wake_for_keeps_waiting_until_its_limit_and_ends_quietly() {
    let Some(mut world) = World::new("msg-wait-limit") else {
        return;
    };
    let claude = world.agent(
        Kind::Claude,
        "t",
        "c1c1c1c1-aaaa-bbbb",
        Some("worker"),
        &world.clone_dir("w1"),
    );
    claude.spawn("w", "hook message-wait limit=3 step=100", &payload(&claude));
    assert!(waiter_is_held(&world, &claude), "the hook did not take its lock");
    // Three looks with nothing to find.
    sleep(Duration::from_millis(300));
    assert!(
        claude.ended("w").is_none(),
        "no message is waiting, so the hook must still be waiting"
    );
    assert_eq!(claude.wait_ended("w"), Some((0, String::new())));
    // A message that arrived before the hook started (the turn was busy) is found at the first look.
    let codex = world.agent(
        Kind::Codex,
        "t",
        "019a1b2c-cccc-dddd",
        Some("worker"),
        &world.clone_dir("w2"),
    );
    claude.show(Some("busy"));
    assert!(world.wait_status(&claude.ident(), "busy"));
    let (code, out) = codex.run(&body_args(&codex, &claude.ident(), "先に着いた"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("held"), "{out}");
    claude.spawn("late", "hook message-wait", &payload(&claude));
    let (rc, woke) = claude.wait_ended("late").expect("ended");
    assert_eq!(rc, 2, "{woke}");
    assert!(woke.contains("codex-019a1b2c-cccc-dddd"), "{woke}");
}

#[test]
fn a_hook_that_cannot_start_ends_with_zero_and_never_wakes_claude() {
    let Some(mut world) = World::new("msg-wait-bad") else {
        return;
    };
    let claude = world.agent(
        Kind::Claude,
        "t",
        "c1c1c1c1-aaaa-bbbb",
        Some("worker"),
        &world.clone_dir("w1"),
    );
    // Failing inputs, each ending 0: an argument that is not a form, no session id, a payload that is not JSON.
    claude.spawn("arg", "hook message-wait limit=x", &payload(&claude));
    let (rc, out) = claude.wait_ended("arg").expect("ended");
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("limit="), "{out}");
    claude.spawn("nosid", "hook message-wait", r#"{"hook_event_name": "Stop"}"#);
    assert_eq!(claude.wait_ended("nosid"), Some((0, String::new())));
    claude.spawn("junk", "hook message-wait", "not json");
    assert_eq!(claude.wait_ended("junk"), Some((0, String::new())));
}

/// The payload of `StopFailure`, with the fields Claude Code 2.1.337 gave for a turn that ended with a 529 (measured 2026-12-07 against a stand-in API; `error` is the value of the real incident's transcript too).
fn failure_payload(agent: &Agent) -> String {
    format!(
        r#"{{"session_id": "{}", "hook_event_name": "StopFailure", "error": "server_error", "last_assistant_message": "API Error: 529 Overloaded."}}"#,
        agent.sid
    )
}

#[test]
fn after_a_failed_turn_the_hook_wakes_claude_for_what_it_has_not_read_once_it_is_idle() {
    let Some(mut world) = World::new("msg-wait-failed") else {
        return;
    };
    let claude = world.agent(
        Kind::Claude,
        "t",
        "c1c1c1c1-aaaa-bbbb",
        Some("worker"),
        &world.clone_dir("w1"),
    );
    let codex = world.agent(
        Kind::Codex,
        "t",
        "019a1b2c-cccc-dddd",
        Some("worker"),
        &world.clone_dir("w2"),
    );
    // The incident's order: the message is held for a busy session, and the turn fails.
    claude.show(Some("busy"));
    assert!(world.wait_status(&claude.ident(), "busy"));
    let (code, out) = codex.run(&body_args(&codex, &claude.ident(), "保留になる"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("held"), "{out}");
    let hook = "hook message-wait retry=1,1 step=100";
    claude.spawn("first", hook, &failure_payload(&claude));
    // Failing: the delay passed and a turn is still running, so nothing wakes and the message stays pending. Passing: the session is idle.
    assert!(
        failure_is_recorded(&world, &claude),
        "the hook did not record the failure"
    );
    // The delay of 1 second, and five more looks.
    sleep(Duration::from_millis(1500));
    assert!(claude.ended("first").is_none(), "{:?}", claude.ended("first"));
    assert_eq!(world.messages()[0]["state"], "pending");
    claude.show(None);
    let (rc, woke) = claude.wait_ended("first").expect("the hook ended");
    assert_eq!(rc, 2, "{woke}");
    assert!(
        woke.contains("harness message read m-") && !woke.contains("保留になる"),
        "{woke}"
    );
    assert_eq!(world.messages()[0]["via"], "rewake");
    // The woken turn fails too: the message is notified and unread, and the second failure wakes for it again. The third has no delay.
    claude.spawn("second", hook, &failure_payload(&claude));
    let (rc, again) = claude.wait_ended("second").expect("the hook ended");
    assert_eq!((rc, again), (2, woke));
    claude.spawn("third", hook, &failure_payload(&claude));
    assert_eq!(claude.wait_ended("third"), Some((0, String::new())));
    // Failing: a turn that ended normally does not wake for a message already notified; it starts the count again, so the next failure does.
    claude.spawn("normal", "hook message-wait limit=1 step=100", &payload(&claude));
    assert_eq!(claude.wait_ended("normal"), Some((0, String::new())));
    claude.spawn("fourth", hook, &failure_payload(&claude));
    assert_eq!(claude.wait_ended("fourth").map(|(rc, _)| rc), Some(2));
    // Read: nothing is left to wake for.
    let id = world.messages()[0]["id"].as_str().unwrap().to_string();
    assert_eq!(claude.run(&format!("message read {id}")).0, 0);
    claude.spawn("read", hook, &failure_payload(&claude));
    assert_eq!(claude.wait_ended("read"), Some((0, String::new())));
}

#[test]
fn a_hook_sleeping_after_a_failure_leaves_the_waking_to_send_and_ends_when_a_turn_ends_normally() {
    let Some(mut world) = World::new("msg-wait-replaced") else {
        return;
    };
    let claude = world.agent(
        Kind::Claude,
        "t",
        "c1c1c1c1-aaaa-bbbb",
        Some("worker"),
        &world.clone_dir("w1"),
    );
    let codex = world.agent(
        Kind::Codex,
        "t",
        "019a1b2c-cccc-dddd",
        Some("worker"),
        &world.clone_dir("w2"),
    );
    claude.spawn(
        "asleep",
        "hook message-wait retry=600 step=100",
        &failure_payload(&claude),
    );
    assert!(
        failure_is_recorded(&world, &claude),
        "the hook did not record the failure"
    );
    sleep(Duration::from_millis(200));
    assert!(claude.ended("asleep").is_none());
    // It holds no waiter lock, so a send to the idle session types its notice as without a hook.
    let (code, out) = codex.run(&body_args(&codex, &claude.ident(), "次の連絡"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("notified") && !out.contains("a hook is waiting"), "{out}");
    claude.spawn("normal", "hook message-wait limit=1 step=100", &payload(&claude));
    assert_eq!(claude.wait_ended("asleep"), Some((0, String::new())));
}

#[test]
fn a_codex_stop_hook_types_the_notice_for_a_held_message_once_the_session_is_idle() {
    let Some(mut world) = World::new("msg-stop-idle") else {
        return;
    };
    let (sender, codex) = organizer_and_worker(&mut world);
    // The session is busy: the message is held, as `send` always did.
    codex.show(Some("busy"));
    assert!(world.wait_status(&codex.ident(), "busy"));
    let (code, out) = sender.run(&body_args(&sender, &codex.ident(), "お願い"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("held"), "{out}");
    codex.spawn("stop", "hook message-stop step=200", &payload(&codex));
    assert!(waiter_is_held(&world, &codex), "the hook did not take its lock");
    // Five looks while the session is busy.
    sleep(Duration::from_millis(1000));
    assert!(codex.received().is_empty(), "{:?}", codex.received());
    assert!(codex.ended("stop").is_none(), "the hook must wait for the idle state");
    // The session becomes idle: the hook types the line, once, and ends.
    codex.show(None);
    assert!(wait_until(|| !codex.received().is_empty()), "no line was typed");
    assert_eq!(codex.wait_ended("stop"), Some((0, String::new())));
    let lines = codex.received();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("[harness message] m-") && lines[0].contains("claude-a81b0311-aaaa-bbbb"),
        "{lines:?}"
    );
    let messages = world.messages();
    assert_eq!(
        (messages[0]["state"].as_str(), messages[0]["via"].as_str()),
        (Some("notified"), Some("pane"))
    );
}

#[test]
fn a_codex_stop_hook_ends_at_once_when_nothing_is_pending_and_a_second_hook_leaves_the_waiting_to_the_first() {
    let Some(mut world) = World::new("msg-stop-none") else {
        return;
    };
    let codex = world.agent(
        Kind::Codex,
        "t",
        "019a1b2c-cccc-dddd",
        Some("worker"),
        &world.clone_dir("site2"),
    );
    codex.spawn("empty", "hook message-stop", &payload(&codex));
    assert_eq!(codex.wait_ended("empty"), Some((0, String::new())));
    assert!(codex.received().is_empty());
    // Two hooks while a message waits for a busy session: the first waits and the second ends at once.
    let sender = world.agent(
        Kind::Claude,
        "t",
        "a81b0311-aaaa-bbbb",
        Some("organizer"),
        &world.clone_dir("site"),
    );
    codex.show(Some("busy"));
    assert!(world.wait_status(&codex.ident(), "busy"));
    assert_eq!(sender.run(&body_args(&sender, &codex.ident(), "待て")).0, 0);
    codex.spawn("first", "hook message-stop step=200", &payload(&codex));
    assert!(waiter_is_held(&world, &codex), "the first hook did not take its lock");
    codex.spawn("second", "hook message-stop step=200", &payload(&codex));
    assert_eq!(codex.wait_ended("second"), Some((0, String::new())));
    assert!(codex.ended("first").is_none());
    codex.show(None);
    assert!(wait_until(|| !codex.received().is_empty()));
    assert_eq!(codex.wait_ended("first"), Some((0, String::new())));
    assert_eq!(codex.received().len(), 1, "{:?}", codex.received());
}

#[test]
fn a_codex_stop_hook_delivers_the_outbox_and_answers_an_entry_it_cannot_deliver() {
    let Some(mut world) = World::new("msg-stop-outbox") else {
        return;
    };
    let (organizer, codex) = organizer_and_worker(&mut world);
    // Two entries are left from inside the sandbox: one whose target exists, and one whose target does not.
    let env = [("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")];
    let (code, out) = world.orphan(&["message", "send", "--to", "organizer", "--body", "完了した"], &env);
    assert_eq!(code, 0, "{out}");
    sleep(Duration::from_millis(5));
    let (code, out) = world.orphan(
        &["message", "send", "--to", "claude-deadbeef", "--body", "誰にも届かない"],
        &env,
    );
    assert_eq!(code, 0, "{out}");
    let dir = world.outbox().join("codex-019a1b2c-cccc-dddd");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    assert!(world.messages().is_empty());
    codex.spawn("stop", "hook message-stop step=200", &payload(&codex));
    assert_eq!(codex.wait_ended("stop"), Some((0, String::new())));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "every entry was taken out");
    // Passing: the entry with a target arrived at the Organizer's pane as a notice line; the stored message names the Organizer's identifier and the directory's owner.
    assert!(wait_until(|| !organizer.received().is_empty()));
    assert!(
        organizer.received()[0].contains("codex-019a1b2c-cccc-dddd"),
        "{:?}",
        organizer.received()
    );
    let messages = world.messages();
    let delivered: Vec<_> = messages
        .iter()
        .filter(|m| m["from"] == "codex-019a1b2c-cccc-dddd")
        .collect();
    assert_eq!(delivered.len(), 1, "{messages:?}");
    assert_eq!(delivered[0]["to"], "claude-a81b0311-aaaa-bbbb");
    assert_eq!(delivered[0]["body"], "完了した");
    // Failing: the entry without a target was answered by `harness` to its sender, with the reason, and the answer reached the sender's own pane.
    let answers: Vec<_> = messages.iter().filter(|m| m["from"] == "harness").collect();
    assert_eq!(answers.len(), 1, "{messages:?}");
    assert_eq!(answers[0]["to"], "codex-019a1b2c-cccc-dddd");
    let body = answers[0]["body"].as_str().unwrap();
    // The answer is a message between agents, so its own words are English (no `[language] message` is written here, whatever the display language is); the reason it quotes is the line the
    // resolution of `--to` gave, which is English too, because the output of `harness message` is English whatever the display language is.
    assert!(
        body.contains("claude-deadbeef")
            && body.starts_with("could not deliver outbox entry")
            && !body.contains("届けられなかった"),
        "{body}"
    );
    assert!(
        wait_until(|| codex
            .received()
            .iter()
            .any(|line| line.contains("arrived from harness"))),
        "{:?}",
        codex.received()
    );
    assert!(
        messages
            .iter()
            .all(|m| m["to"] != "claude-deadbeef" && m["body"] != "誰にも届かない"),
        "an undeliverable entry must not be stored as a message to its target"
    );
}

#[test]
fn a_codex_stop_hook_resolves_worker_n_from_the_repository_of_its_session_and_not_from_its_own_directory() {
    let Some(mut world) = World::new("msg-stop-worker-root") else {
        return;
    };
    let site = world.clone_dir("site");
    let organizer = world.agent(Kind::Codex, "t", "019a1b2c-cccc-dddd", Some("organizer"), &site);
    let worker = world.agent(
        Kind::Claude,
        "t",
        "a81b0311-aaaa-bbbb",
        Some("worker"),
        &world.clone_dir("site2"),
    );
    // The hook runs as a child of a third agent working in `elsewhere`, whose sibling `elsewhere2` has no Worker: the directory the hook runs in must not decide the clone.
    let elsewhere = world.agent(
        Kind::Claude,
        "t",
        "019a1b2c-9999-8888",
        None,
        &world.clone_dir("elsewhere"),
    );
    let env = [("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")];
    for to in ["worker:2", "worker:3"] {
        let (code, out) = world.orphan(&["message", "send", "--to", to, "--body", "渡す"], &env);
        assert_eq!(code, 0, "{out}");
        sleep(Duration::from_millis(5));
    }
    let payload = format!(
        r#"{{"session_id": "{}", "hook_event_name": "Stop", "cwd": "{}"}}"#,
        organizer.sid,
        site.display()
    );
    elsewhere.spawn("stop", "hook message-stop step=200", &payload);
    assert_eq!(elsewhere.wait_ended("stop"), Some((0, String::new())));
    // Passing: `worker:2` reached the Worker working in `site2`, next to the session's repository `site`.
    assert!(wait_until(|| !worker.received().is_empty()));
    let messages = world.messages();
    let to_worker: Vec<_> = messages
        .iter()
        .filter(|m| m["from"] == "codex-019a1b2c-cccc-dddd")
        .collect();
    assert_eq!(to_worker.len(), 1, "{messages:?}");
    assert_eq!(to_worker[0]["to"], "claude-a81b0311-aaaa-bbbb");
    // Failing: `worker:3` has no clone next to `site`, so it was answered to its sender.
    let answers: Vec<_> = messages.iter().filter(|m| m["from"] == "harness").collect();
    assert_eq!(answers.len(), 1, "{messages:?}");
    assert_eq!(answers[0]["to"], "codex-019a1b2c-cccc-dddd");
    assert!(answers[0]["body"].as_str().unwrap().contains("worker:3"), "{answers:?}");
}
