use std::fs;
use std::path::Path;
use std::process::Command;

use crate::common::{LANG_ENV, LANG_JA, Scratch, bare_path, bin, output_with_input, text};
use crate::{CONFIG, clone_with};

/// A `session_start` row that appends the phase and the directory to `../mark`, optionally failing before it.
fn start_row(fail: bool) -> String {
    let fail = if fail { "echo broken >&2; exit 3; " } else { "" };
    format!(
        "[[phase.session_start]]\nlabel = \"mark\"\ncommand = \"/bin/sh\"\nargs = [\"-c\", \"{fail}echo \\\"$HARNESS_PHASE|$PWD\\\" >> ../mark\"]\n"
    )
}

/// The `session-start-tools` hook launched from the clone's root with an empty environment (the hook reads the payload on standard input). The exit code is always 0; the standard output is the JSON the host reads, or empty.
fn hook(root: &Path, scratch: &Scratch) -> (String, String) {
    hook_in(root, scratch, &[])
}

/// `hook()` with environment variables added.
fn hook_in(root: &Path, scratch: &Scratch, env: &[(&str, &str)]) -> (String, String) {
    let mut command = Command::new(bin());
    command
        .args(["hook", "session-start-tools"])
        .current_dir(root)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(LANG_ENV, LANG_JA)
        .env("HOME", &scratch.path)
        .env("PATH", bare_path(&scratch.path))
        .env("XDG_RUNTIME_DIR", &scratch.path)
        .env("XDG_STATE_HOME", scratch.path.join("state"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .envs(env.iter().copied());
    let payload = serde_json::json!({"cwd": root.display().to_string()}).to_string();
    let done = output_with_input(&mut command, payload.as_bytes());
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    (text(&done.stdout), text(&done.stderr))
}

#[test]
fn the_start_of_a_session_runs_the_committed_commands_in_the_clone_and_says_nothing() {
    let scratch = Scratch::new("phases-start");
    let root = clone_with(&scratch, Some(&start_row(false)));
    let (stdout, _) = hook(&root, &scratch);
    // Passing example: it ran once, in the clone, and a start that goes well leaves standard output empty (the host reads it as JSON).
    let real = fs::canonicalize(&root).unwrap();
    assert_eq!(
        fs::read_to_string(scratch.path.join("mark")).unwrap(),
        format!("session_start|{}\n", real.display())
    );
    assert_eq!(stdout.trim(), "", "{stdout}");
    // Failing example: written in the working tree but not committed, so it does not run again.
    fs::remove_file(scratch.path.join("mark")).unwrap();
    fs::write(
        root.join(CONFIG),
        format!(
            "{}\n[[phase.session_start]]\ncommand = \"/bin/sh\"\nargs = [\"-c\", \"echo second >> ../mark\"]\n",
            start_row(false)
        ),
    )
    .unwrap();
    let _ = hook(&root, &scratch);
    assert_eq!(
        fs::read_to_string(scratch.path.join("mark")).unwrap().lines().count(),
        1
    );
    // A clone with no settings, and settings that do not mention a phase, run nothing.
    let scratch = Scratch::new("phases-start-none");
    let root = clone_with(&scratch, None);
    assert_eq!(hook(&root, &scratch).0.trim(), "");
    assert!(!scratch.path.join("mark").exists());
}

#[test]
fn a_failing_command_at_the_start_is_one_warning_in_the_json_and_the_start_goes_on() {
    let scratch = Scratch::new("phases-start-fails");
    let root = clone_with(&scratch, Some(&start_row(true)));
    let (stdout, _) = hook(&root, &scratch);
    let body: serde_json::Value = serde_json::from_str(&stdout).unwrap_or_else(|err| panic!("{err}: {stdout}"));
    let message = body["systemMessage"].as_str().unwrap_or_default();
    assert!(
        message.contains("mark が失敗した: 終了コード 3") && message.contains("broken"),
        "{stdout}"
    );
    assert!(!scratch.path.join("mark").exists());
}

/// In a cloud session the context of the agent has the first line of the failure and the command of the row, without its
/// output. Failing examples: outside a cloud session there is no context and the person's line is the same, and a row that
/// goes well adds nothing in a cloud session either.
#[test]
fn a_cloud_session_gives_the_agent_the_line_and_the_command_of_a_row_that_failed() {
    let output_of = |label: &str, fail: bool, env: &[(&str, &str)]| {
        let scratch = Scratch::new(&format!("phases-start-agent-{label}"));
        let root = clone_with(&scratch, Some(&start_row(fail)));
        let (stdout, _) = hook_in(&root, &scratch, env);
        if stdout.trim().is_empty() {
            return serde_json::Value::Null;
        }
        serde_json::from_str(&stdout).unwrap_or_else(|err| panic!("{err}: {stdout}"))
    };
    let remote = [("CLAUDE_CODE_REMOTE", "true")];
    let cloud = output_of("cloud", true, &remote);
    let context = cloud["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or_default();
    assert!(
        context.starts_with("フェーズ session_start: mark が失敗した: 終了コード 3。手動で実行する: /bin/sh -c '"),
        "{context:?}"
    );
    // The command names the text `echo broken`; the output of the run, a line `broken`, and the path of the log are left out.
    assert!(
        !context.lines().any(|line| line == "broken") && !context.contains("出力の全文"),
        "{context:?}"
    );
    let local = output_of("local", true, &[]);
    assert!(local["hookSpecificOutput"].is_null(), "{local}");
    let person = |body: &serde_json::Value| {
        let message = body["systemMessage"].as_str().unwrap_or_default().to_string();
        // The path of the log differs between the two scratch directories.
        message
            .lines()
            .filter(|line| !line.starts_with("出力の全文"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(person(&local), person(&cloud));
    assert!(person(&local).contains("broken"), "{local}");
    assert_eq!(output_of("cloud-goes-well", false, &remote), serde_json::Value::Null);
}
