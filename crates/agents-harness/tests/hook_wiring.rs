//! Checks that the command in the wiring (.claude/settings.json and .agents/hooks.json) launches
//! `hook guard` through the bootstrap.
//!
//! In a derived clone with a closed mise, the current bootstrap (the form of the github install location) and the wiring are placed, and the executable is placed in the github install location
//! (github-vaduz-agents-harness/<version>/harness under installs; `ClosedMise::install` in common). The wiring and the
//! bootstrap are not changed. As a failing example, it checks that when there is no install location, the bootstrap,
//! not guard, returns the deny (it shows the install command)
//! (→ docs/decisions/doctor.md#派生の-clone-の確認は固定したバージョンの-bootstrap-を通して行う). On a machine without mise, it prints that the
//! cases were not run, and passes.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::hook::decision_of;
use common::{ClosedMise, DerivedTree, copy_exec, repo_root, text};
use serde_json::{Value, json};

const VERSION: &str = "v0.0.0";

/// What a run of the wiring's command left: the exit code (None: killed by a signal), the standard output, and the standard error.
struct WiringRun {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Launches the wiring's command with sh (as the host does, CLAUDE_PROJECT_DIR is the clone and cwd is the clone).
fn run_wiring(mise: &ClosedMise, root: &Path, command: &str, payload: &Value) -> WiringRun {
    let mut child = Command::new("/bin/sh");
    child
        .args(["-c", command])
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA);
    for (key, value) in &mise.env {
        child.env(key, value);
    }
    child.env("CLAUDE_PROJECT_DIR", root);
    let done = common::output_with_input(&mut child, payload.to_string().as_bytes());
    WiringRun {
        code: done.status.code(),
        stdout: text(&done.stdout),
        stderr: text(&done.stderr),
    }
}

/// The first command of the wiring's PreToolUse (JSON Pointer).
fn guard_command(wiring: &Value) -> String {
    let pointer = "/hooks/PreToolUse/0/hooks/0/command";
    wiring
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("the wiring has no {pointer}"))
        .to_string()
}

#[test]
fn wiring_starts_the_rust_guard_through_the_bootstrap() {
    let Some(mise) = ClosedMise::new("wiring") else {
        eprintln!("no mise, so the wiring set is not run");
        return;
    };
    // Pin the name of the github tool that the current bootstrap looks up (one line of conf.d), and place the
    // executable in that install location.
    let root = DerivedTree::build(&mise, VERSION).root;
    let placed = mise.install(VERSION);
    let package = repo_root().join("src/agents_harness");
    let bootstrap = root.join(".agents/harness/bin/bootstrap");
    copy_exec(&package.join("bin/bootstrap"), &bootstrap);
    let claude: Value =
        serde_json::from_str(&fs::read_to_string(package.join("wiring/claude-settings.json")).unwrap()).unwrap();
    let codex: Value =
        serde_json::from_str(&fs::read_to_string(package.join("wiring/codex-hooks.json")).unwrap()).unwrap();
    let claude_guard = guard_command(&claude);
    assert!(claude_guard.ends_with("hook guard"), "{claude_guard}");

    let bash = |command: &str| json!({"tool_name": "Bash", "tool_input": {"command": command}, "cwd": root.display().to_string()});
    let WiringRun { code, stdout, stderr } = run_wiring(&mise, &root, &claude_guard, &bash("git add -A"));
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(decision_of(&stdout), "deny", "{stdout}{stderr}");
    let WiringRun { code, stdout, stderr } = run_wiring(&mise, &root, &claude_guard, &bash("git status"));
    assert_eq!(
        (code, decision_of(&stdout)),
        (Some(0), "allow".to_string()),
        "{stdout}{stderr}"
    );
    // What was launched is the executable in the install location.
    let WiringRun { stdout: version, .. } = run_wiring(
        &mise,
        &root,
        "\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\" --version",
        &json!({}),
    );
    assert_eq!(version.trim(), format!("agents-harness {}", env!("CARGO_PKG_VERSION")));

    // The Codex wiring (the command of `.agents/hooks.json`, read through the symlink `.codex/hooks.json`).
    let command = guard_command(&codex);
    assert!(command.ends_with("hook guard agent=codex"), "{command}");
    let WiringRun { code, stdout, stderr } = run_wiring(&mise, &root, &command, &bash("git push --force origin main"));
    assert_eq!(
        (code, decision_of(&stdout)),
        (Some(0), "deny".to_string()),
        "{stdout}{stderr}"
    );
    assert!(stdout.contains("Codex \\u306e PreToolUse \\u306f ask"), "{stdout}");

    // Failing example: without the install location, the bootstrap cannot launch the executable and returns a deny
    // itself (it stops even git status, and the reason is the guidance for installing). It can be told apart from
    // guard's decision.
    fs::remove_file(&placed).unwrap();
    let WiringRun { code, stdout, stderr } = run_wiring(&mise, &root, &claude_guard, &bash("git status"));
    assert_eq!(
        (code, decision_of(&stdout)),
        (Some(0), "deny".to_string()),
        "{stdout}{stderr}"
    );
    assert!(stdout.contains("harness を起動できない"), "{stdout}");
}

