//! T18 Whether the readers of the harness can still read the files the hosts wrote last.
//!
//! The hosts' files are written by hand in the form of the real ones (the lines have the shape of the real lines and carry made-up words), under a `HOME` of the case, so the files of the user are never read.

use super::support::*;
use crate::common::*;
use serde_json::json;
use std::fs;
use std::path::Path;

fn jsonl(lines: &[serde_json::Value]) -> String {
    lines.iter().map(|line| line.to_string() + "\n").collect()
}

/// A rollout of Codex in the form it writes now.
fn current_rollout(version: &str) -> String {
    jsonl(&[
        json!({"type":"session_meta","payload":{"id":"x","cli_version":version}}),
        json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"打つ"}]}}}),
        json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","content":[{"type":"output_text","text":"返す"}]}}}),
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"返す"}]}}),
    ])
}

/// A rollout of a Codex that has changed its form: the agent speaks as an item the reader does not know, and the `response_item` is still written.
fn changed_rollout(version: &str) -> String {
    jsonl(&[
        json!({"type":"session_meta","payload":{"id":"x","cli_version":version}}),
        json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"BrandNewMessage","content":[{"type":"text","text":"返す"}]}}}),
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"返す"}]}}),
    ])
}

fn put_rollout(home: &Path, text: &str) {
    write(
        home,
        ".codex/sessions/2026/11/10/rollout-2026-11-10T01-00-00-01a1c8fc-0000-0000-0000-000000000000.jsonl",
        text,
    );
}

fn rows_at(root: &Path) -> Rows {
    let env = vec![
        ("HOME", root.display().to_string()),
        ("PATH", format!("{}:/usr/bin:/bin", bare_path(root))),
    ];
    let rows = rows_of(&run_isolated(root, &["doctor", "--json", "--local"], &env));
    assert_t03_passes(&rows);
    rows
}

fn note(rows: &Rows) -> String {
    rows["T18"]["remediation"].as_str().unwrap_or("").to_string()
}

#[test]
fn a_reader_that_takes_nothing_from_a_changed_form_is_a_note_and_the_item_stays_a_pass() {
    let scratch = Scratch::new("doctor-t18");
    let root = git_tree(&scratch, &[]);
    // Failing example: the agent's words are in an item the reader does not know, and the host is newer than the one the readers were checked against. The note names the reader and the file (by the start of
    // its name), the new kind, and the version; the cells pass (the exit code must stay 0 for a commit).
    put_rollout(&root, &changed_rollout("0.999.0"));
    let rows = rows_at(&root);
    assert_eq!(cells(&rows, "T18"), ["pass", "pass", "pass"]);
    assert_eq!(state(&rows, "T18"), "implemented");
    let said = note(&rows);
    for word in [
        "Codex の rollout から発言を読み取る処理",
        "1 ファイルのうち",
        "01a1c8fc",
        "BrandNewMessage",
        "0.999.0",
        "table.rs",
    ] {
        assert!(said.contains(word), "{word}: {said}");
    }
    let codex = &evidence(&rows, "T18")["readers"]["codexSpeech"];
    assert_eq!(
        (codex["files"].as_u64(), codex["notTaken"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(
        codex["unknownKinds"],
        json!(["event_msg/item_completed/BrandNewMessage"])
    );
    assert_eq!(codex["newerThanMeasured"], true);
    // The words of the file are in none of what is said.
    assert!(!said.contains("返す") && !evidence(&rows, "T18").to_string().contains("返す"));
}

#[test]
fn a_new_kind_of_line_and_a_newer_host_alone_are_not_a_note_and_a_machine_with_no_record_is_silent() {
    let scratch = Scratch::new("doctor-t18-quiet");
    let root = git_tree(&scratch, &[]);
    // Passing example: the form the reader knows, in a record that a newer host wrote with a kind of line the table does not have; everything is taken, so there is no note (the kind and the version are in the evidence).
    let mut text = current_rollout("0.999.0");
    text.push_str(&jsonl(&[
        json!({"type":"event_msg","payload":{"type":"brand_new_event"}}),
    ]));
    put_rollout(&root, &text);
    let rows = rows_at(&root);
    assert_eq!(
        (state(&rows, "T18"), note(&rows)),
        ("implemented".to_string(), String::new())
    );
    let codex = &evidence(&rows, "T18")["readers"]["codexSpeech"];
    assert_eq!(codex["notTaken"].as_u64(), Some(0));
    assert_eq!(codex["unknownKinds"], json!(["event_msg/brand_new_event"]));
    assert_eq!(codex["newerThanMeasured"], true);
    // Passing example: a machine without any record of a host: the invocation cell is not checked, and there is nothing to say.
    let bare = Scratch::new("doctor-t18-bare");
    let empty = git_tree(&bare, &[]);
    let rows = rows_at(&empty);
    assert_eq!(
        (state(&rows, "T18"), note(&rows)),
        ("implemented".to_string(), String::new())
    );
    assert_eq!(cells(&rows, "T18"), ["pass", "pass", "null"]);
    assert_eq!(evidence(&rows, "T18")["sampledFiles"].as_u64(), Some(0));
    assert!(fs::metadata(empty.join(".codex")).is_err());
}

#[test]
fn the_records_of_claude_are_read_and_a_ledger_file_without_its_ids_is_a_note() {
    let scratch = Scratch::new("doctor-t18-claude");
    let root = git_tree(&scratch, &[]);
    let record = jsonl(&[
        json!({"type":"user","uuid":"u1","timestamp":"2026-11-10T01:00:00.000Z","version":"2.1.322","message":{"content":"打つ"}}),
        json!({"type":"assistant","uuid":"u2","timestamp":"2026-11-10T01:00:05.000Z","version":"2.1.322","message":{"id":"m1","content":[{"type":"text","text":"返す"}],"usage":{"input_tokens":1,"output_tokens":2}}}),
    ]);
    write(&root, ".claude/projects/-w-repo/aaaa-0001.jsonl", &record);
    write(
        &root,
        ".claude/sessions/101.json",
        r#"{"pid":101,"sessionId":"s1","version":"2.1.322","status":"idle"}"#,
    );
    // Passing: what the readers of Claude should take is taken.
    let rows = rows_at(&root);
    assert_eq!(note(&rows), "");
    let claude = &evidence(&rows, "T18")["readers"];
    assert_eq!(claude["claudeSpeech"]["files"].as_u64(), Some(1));
    assert_eq!(claude["claudeLedger"]["files"].as_u64(), Some(1));
    // Failing: a file of the registry that lacks its `pid` (a form the reader does not know).
    write(
        &root,
        ".claude/sessions/102.json",
        r#"{"id":102,"sessionKey":"s2","status":"idle"}"#,
    );
    let said = note(&rows_at(&root));
    assert!(
        said.contains("Claude のセッションの一覧を読み取る処理")
            && said.contains("2 ファイルのうち")
            && said.contains("（102）"),
        "{said}"
    );
}
