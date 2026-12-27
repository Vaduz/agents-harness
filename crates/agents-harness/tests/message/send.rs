//! `send`: who gets the line, when, and how often (→ docs/decisions/message.md#通知はあて先が-idle-のときだけ決まった-1-行をペインへ打つ).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::setup::organizer_and_worker;
use crate::agent_world::{Agent, Kind, World, wait_until};

/// A body file in the agent's mock directory, and the `send` arguments that name it.
fn send_args(from: &Agent, to: &str, body: &str, more: &str) -> String {
    let file = from.dir.join("body.txt");
    fs::write(&file, body).unwrap();
    format!("message send --to {to} --body-file {} {more}", file.display())
}

#[test]
fn an_idle_claude_gets_exactly_one_line_and_enter_and_the_message_is_notified() {
    let Some(mut world) = World::new("msg-idle-claude") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let (code, out) = worker.run(&send_args(&worker, "organizer", "完了した\n2 行目", ""));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("sent: m-") && out.contains("notified"), "{out}");
    // The line arrived once, whole, and without the body: only the id and the sender.
    assert!(wait_until(|| !organizer.received().is_empty()));
    let lines = organizer.received();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("[harness message] m-") && lines[0].contains("codex-019a1b2c-cccc"),
        "{lines:?}"
    );
    assert!(
        lines[0].contains("harness message read m-") && !lines[0].contains("完了"),
        "{lines:?}"
    );
    let messages = world.messages();
    assert_eq!(messages.len(), 1);
    assert_eq!(
        (
            messages[0]["from"].as_str(),
            messages[0]["to"].as_str(),
            messages[0]["state"].as_str(),
            messages[0]["via"].as_str()
        ),
        (
            Some("codex-019a1b2c-cccc-dddd"),
            Some("claude-a81b0311-aaaa-bbbb"),
            Some("notified"),
            Some("pane")
        )
    );
    assert_eq!(messages[0]["body"], "完了した\n2 行目");
    let events: Vec<String> = world
        .log()
        .iter()
        .map(|line| line["event"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(events, ["sent", "notified"]);
    // The places are private: 0700 for the directories and 0600 for the files.
    let mode = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let store = world.store();
    assert_eq!(mode(&store), 0o700);
    assert_eq!(mode(&store.join("locks")), 0o700);
    assert_eq!(mode(&store.join("messages.jsonl")), 0o600);
    let file = fs::read_dir(&store)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("m-"))
        .unwrap();
    assert_eq!(mode(&file.path()), 0o600);
}

#[test]
fn a_claude_that_is_the_panes_own_command_gets_the_line_and_is_listed_as_not_restartable() {
    let Some(mut world) = World::new("msg-pane-command") else {
        return;
    };
    let organizer = world.agent(
        Kind::Codex,
        "t",
        "019a1b2c-cccc-dddd",
        Some("organizer"),
        &world.clone_dir("site"),
    );
    let worker = world.agent_as_pane_command(Kind::Claude, "t", "a81b0311-aaaa-bbbb", &world.clone_dir("site2"));
    // The pane is listed for both; only the one under a shell can be restarted in it.
    let listed = world.outside(&["sessions", "--json"], &[]);
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    for (agent, restartable) in [(&organizer, true), (&worker, false)] {
        let row = listed["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["identifier"] == agent.ident().as_str())
            .unwrap();
        assert_eq!(
            (row["pane"].as_str(), row["restartable"].as_bool()),
            (Some(agent.pane.as_str()), Some(restartable)),
            "{row}"
        );
    }
    let (code, out) = organizer.run(&send_args(&organizer, &worker.pane, "Issue を渡す", ""));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("notified"), "{out}");
    assert!(
        wait_until(|| !worker.received().is_empty()),
        "{}",
        world.screen(&worker.pane)
    );
    assert_eq!(worker.received().len(), 1, "{:?}", worker.received());
}

#[test]
fn an_idle_codex_gets_the_line_from_a_claude() {
    let Some(mut world) = World::new("msg-idle-codex") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let (code, out) = organizer.run(&send_args(&organizer, "019a1b2c", "Issue を渡す", ""));
    assert_eq!(code, 0, "{out}");
    assert!(
        wait_until(|| !worker.received().is_empty()),
        "{}",
        world.screen(&worker.pane)
    );
    assert_eq!(worker.received().len(), 1, "{:?}", worker.received());
    assert!(
        worker.received()[0].contains("claude-a81b0311-aaaa-bbbb"),
        "{:?}",
        worker.received()
    );
}

