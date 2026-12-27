//! Decision table for session-title (UserPromptSubmit)
//! (→ docs/decisions/guard.md#guard-の正規表現の設定は-regex-crate-で読み読めない形は当たらない扱いにする).
//!
//! The rows are in title_table. The hook is launched and checked
//! through the sessionTitle it prints (the summary uses a clone with `[session] format = "{task}"`; whether a name is
//! already set is checked by passing a transcript and seeing whether the hook gives a title). The role's environment
//! variables are removed by default when running.

mod common;
mod title_table;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Scratch, bare_path, text};
use serde_json::{Value, json};

/// A git clone `<scratch>/myrepo` (the name goes into sessionTitle). If `toml` is Some, the settings are placed.
fn tree(scratch: &Scratch, toml: Option<&str>) -> PathBuf {
    let root = scratch.path.join(title_table::ROOT_NAME);
    fs::create_dir_all(&root).unwrap();
    common::git(&root, &["init", "-q", "."]);
    if let Some(toml) = toml {
        common::write(&root, ".config/agent-harness.toml", toml);
    }
    root
}

/// Launches the hook and returns the JSON it printed (Null if it printed nothing).
fn run_hook(root: &Path, payload: &Value, env: &[(&str, &str)]) -> Value {
    use std::process::Command;
    let mut command = Command::new(common::bin());
    command
        .args(["hook", "session-title"])
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("HOME", root)
        .env("PATH", bare_path(root))
        .env("CLAUDE_PROJECT_DIR", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    for (key, value) in env {
        command.env(key, value);
    }
    let done = common::output_with_input(&mut command, payload.to_string().as_bytes());
    assert_eq!(done.status.code(), Some(0), "the hook failed: {}", text(&done.stderr));
    let stdout = text(&done.stdout);
    if stdout.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&stdout).unwrap()
    }
}

fn title_of(body: &Value) -> Option<String> {
    body["hookSpecificOutput"]["sessionTitle"].as_str().map(str::to_string)
}

fn with_cwd(root: &Path, payload: &str) -> Value {
    let mut value: Value = serde_json::from_str(payload).unwrap();
    value["cwd"] = json!(root.display().to_string());
    value["transcript_path"] = json!("");
    value
}

#[test]
fn phrase_from_the_prompt() {
    let scratch = Scratch::new("title-phrase");
    let root = tree(&scratch, Some("[session]\nformat = \"{task}\"\n"));
    for (expected, prompt) in title_table::PHRASE {
        let payload = json!({"session_id": title_table::SESSION_ID, "prompt": prompt, "transcript_path": "", "cwd": root.display().to_string()});
        assert_eq!(
            title_of(&run_hook(&root, &payload, &[])).as_deref(),
            *expected,
            "task_phrase: {prompt:?}"
        );
    }
}

#[test]
fn already_named_sessions_stay_silent() {
    let scratch = Scratch::new("title-named");
    let root = tree(&scratch, Some(""));
    let expected_name = format!("{}-{}", title_table::ROOT_NAME, &title_table::SESSION_ID[..8]);
    let run = |transcript: &str| {
        let payload = json!({"session_id": title_table::SESSION_ID, "prompt": "x", "transcript_path": transcript, "cwd": root.display().to_string()});
        title_of(&run_hook(&root, &payload, &[]))
    };
    for (index, (named, lines)) in title_table::NAMED.iter().enumerate() {
        let path = scratch.path.join(format!("transcript-{index}.jsonl"));
        if let Some(lines) = lines {
            fs::write(&path, lines.join("\n") + "\n").unwrap();
        }
        let got = run(&path.display().to_string());
        assert_eq!(got.is_none(), *named, "already_named case {index}: {got:?}");
        if !named {
            assert_eq!(got.as_deref(), Some(expected_name.as_str()));
        }
    }
    // Empty (the payload has no transcript_path) means "not yet named". Unreadable (a directory) falls back to "named".
    assert!(run("").is_some());
    assert!(run(&scratch.path.display().to_string()).is_none());
}

#[test]
fn names_from_session_id_and_role() {
    let scratch = Scratch::new("title-names");
    let root = tree(&scratch, Some(""));
    for (expected, payload) in title_table::NAME {
        assert_eq!(
            title_of(&run_hook(&root, &with_cwd(&root, payload), &[])).as_deref(),
            *expected,
            "session_name: {payload}"
        );
    }
    for (expected, payload, role) in title_table::ROLE_NAME {
        let env = [("AGENT_ROLE", *role)];
        let got = title_of(&run_hook(&root, &with_cwd(&root, payload), &env));
        assert_eq!(got.as_deref(), *expected, "session_name role={role:?}: {payload}");
    }
    for (role, env) in title_table::ROLE_ENV {
        let payload = json!({"session_id": title_table::SESSION_ID, "prompt": "x", "transcript_path": "", "cwd": root.display().to_string()});
        let id8 = &title_table::SESSION_ID[..8];
        let want = if role.is_empty() {
            format!("myrepo-{id8}")
        } else {
            format!("myrepo-{role}-{id8}")
        };
        assert_eq!(
            title_of(&run_hook(&root, &payload, env)),
            Some(want),
            "role_from_env: {env:?}"
        );
    }
}

#[test]
fn session_settings() {
    for (toml, expected, label, (with_id, wrapped), env) in title_table::SESSION {
        let scratch = Scratch::new("title-session");
        let root = tree(&scratch, Some(toml));
        let mut payload = json!({
            "prompt": if *wrapped { title_table::CROSS_SESSION } else { "ドロワーの設定タブを元に戻す" },
            "transcript_path": "",
            "cwd": root.display().to_string(),
        });
        if *with_id {
            payload["session_id"] = json!(title_table::SESSION_ID);
        }
        let want = expected.map(|template| {
            template
                .replace("{root}", title_table::ROOT_NAME)
                .replace("{id8}", &title_table::SESSION_ID[..8])
                .replace("{id4}", &title_table::SESSION_ID[..4])
        });
        assert_eq!(title_of(&run_hook(&root, &payload, env)), want, "session: {label}");
    }
}

#[test]
fn names_even_when_the_config_is_broken() {
    for (toml, label) in title_table::TOML {
        let scratch = Scratch::new("title-toml");
        let root = tree(&scratch, *toml);
        let payload = json!({"prompt": "何か作業する", "transcript_path": "", "cwd": root.display().to_string(), "session_id": title_table::SESSION_ID});
        let body = run_hook(&root, &payload, &[]);
        assert_eq!(
            title_of(&body),
            Some(format!("myrepo-{}", &title_table::SESSION_ID[..8])),
            "TOML: {label}"
        );
        let broken = toml.is_none_or(|toml| toml.starts_with("[advisory\n"));
        assert_eq!(body.get("systemMessage").is_some(), broken, "TOML: {label}: {body}");
    }
}
