//! `list` and the identifier field of `harness sessions --json`.

use std::fs;

use super::setup::organizer_and_worker;
use crate::agent_world::{World, wait_until};

#[test]
fn list_shows_the_readers_messages_without_bodies_and_the_filters_narrow_them() {
    let Some(mut world) = World::new("msg-list") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let file = worker.dir.join("body.txt");
    fs::write(&file, "一覧に出してはならない本文").unwrap();
    assert_eq!(
        worker
            .run(&format!("message send --to organizer --body-file {}", file.display()))
            .0,
        0
    );
    assert!(wait_until(|| organizer.received().len() == 1));
    assert!(world.wait_status(&organizer.ident(), "idle"));
    organizer.show(Some("busy"));
    assert!(world.wait_status(&organizer.ident(), "busy"));
    assert_eq!(
        worker
            .run(&format!("message send --to organizer --body-file {}", file.display()))
            .0,
        0
    );
    let (code, out) = worker.run("message list");
    assert_eq!(code, 0, "{out}");
    assert_eq!(out.lines().count(), 3, "{out}");
    assert!(
        out.contains("→") && out.contains("claude-a81b0311-aaaa-bbbb") && !out.contains("一覧に出してはならない"),
        "{out}"
    );
    // --pending keeps the one with no notice; --with keeps one other side; --json has no body either.
    let (_, pending) = worker.run("message list --pending");
    assert_eq!(pending.lines().count(), 2, "{pending}");
    assert!(pending.contains("pending"), "{pending}");
    assert_eq!(worker.run("message list --with organizer").1.lines().count(), 3);
    assert_eq!(
        worker.run("message list --with 77770000").1.trim(),
        "no matching messages"
    );
    let (_, json) = worker.run("message list --json");
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["messages"].as_array().unwrap().len(), 2);
    assert!(json["messages"][0].get("body").is_none());
}

#[test]
fn sessions_json_gives_every_session_its_canonical_identifier() {
    let Some(mut world) = World::new("msg-sessions") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let out = world.outside(&["sessions", "--json"], &[]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = json["sessions"].as_array().unwrap();
    for agent in [&organizer, &worker] {
        let row = rows.iter().find(|row| row["identifier"] == agent.ident().as_str());
        assert!(row.is_some(), "{} is missing: {rows:?}", agent.ident());
        assert_eq!(row.unwrap()["sessionId"], agent.sid.as_str());
    }
}

#[test]
fn the_output_of_message_and_tasks_is_english_whatever_the_display_language_but_the_help_is_not() {
    let Some(world) = World::new("msg-english") else {
        return;
    };
    // Passing example: `harness message` run outside every session stops with a reason in English, with the display language fixed to Japanese (the environment of the case) and with it set to English; and `harness tasks list` and
    // `harness tasks brief` answer in English too. Failing example (the pair): the `--help` of both subcommands is in the display language, so it is Japanese here and English under `AGENTS_HARNESS_LANG=en`, and `harness sessions`
    // (a screen people read) is not forced to English.
    let text = |output: std::process::Output| {
        String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
    };
    for (lang, extra) in [("ja", &[][..]), ("en", &[("AGENTS_HARNESS_LANG", "en")][..])] {
        let sent = text(world.outside(&["message", "send", "--to", "organizer", "--body", "x"], extra));
        assert!(sent.contains("cannot decide the sender"), "{lang}: {sent}");
        let list = text(world.outside(&["tasks", "list"], extra));
        assert!(
            !list.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c)),
            "{lang}: {list}"
        );
        assert!(list.contains("WORKER") && list.contains("PHASE"), "{lang}: {list}");
        let brief = text(world.outside(&["tasks", "brief"], extra));
        assert!(
            !brief.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c)),
            "{lang}: {brief}"
        );
        assert!(brief.contains("holds no task"), "{lang}: {brief}");
    }
    let sessions = text(world.outside(&["sessions"], &[]));
    // The table header when a session is listed, the Japanese sentence when none is: the reader under this case's `HOME` lists only the sessions that have this `HOME` or whose `HOME` cannot be told, so a machine with no such session lists none.
    assert!(
        sessions.contains("種類") || sessions.contains("生きているセッションはありません"),
        "{sessions}"
    );
    let japanese = text(world.outside(&["message", "--help"], &[]));
    assert!(japanese.contains("メッセージを送る"), "{japanese}");
    let japanese = text(world.outside(&["tasks", "--help"], &[]));
    assert!(japanese.contains("担当（どの clone がどの Issue を持ち"), "{japanese}");
    let english = text(world.outside(&["message", "--help"], &[("AGENTS_HARNESS_LANG", "en")]));
    assert!(
        english.contains("Send messages between") || english.contains("messages between"),
        "{english}"
    );
    // The link to the details keeps the Japanese heading of the document in its anchor, so that line is left out.
    let prose: String = english
        .lines()
        .filter(|line| !line.starts_with("For details, see "))
        .collect();
    assert!(
        !prose.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c)),
        "{english}"
    );
}
