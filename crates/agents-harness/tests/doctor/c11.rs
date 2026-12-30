//! C11: the hook that notifies of a dirty clone.

use super::support::*;
use crate::common::*;

#[test]
fn c11_lists_the_conditions_of_its_cells() {
    // Passing example: a wired clone whose hooks start lists each condition as passing (the file is read, each of the two hooks is
    // wired and its body exists, and the notification names the file), and the document lists the same ones. Failing examples, each
    // dropping one condition: a clone that wires only SessionStart fails only the wiring of session-title; a settings file that
    // cannot be read fails the reading and leaves the other conditions not checked, with the reason that the first cell failed.
    let scratch = Scratch::new("doctor-c11-conds");
    let root = harness_tree(&scratch, &[]);
    let forward = format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", bin().display());
    write_executable(&root, "src/agents_harness/bin/bootstrap", &forward);
    let wired = |events: &[(&str, &str)]| {
        let mut hooks = serde_json::Map::new();
        for (event, name) in events {
            hooks.insert(
                (*event).to_string(),
                serde_json::json!([{"hooks": [{"type": "command", "command": format!("\"$CLAUDE_PROJECT_DIR/src/agents_harness/bin/bootstrap\" hook {name}")}]}]),
            );
        }
        serde_json::json!({ "hooks": hooks }).to_string()
    };
    let both = [("SessionStart", "session-start"), ("UserPromptSubmit", "session-title")];
    write(&root, ".claude/settings.json", &wired(&both));
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C11"), [PASS, PASS, PASS], "{}", evidence(&rows, "C11"));
    let ids: Vec<(String, String)> = conditions_of(&rows, "C11")
        .into_iter()
        .map(|(cell, id, result)| {
            assert_eq!(result, PASS, "{id}");
            (cell, id)
        })
        .collect();
    let want = [
        ("configured", "settings.readable"),
        ("configured", "session-start.wired"),
        ("installed", "session-start.exists"),
        ("configured", "session-title.wired"),
        ("installed", "session-title.exists"),
        ("invocation", "dirty.notified"),
    ];
    assert_eq!(ids, want.map(|(c, id)| (c.to_string(), id.to_string())));
    assert_listed_conditions("C11", &rows, None);

    write(&root, ".claude/settings.json", &wired(&both[..1]));
    let rows = doctor(&root);
    assert_eq!(condition(&rows, "C11", "session-title.wired").unwrap().0, FAIL);
    assert_eq!(condition(&rows, "C11", "session-start.wired").unwrap().0, PASS);
    assert_eq!(condition(&rows, "C11", "dirty.notified").unwrap().0, PASS);
    assert_eq!(cells(&rows, "C11"), [FAIL, PASS, PASS]);

    write(&root, ".claude/settings.json", "{ not json");
    let rows = doctor(&root);
    assert_eq!(cells(&rows, "C11"), [FAIL, UNCHECKED, UNCHECKED]);
    assert_eq!(condition(&rows, "C11", "settings.readable").unwrap().0, FAIL);
    for id in ["session-start.wired", "session-title.exists", "dirty.notified"] {
        let (result, reason) = condition(&rows, "C11", id).unwrap();
        assert_eq!(result, "null", "{id}");
        assert!(reason.contains("「設定」が fail"), "{id}: {reason}");
    }
}

#[test]
fn a_run_of_c11_leaves_the_state_directory_as_it_was() {
    // The probe runs the SessionStart hook in a repository that is thrown away, and the hook claims the records of its repository. Failing example (before the probe had a state directory of its own): a claim and a
    // lock file of the probe's repository stayed in the user's state after every run.
    let scratch = Scratch::new("doctor-c11-state");
    let root = harness_tree(&scratch, &[]);
    let forward = format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", bin().display());
    write_executable(&root, "src/agents_harness/bin/bootstrap", &forward);
    write(
        &root,
        ".claude/settings.json",
        &serde_json::json!({"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "\"$CLAUDE_PROJECT_DIR/src/agents_harness/bin/bootstrap\" hook session-start"}]}]}})
            .to_string(),
    );
    let state = scratch.path.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let done = run_isolated(
        &root,
        &["doctor", "--json"],
        &[("XDG_STATE_HOME", state.display().to_string())],
    );
    let rows = rows_of(&done);
    assert_eq!(condition(&rows, "C11", "dirty.notified").unwrap().0, PASS);
    let left: Vec<_> = std::fs::read_dir(&state)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}
