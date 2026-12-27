//! Decision table for the `instructions-loaded` hook.

use crate::common::{self, Scratch, bare_path, git_tree, text};
use crate::{SESSION, run_hook};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Output;

fn instructions_loaded(root: &Path, file: &str, reason: &str, parent: Option<&str>) -> Output {
    let mut payload = json!({"cwd": root.display().to_string(), "session_id": SESSION, "hook_event_name": "InstructionsLoaded", "file_path": file, "memory_type": "Project", "load_reason": reason});
    if let Some(parent) = parent {
        payload["parent_file_path"] = json!(parent);
    }
    run_hook(root, "instructions-loaded", &payload, &[])
}

// The hook records one line per instruction file that is inside the clone (the time, the path relative to the clone,
// the reason, and the file that imported it), prints nothing, and always ends with 0. A file outside the clone (the
// user's own CLAUDE.md) and a payload that is not JSON leave no record. A pair on the same session: inside is recorded,
// outside is not.
#[test]
fn instructions_loaded_records_the_files_of_the_clone() {
    let scratch = Scratch::new("instructions-loaded");
    let root = git_tree(
        &scratch,
        &[
            (".gitignore", "log/\n"),
            ("CLAUDE.md", "@AGENTS.md\n"),
            ("AGENTS.md", "x\n"),
        ],
    );
    let (claude, agents) = (
        root.join("CLAUDE.md").display().to_string(),
        root.join("AGENTS.md").display().to_string(),
    );
    for done in [
        instructions_loaded(&root, &claude, "session_start", None),
        instructions_loaded(&root, &agents, "include", Some(&claude)),
        instructions_loaded(&root, "/etc/hostname", "session_start", None),
    ] {
        assert_eq!(text(&done.stdout), "");
    }
    let record = fs::read_to_string(root.join(format!("log/agent/{SESSION}.instructions"))).unwrap();
    let fields: Vec<Vec<&str>> = record.lines().map(|line| line.split('\t').collect()).collect();
    assert_eq!(fields.len(), 2, "{record}");
    assert!(fields[0][0].parse::<i64>().is_ok_and(|at| at > 1_700_000_000));
    assert_eq!(fields[0][1..], ["CLAUDE.md", "session_start", ""]);
    assert_eq!(fields[1][1..], ["AGENTS.md", "include", "CLAUDE.md"]);
    // A payload that is not JSON is not an error and leaves nothing.
    let before = record.clone();
    let mut command = std::process::Command::new(common::bin());
    command
        .args(["hook", "instructions-loaded"])
        .current_dir(&root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", bare_path(scratch.path.as_path()));
    let done = common::output_with_input(&mut command, b"not json");
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(
        fs::read_to_string(root.join(format!("log/agent/{SESSION}.instructions"))).unwrap(),
        before
    );
}
