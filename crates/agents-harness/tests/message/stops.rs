//! What `send` stops on, with the reason and the exit code 1, and what it does inside Codex's sandbox
//! (→ docs/decisions/message.md#codex-の-sandbox-の中の-send-は送り箱に書いて-hook-が届ける).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::setup::organizer_and_worker;
use crate::agent_world::{Agent, Kind, World};

fn send(from: &Agent, to: &str, body: &str, more: &str) -> (i32, String) {
    let file = from.dir.join("body.txt");
    fs::write(&file, body).unwrap();
    from.run(&format!("message send --to {to} --body-file {} {more}", file.display()))
}

#[test]
fn a_target_that_cannot_be_decided_or_a_body_that_is_not_accepted_stops_with_the_reason_and_writes_nothing() {
    let Some(mut world) = World::new("msg-stops") else {
        return;
    };
    let (organizer, worker) = organizer_and_worker(&mut world);
    let other = world.agent(
        Kind::Claude,
        "t",
        "019a1b2c-9999-8888",
        Some("worker"),
        &world.clone_dir("site3"),
    );
    let big = "あ".repeat(12_000);
    // (target, body, what the reason holds)
    let rows: Vec<(&str, String, &str)> = vec![
        // Two sessions begin with this prefix; none begins with this one; the sender itself; a prefix that is too short; no such form.
        (
            "019a1b2c",
            "x".into(),
            "claude-019a1b2c-9999-8888, codex-019a1b2c-cccc-dddd",
        ),
        ("deadbeef", "x".into(), "no live interactive session matches"),
        ("codex-019a1b2c", "x".into(), "the target is the sender itself"),
        ("019a", "x".into(), "is short"),
        ("somebody", "x".into(), "cannot read the form of --to"),
        // Bodies: over the limit, an escape sequence, empty.
        ("organizer", big, "too large"),
        ("organizer", "赤\u{1b}[31m".into(), "U+001B"),
        ("organizer", "  \n".into(), "the body is empty"),
    ];
    for (to, body, reason) in rows {
        let (code, out) = send(&worker, to, &body, "");
        assert_eq!(code, 1, "{to}: {out}");
        assert!(out.contains(reason), "{to}: {out}");
    }
    assert!(world.messages().is_empty(), "{:?}", world.messages());
    assert!(organizer.received().is_empty() && other.received().is_empty());
}

#[test]
fn inside_codex_s_sandbox_a_send_leaves_an_outbox_entry_and_nothing_else() {
    let Some(world) = World::new("msg-sandbox") else { return };
    let env = [("CODEX_THREAD_ID", "019a1b2c-cccc-dddd")];
    // Passing: the entry is written under the sender's name, whatever --to was typed, with the target as typed; the store is not touched.
    let (code, out) = world.orphan(
        &["message", "send", "--to", "organizer", "--body", "sandbox から"],
        &env,
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("outbox") && out.contains("codex-019a1b2c-cccc-dddd"),
        "{out}"
    );
    let dir = world.outbox().join("codex-019a1b2c-cccc-dddd");
    let entries: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(entries.len(), 1);
    let entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(entries[0].path()).unwrap()).unwrap();
    assert_eq!(
        (
            entry["from"].as_str(),
            entry["to"].as_str(),
            entry["body"].as_str(),
            entry["state"].as_str()
        ),
        (
            Some("codex-019a1b2c-cccc-dddd"),
            Some("organizer"),
            Some("sandbox から"),
            Some("pending")
        )
    );
    assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(entries[0].path()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!world.state.exists(), "the state directory is not touched");
    // --check writes nothing more; a name that is not a form is stopped even here.
    let (code, out) = world.orphan(
        &["message", "send", "--to", "organizer", "--body", "x", "--check"],
        &env,
    );
    assert_eq!(code, 0, "{out}");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert_eq!(
        world
            .orphan(&["message", "send", "--to", "nobody", "--body", "x"], &env)
            .0,
        1
    );
}

#[test]
fn a_sandbox_that_cannot_write_the_temporary_directory_stops_with_the_reason() {
    let Some(world) = World::new("msg-sandbox-ro") else {
        return;
    };
    // Failing: a read-only sandbox, where not even the temporary directory can be written. Passing is the case above.
    fs::set_permissions(&world.tmp, fs::Permissions::from_mode(0o500)).unwrap();
    let (code, out) = world.orphan(
        &["message", "send", "--to", "organizer", "--body", "x"],
        &[("CODEX_THREAD_ID", "019a")],
    );
    fs::set_permissions(&world.tmp, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("cannot create") || out.contains("cannot write"), "{out}");
    assert!(!world.outbox().exists());
}

#[test]
fn a_command_outside_every_session_has_no_sender_and_stops() {
    let Some(world) = World::new("msg-nosender") else {
        return;
    };
    let (code, out) = world.orphan(&["message", "send", "--to", "organizer", "--body", "x"], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("cannot decide the sender"), "{out}");
    assert!(!world.state.exists() && !world.outbox().exists());
}
