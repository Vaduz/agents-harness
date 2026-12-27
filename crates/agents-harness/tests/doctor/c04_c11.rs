//! C04 and C11: the wiring of the hooks, judged in one clone.

use super::support::*;
use crate::common::*;

#[test]
fn c04_c11_wiring() {
    let scratch = Scratch::new("doctor-c04");
    let root = harness_tree(&scratch, &[]);
    // Failing example: no wiring.
    let rows = doctor(&root);
    assert_eq!(cell(&rows, "C04-claude", "configured"), FAIL);
    assert_eq!(cell(&rows, "C11", "configured"), FAIL);
    // Giving `git add -A` to the wired bootstrap (in this clone, an sh that launches the built binary) is a deny.
    let forward = format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", bin().display());
    write_executable(&root, "src/agents_harness/bin/bootstrap", &forward);
    let wired = |entry: &str| {
        serde_json::json!({"hooks": {
            "PreToolUse": [{"matcher": "Bash|Write|Edit|MultiEdit|NotebookEdit", "hooks": [{"type": "command", "command": format!("\"$CLAUDE_PROJECT_DIR/{entry}\" hook guard")}]}],
            "SessionStart": [{"hooks": [{"type": "command", "command": format!("\"$CLAUDE_PROJECT_DIR/{entry}\" hook session-start")}]}],
            "UserPromptSubmit": [{"hooks": [{"type": "command", "command": format!("\"$CLAUDE_PROJECT_DIR/{entry}\" hook session-title")}]}],
        }})
        .to_string()
    };
    write(
        &root,
        ".claude/settings.json",
        &wired("src/agents_harness/bin/bootstrap"),
    );
    let rows = doctor(&root);
    assert_eq!(
        cells(&rows, "C04-claude"),
        [PASS, PASS, PASS],
        "{}",
        evidence(&rows, "C04-claude")
    );
    // Failing example: the bootstrap path is checked as a whole. Wiring that launches another file whose end is
    // bin/harness (including the previous version's bootstrap path) is not regarded as a call to bootstrap, even if it
    // exists and can be launched.
    for other in ["src/agents_harness/bin/harness", "tools/bin/harness"] {
        write_executable(&root, other, &forward);
        write(&root, ".claude/settings.json", &wired(other));
        let rows = doctor(&root);
        assert_eq!(
            cell(&rows, "C04-claude", "installed"),
            FAIL,
            "{other}: {}",
            evidence(&rows, "C04-claude")
        );
    }
    write(
        &root,
        ".claude/settings.json",
        &wired("src/agents_harness/bin/bootstrap"),
    );
    let rows = doctor(&root);
    assert_eq!(cell(&rows, "C11", "configured"), PASS);
    assert_eq!(evidence(&rows, "C11")["dirtyProbe"]["notified"], true);
    // Decision tables are not launched. The invocation cell is decided only by the temporary dirty clone's
    // notification, and passes even in a clone without the development environment (.venv).
    assert_eq!(cell(&rows, "C11", "invocation"), PASS, "{}", evidence(&rows, "C11"));
    let reason = evidence(&rows, "C11")["cases"]["notRun"].as_str().unwrap_or("");
    assert!(
        reason.contains("crates/agents-harness/tests/hook_session_title.rs") && reason.contains("rust-test"),
        "{reason}"
    );
}