/// The Stop hooks of `harness message` as the package wires them: Claude's `message-wait` runs in the background and wakes Claude (`asyncRewake`, with a `timeout` longer than the hook's own limit, since the host cuts a hook at 600 seconds when the wiring has none),
/// and Codex's `message-stop` is an `async` hook with a timeout longer than its own limit. Both sit beside what was there (`session-stop` stays the first hook of its group).
#[test]
fn wiring_holds_the_message_stop_hooks_beside_the_existing_ones() {
    let package = repo_root().join("src/agents_harness");
    let read =
        |name: &str| -> Value { serde_json::from_str(&fs::read_to_string(package.join(name)).unwrap()).unwrap() };
    let claude = read("wiring/claude-settings.json");
    let hooks = claude.pointer("/hooks/Stop/0/hooks").and_then(Value::as_array).unwrap();
    assert!(
        hooks[0]["command"].as_str().unwrap().ends_with("hook session-stop"),
        "{hooks:?}"
    );
    let wait = &hooks[1];
    assert!(
        wait["command"].as_str().unwrap().ends_with("hook message-wait"),
        "{wait}"
    );
    assert_eq!(wait["asyncRewake"], json!(true));
    // A turn that ends with an API error runs `StopFailure` in place of `Stop`, so the same hook is wired there (and nothing else, with no matcher: every kind of error).
    assert_eq!(
        claude.pointer("/hooks/StopFailure"),
        Some(&json!([{ "hooks": [wait] }]))
    );
    // The exact comparison with the hook's own limit is in the unit table of message/core/wait.rs.
    assert!(wait["timeout"].as_u64().unwrap() > 600, "{wait}");
    // Failing: the synchronous session-stop is not a background hook.
    assert!(hooks[0].get("asyncRewake").is_none());
    let codex = read("wiring/codex-hooks.json");
    let stop = codex.pointer("/hooks/Stop/0/hooks/0").unwrap();
    assert!(
        stop["command"].as_str().unwrap().ends_with("hook message-stop"),
        "{stop}"
    );
    assert_eq!(stop["async"], json!(true));
    assert!(stop["timeout"].as_u64().unwrap() > 600, "{stop}");
    // The guard of PreToolUse is still the first hook of Codex's wiring.
    assert!(guard_command(&codex).ends_with("hook guard agent=codex"));
}

/// The permission rules that let the machine's own bookkeeping commands through without a prompt: `harness message` and `harness tasks`. `tasks` writes only the record of tasks outside the clones, and
/// tells the other side by the way `message` does, so the same reason holds. Each is in the package's wiring and in this repository's own settings. Failing example: the same settings
/// without the rule do not allow it. The rule is only the one name, so a longer name that starts the same (`harness tasks-x`) is not covered by it.
#[test]
fn the_permission_rules_let_the_tasks_and_message_commands_through() {
    let root = repo_root();
    let allowed = |settings: &Value, rule: &str| {
        settings
            .pointer("/permissions/allow")
            .and_then(Value::as_array)
            .is_some_and(|rules| rules.iter().any(|one| one == rule))
    };
    for file in [
        "src/agents_harness/wiring/claude-settings.json",
        ".claude/settings.json",
    ] {
        let settings: Value = serde_json::from_str(&fs::read_to_string(root.join(file)).unwrap()).unwrap();
        for rule in ["Bash(harness message:*)", "Bash(harness tasks:*)"] {
            assert!(allowed(&settings, rule), "{file} lacks {rule}");
        }
        // Failing: without the rule the settings do not allow it, and a rule for a longer name does not stand for it.
        let mut without = settings.clone();
        without["permissions"]["allow"]
            .as_array_mut()
            .unwrap()
            .retain(|one| one != "Bash(harness tasks:*)");
        assert!(!allowed(&without, "Bash(harness tasks:*)"), "{file}");
        assert!(!allowed(&without, "Bash(harness tasks-x:*)"), "{file}");
        assert!(
            allowed(&without, "Bash(harness message:*)"),
            "{file}: only the one rule is removed"
        );
    }
}

/// The permission rules that let the search of the documents (`harness doc-search`) through without a prompt: the form that calls by name and the form that calls the bootstrap by the path of that clone (a derived repository's in the
/// package's wiring, this repository's own in its settings). Failing example: the same settings without the two rules allow neither form. A longer name that starts the same (`harness doc-search-x`) is not covered.
#[test]
fn the_permission_rules_let_the_search_of_the_documents_through() {
    let root = repo_root();
    for (file, entry) in [
        (
            "src/agents_harness/wiring/claude-settings.json",
            ".agents/harness/bin/bootstrap",
        ),
        (".claude/settings.json", "src/agents_harness/bin/bootstrap"),
    ] {
        let settings: Value = serde_json::from_str(&fs::read_to_string(root.join(file)).unwrap()).unwrap();
        let allow = settings["permissions"]["allow"].as_array().unwrap();
        let rules = [
            "Bash(harness doc-search:*)".to_string(),
            format!("Bash({entry} doc-search:*)"),
        ];
        for rule in &rules {
            assert!(allow.contains(&json!(rule)), "{file} lacks {rule}");
        }
        // Failing: with the two rules removed neither form is allowed, and the other rules stay.
        let without: Vec<&Value> = allow
            .iter()
            .filter(|one| !rules.iter().any(|rule| *one == rule))
            .collect();
        assert_eq!(without.len() + rules.len(), allow.len(), "{file}");
        for rule in &rules {
            assert!(!without.contains(&&json!(rule)), "{file}");
        }
        assert!(!allow.contains(&json!("Bash(harness doc-search-x:*)")), "{file}");
    }
}
