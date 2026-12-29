//! A report typed inside Codex's sandbox: the decision is made there, the message and the record are left in the outbox, and the Stop hook delivers the message and writes the record; a report that is refused leaves nothing.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use crate::agent_world::{Kind, World, wait_until};
use crate::organizer_clone::{events, log_file, names, organizer_clone, worker_clone};

#[test]
fn a_report_from_inside_the_sandbox_is_recorded_when_the_stop_hook_delivers_it_and_a_refused_one_leaves_nothing() {
    let Some(mut world) = World::new("tasks-sandbox") else {
        return;
    };
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let codex = world.agent(Kind::Codex, "t", "019a1b2c-cccc-dddd", Some("worker"), &site2);
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| codex.received().len() == 1));
    let env = [("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")];
    let outbox = world.outbox().join("codex-019a1b2c-cccc-dddd");
    // Failing: the Issue is not the clone's, so the sandbox refuses and leaves nothing.
    let (code, out) = world.orphan_in(Some(&site2), &["tasks", "report", "999", "--summary", "終わった"], &env);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("is Issue 656"), "{out}");
    assert!(!outbox.exists() || fs::read_dir(&outbox).unwrap().count() == 0, "{out}");
    // Failing: a report with no content is refused before the outbox is touched.
    let (code, out) = world.orphan_in(Some(&site2), &["tasks", "report", "656"], &env);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("has no content"), "{out}");
    assert!(!outbox.exists() || fs::read_dir(&outbox).unwrap().count() == 0, "{out}");
    // Passing: the report leaves the message and the record in the outbox, and writes nothing else.
    let (code, out) = world.orphan_in(Some(&site2), &["tasks", "report", "656", "--summary", "終わった"], &env);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("outbox"), "{out}");
    let files: Vec<String> = fs::read_dir(&outbox)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.iter().any(|name| name.ends_with(".task.json")), "{files:?}");
    assert_eq!(names(&world), ["assigned"], "nothing is recorded before the delivery");
    assert!(organizer.received().is_empty());
    // The Stop hook delivers the message and then writes the record, with the id of the message it delivered.
    let payload = format!(r#"{{"session_id": "{}", "hook_event_name": "Stop"}}"#, codex.sid);
    codex.spawn("stop", "hook message-stop step=200", &payload);
    assert_eq!(codex.wait_ended("stop"), Some((0, String::new())));
    assert!(
        wait_until(|| !organizer.received().is_empty()),
        "{:?}",
        organizer.received()
    );
    assert_eq!(names(&world), ["assigned", "reported"]);
    let reported = &events(&world)[1];
    assert_eq!(reported["by"]["session"], "codex-019a1b2c-cccc-dddd");
    assert_eq!(reported["summary"], "終わった");
    assert!(world.messages().iter().any(|m| m["id"] == reported["message"]));
    assert_eq!(fs::read_dir(&outbox).unwrap().count(), 0);
}

/// The message is delivered and the record cannot be written: the Stop hook prints the line that adds only the record.
#[test]
fn a_delivered_report_whose_record_cannot_be_written_prints_the_line_that_adds_only_the_record() {
    let Some(mut world) = World::new("tasks-sandbox-unwritable") else {
        return;
    };
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let codex = world.agent(Kind::Codex, "t", "019a1b2c-cccc-dddd", Some("worker"), &site2);
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| codex.received().len() == 1));
    let env = [("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")];
    let (code, out) = world.orphan_in(Some(&site2), &["tasks", "report", "656", "--summary", "終わった"], &env);
    assert_eq!(code, 0, "{out}");
    let file = log_file(&world).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
    let payload = format!(r#"{{"session_id": "{}", "hook_event_name": "Stop"}}"#, codex.sid);
    codex.spawn("stop", "hook message-stop step=200", &payload);
    let (_, out) = codex.wait_ended("stop").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(
        out.contains("harness tasks report 656 --summary '終わった' --record-only "),
        "{out}"
    );
    assert_eq!(names(&world), ["assigned"]);
}

/// The same by the Stop hook: the Organizer has no role, and another repository's Organizer (with the role) lives in the same tmux session. The entry the sandbox left is delivered to the session in the Organizer's clone.
#[test]
fn a_report_from_inside_the_sandbox_reaches_an_organizer_without_a_role_by_its_clone() {
    let Some(mut world) = World::new("tasks-sandbox-no-role") else {
        return;
    };
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let elsewhere = organizer_clone(&world, "elsewhere");
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", None, &site);
    let decoy = world.agent(Kind::Claude, "t", "d1e2f3a4-aaaa-bbbb", Some("organizer"), &elsewhere);
    let codex = world.agent(Kind::Codex, "t", "019a1b2c-cccc-dddd", Some("worker"), &site2);
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| codex.received().len() == 1));
    let env = [("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")];
    let (code, out) = world.orphan_in(Some(&site2), &["tasks", "report", "656", "--summary", "終わった"], &env);
    assert_eq!(code, 0, "{out}");
    let payload = format!(r#"{{"session_id": "{}", "hook_event_name": "Stop"}}"#, codex.sid);
    codex.spawn("stop", "hook message-stop step=200", &payload);
    assert_eq!(codex.wait_ended("stop"), Some((0, String::new())));
    // Passing: it reaches the session in the Organizer's clone and is recorded. Failing: the Organizer of the other repository is not told.
    assert!(
        wait_until(|| !organizer.received().is_empty()),
        "{:?}",
        organizer.received()
    );
    assert_eq!(names(&world), ["assigned", "reported"]);
    assert!(decoy.received().is_empty(), "{:?}", decoy.received());
}