#[test]
fn a_target_that_is_not_idle_or_is_in_copy_mode_gets_nothing_and_the_message_stays_pending_until_it_is_idle() {
    let Some(mut world) = World::new("msg-hold") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    // Failing examples, one send each: busy, waiting and shell (the Claude states), and the copy mode of an idle pane.
    for status in ["busy", "waiting", "shell"] {
        organizer.show(Some(status));
        assert!(world.wait_status(&organizer.ident(), status), "{status}");
        let (code, out) = worker.run(&send_args(&worker, "organizer", &format!("{status} のとき"), ""));
        assert_eq!(code, 0, "{status}: {out}");
        assert!(out.contains("held") && out.contains(status), "{status}: {out}");
        assert!(organizer.received().is_empty(), "{status}: {:?}", organizer.received());
    }
    organizer.show(None);
    assert!(world.wait_status(&organizer.ident(), "idle"));
    assert!(world.tmux(&["copy-mode", "-t", &organizer.pane]).status.success());
    let (code, out) = worker.run(&send_args(&worker, "organizer", "コピーモードのとき", ""));
    assert_eq!((code, organizer.received().len()), (0, 0), "{out}");
    assert!(out.contains("copy mode"), "{out}");
    assert!(
        world.messages().iter().all(|m| m["state"] == "pending"),
        "{:?}",
        world.messages()
    );
    // Passing example: out of copy mode and idle, the next send notifies once, for the oldest pending message, and the rest wait for the next chance.
    assert!(
        world
            .tmux(&["send-keys", "-t", &organizer.pane, "-X", "cancel"])
            .status
            .success()
    );
    let (code, out) = worker.run(&send_args(&worker, "organizer", "最後", ""));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("notified"), "{out}");
    assert!(wait_until(|| organizer.received().len() == 1));
    let oldest = world
        .messages()
        .into_iter()
        .find(|m| m["state"] == "notified")
        .expect("one message is notified");
    assert_eq!(oldest["body"], "busy のとき");
    assert!(
        organizer.received()[0].contains(oldest["id"].as_str().unwrap()),
        "{:?}",
        organizer.received()
    );
    let notified = world.messages().iter().filter(|m| m["state"] == "notified").count();
    assert_eq!(notified, 1);
}

#[test]
fn a_message_is_never_noticed_twice() {
    let Some(mut world) = World::new("msg-once") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    assert_eq!(worker.run(&send_args(&worker, "organizer", "1 通目", "")).0, 0);
    assert!(wait_until(|| organizer.received().len() == 1));
    // Once the target is idle again, a second message gets its own notice and the first gets no second one.
    assert!(world.wait_status(&organizer.ident(), "idle"));
    assert_eq!(worker.run(&send_args(&worker, "organizer", "2 通目", "")).0, 0);
    assert!(wait_until(|| organizer.received().len() == 2));
    let lines = organizer.received();
    assert_ne!(lines[0], lines[1], "{lines:?}");
    let ids: Vec<String> = world
        .messages()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect();
    for id in &ids {
        assert_eq!(
            lines.iter().filter(|line| line.contains(id.as_str())).count(),
            1,
            "{id}: {lines:?}"
        );
    }
    assert!(world.messages().iter().all(|m| m["state"] == "notified"));
}

#[test]
fn check_says_what_it_would_do_and_writes_nothing() {
    let Some(mut world) = World::new("msg-check") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let (code, out) = worker.run(&send_args(&worker, "organizer", "確認するだけ", "--check"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("claude-a81b0311-aaaa-bbbb") && out.contains("one notice line is typed into its pane"),
        "{out}"
    );
    organizer.show(Some("busy"));
    assert!(world.wait_status(&organizer.ident(), "busy"));
    let (code, out) = worker.run(&send_args(&worker, "organizer", "確認するだけ", "--check"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("holds the notice") && out.contains("busy"), "{out}");
    // Nothing was typed, and the store was not even made.
    assert!(organizer.received().is_empty());
    assert!(!world.store().exists() && !world.state.exists(), "{:?}", world.store());
}

#[test]
fn a_send_can_take_its_body_from_standard_input() {
    let Some(mut world) = World::new("msg-stdin") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let file = worker.dir.join("stdin.txt");
    fs::write(&file, "標準入力の本文\n").unwrap();
    let (code, out) = worker.run(&format!("message send --to organizer < {}", file.display()));
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| organizer.received().len() == 1));
    assert_eq!(world.messages()[0]["body"], "標準入力の本文\n");
}

#[test]
fn a_line_that_the_target_never_shows_it_took_is_tried_once_more_with_enter_only_and_then_given_up() {
    let Some(mut world) = World::new("msg-deaf") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    organizer.deaf(true);
    let (code, out) = worker.run(&send_args(&worker, "organizer", "届いたか分からない", ""));
    // Accepted (0) but held, and said so: the second Enter reached the pane as an empty line, and the line itself was typed only once.
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("held (the notice could not be typed)"), "{out}");
    let lines = organizer.received();
    assert_eq!(
        lines.iter().filter(|line| line.contains("[harness message]")).count(),
        1,
        "{lines:?}"
    );
    assert!(
        lines.len() <= 2 && lines.iter().skip(1).all(String::is_empty),
        "{lines:?}"
    );
    assert_eq!(world.messages()[0]["state"], "pending");
    let events: Vec<String> = world
        .log()
        .iter()
        .map(|line| line["event"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(events, ["sent", "failed"]);
    // Passing example: once the target shows its state again, the next send notifies the same message, which is still the oldest.
    organizer.deaf(false);
    let first = world.messages()[0]["id"].as_str().unwrap().to_string();
    let (code, out) = worker.run(&send_args(&worker, "organizer", "二通目", ""));
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| organizer
        .received()
        .iter()
        .filter(|line| line.contains(&first))
        .count()
        == 2));
    assert_eq!(world.messages()[0]["state"], "notified");
}

#[test]
fn worker_n_names_the_sibling_clone_of_the_senders_repository_and_a_number_with_no_clone_stops() {
    let Some(mut world) = World::new("msg-worker-number") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    // Passing: Worker 2 is the sibling `site2` of the sender's clone `site`, where the Worker works.
    let (code, out) = organizer.run(&send_args(&organizer, "worker:2", "渡す", ""));
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker.received().len() == 1));
    // Failing: Worker 3 has no clone next to `site`, so nothing is sent and the reason says no session matches.
    let (code, out) = organizer.run(&send_args(&organizer, "worker:3", "渡す", ""));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no live interactive session matches"), "{out}");
    assert_eq!(world.messages().len(), 1, "{:?}", world.messages());
}
