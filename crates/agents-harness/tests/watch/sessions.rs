//! Decision table for `sessions` alone: the list of live sessions (the cases that start `watch` as well are in the parent).

use std::fs;

use super::support::{FakeClone, claude_record, command, run, setup};
use crate::common::{self, Scratch, text};

#[test]
fn sessions_json_is_an_object_with_an_empty_list_and_the_text_says_none() {
    let scratch = Scratch::new("watch-sessions");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let json = common::json_of(&run(&root, &["sessions", "--json"], &path, &home));
    assert_eq!(json, serde_json::json!({ "sessions": [] }));
    assert_eq!(
        text(&run(&root, &["sessions"], &path, &home).stdout),
        "生きているセッションはありません\n"
    );
    let english = command(&root, &["sessions"], &path, &home, "en").output().unwrap();
    assert_eq!(text(&english.stdout), "no live sessions\n");
}

#[test]
fn sessions_lists_the_live_records_with_their_pid_cwd_conversation_and_role_and_drops_the_rest() {
    // The live session is this test process (the parent of `harness`, so it is signalable). PATH holds only the fake tools, so `ps` is not found: the pid check then rests on the signal alone
    // (the waiver for a `ps` that failed as a whole), and the table pairs the passing record with the records that must not appear.
    let scratch = Scratch::new("watch-live");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let live = std::process::id();
    let dead = u32::MAX - 3;
    fs::write(
        sessions.join(format!("{live}.json")),
        claude_record(live, "live-conv", "/work/site", ""),
    )
    .unwrap();
    // Failing examples: a pid that cannot be signalled (dead), a programmatic `sdk-cli` session, a record with no conversation id, a `.key` file, and a file that is not JSON.
    fs::write(
        sessions.join(format!("{dead}.json")),
        claude_record(dead, "dead-conv", "/work/old", ""),
    )
    .unwrap();
    fs::write(
        sessions.join("sdk.json"),
        claude_record(live, "sdk-conv", "/work/sdk", "").replace("\"cli\"", "\"sdk-cli\""),
    )
    .unwrap();
    fs::write(sessions.join("noid.json"), format!(r#"{{"pid":{live}}}"#)).unwrap();
    fs::write(
        sessions.join(format!("{live}.abcdef.key")),
        claude_record(live, "key-conv", "/work/key", ""),
    )
    .unwrap();
    fs::write(sessions.join("junk.json"), "not json").unwrap();

    let done = run(&root, &["sessions", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let json = common::json_of(&done);
    let rows = json["sessions"].as_array().expect("a list");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    assert_eq!(
        (
            row["pid"].as_u64(),
            row["sessionId"].as_str(),
            row["cwd"].as_str(),
            row["status"].as_str()
        ),
        (
            Some(u64::from(live)),
            Some("live-conv"),
            Some("/work/site"),
            Some("busy")
        )
    );
    // No tmux server answers (the fake exits with 99), so there is no pane, and nothing is offered to resume (no transcript). The role is the `AGENT_ROLE` of the process: this test process's own.
    assert!(row["pane"].is_null() && row["resume"].is_null(), "{row}");
    let role = std::env::var("AGENT_ROLE").ok().filter(|role| !role.is_empty());
    assert_eq!(row["role"].as_str(), role.as_deref(), "{row}");
    assert_eq!(
        (
            row["tree"].as_str(),
            row["unrecorded"].as_bool(),
            row["version"].as_str()
        ),
        (Some("site"), Some(false), Some("2.1.172"))
    );
    // The text form has the same session.
    let table = text(&run(&root, &["sessions"], &path, &home).stdout);
    assert_eq!(table.lines().count(), 2, "{table}");
    assert!(table.lines().nth(1).unwrap().contains("live-conv"), "{table}");
}
