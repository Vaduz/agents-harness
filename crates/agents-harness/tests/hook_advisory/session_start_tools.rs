//! Decision table for the `session-start-tools` hook.

use crate::common::{Scratch, bare_path, fake_bin, git_tree, repo_root, text, write};
use crate::{SESSION, body, calls, context, hooks_path, hooks_tree, message, run_hook, start_tools};
use serde_json::json;
use std::fs;

#[test]
fn start_tools_leaves_hooks_path_when_other_hooks_exist() {
    // On a clone that has other hooks in `.git/hooks`, it does not point and stays silent (doctor's C12 gives the
    // reason and the steps).
    let scratch = Scratch::new("start-hooks-other");
    let root = hooks_tree(&scratch);
    write(&root, ".git/hooks/commit-msg", "#!/bin/sh\n");
    assert_eq!(text(&start_tools(&root, &[]).stdout), "");
    assert_eq!(
        hooks_path(&root),
        "",
        "core.hooksPath was pointed in a clone that has other hooks"
    );
}

/// A clone with a fake mise that records its calls. `install` makes the dictionary when `works` is true and fails
/// otherwise; `where` answers only once the file is there.
fn dictionary_mise(root: &std::path::Path, works: bool) -> Vec<(&'static str, String)> {
    let bin = root.join(".tools");
    let place = root.parent().unwrap().join("dictionary");
    std::fs::create_dir_all(&place).unwrap();
    let install = if works {
        format!(": > '{}/system_small.dic'", place.display())
    } else {
        "echo 'mise ERROR no network' >&2; exit 1".to_string()
    };
    fake_bin(
        &bin,
        "mise",
        &format!(
            "echo \"$*\" >> '{log}'\ncase \"$1\" in\nwhere) [ -f '{place}/system_small.dic' ] || exit 1; echo '{place}';;\ninstall) {install};;\nesac",
            log = bin.join("calls.log").display(),
            place = place.display()
        ),
    );
    vec![
        ("PATH", format!("{}:{}", bin.display(), bare_path(root))),
        (
            "XDG_STATE_HOME",
            root.parent().unwrap().join("state").display().to_string(),
        ),
    ]
}

fn dictionary_installs(root: &std::path::Path) -> usize {
    calls(root)
        .iter()
        .filter(|call| call.starts_with("install http:sudachidict-small[url="))
        .count()
}

#[test]
fn start_tools_installs_the_search_dictionary_only_where_sudachi_is_chosen() {
    let scratch = Scratch::new("start-dictionary");
    let root = git_tree(&scratch, &[("a.txt", "x\n")]);
    let env = dictionary_mise(&root, true);
    let start = || {
        let payload = json!({"cwd": root.display().to_string()});
        run_hook(&root, "session-start-tools", &payload, &env)
    };
    // The default does not install.
    assert_eq!(text(&start().stdout), "");
    assert_eq!(dictionary_installs(&root), 0);

    write(
        &root,
        ".config/agent-harness.toml",
        "[docs]\nsearch_tokenizer = \"sudachi\"\n",
    );
    assert_eq!(message(&start()), "文書の検索の Sudachi の辞書を入れた（20261015）");
    assert_eq!(dictionary_installs(&root), 1);
    // Once it is there, nothing is done.
    assert_eq!(text(&start().stdout), "");
    assert_eq!(dictionary_installs(&root), 1);
}

#[test]
fn start_tools_does_not_retry_a_failed_dictionary_install_for_a_day() {
    let scratch = Scratch::new("start-dictionary-fail");
    let root = git_tree(&scratch, &[("a.txt", "x\n")]);
    let env = dictionary_mise(&root, false);
    write(
        &root,
        ".config/agent-harness.toml",
        "[docs]\nsearch_tokenizer = \"sudachi\"\n",
    );
    let start = || {
        let payload = json!({"cwd": root.display().to_string()});
        run_hook(&root, "session-start-tools", &payload, &env)
    };
    let first = message(&start());
    assert!(first.contains("mise ERROR no network"), "{first}");
    assert!(first.contains("harness install"), "{first}");
    assert_eq!(text(&start().stdout), "");
    assert_eq!(dictionary_installs(&root), 1);
    // A day later it tries again.
    let mark = root
        .parent()
        .unwrap()
        .join("state/agents-harness/sudachi/20261015.failed");
    let yesterday = std::time::SystemTime::now() - std::time::Duration::from_hours(25);
    std::fs::File::options()
        .write(true)
        .open(&mark)
        .unwrap()
        .set_modified(yesterday)
        .unwrap();
    assert!(message(&start()).contains("mise ERROR no network"));
    assert_eq!(dictionary_installs(&root), 2);
}

#[test]
fn start_tools_installs_missing_linter_tools() {
    let scratch = Scratch::new("start-tools");
    let root = git_tree(&scratch, &[("a.sh", "echo\n")]);
    let bin = root.join(".tools");
    fake_bin(
        &bin,
        "mise",
        &format!(
            "echo \"$*\" >> '{}'\nif [ \"$1\" = which ]; then exit 1; fi\nexit 0",
            root.join(".tools/calls.log").display()
        ),
    );
    let path = vec![("PATH", format!("{}:{}", bin.display(), bare_path(&root)))];
    let done = run_hook(
        &root,
        "session-start-tools",
        &json!({"cwd": root.display().to_string()}),
        &path,
    );
    assert!(
        message(&done).starts_with("linter のツールをインストールした: shellcheck"),
        "{}",
        text(&done.stdout)
    );
    assert_eq!(calls(&root).last().map(String::as_str), Some("install shellcheck"));
    // If it is turned off in the settings, it does nothing.
    write(&root, ".config/agent-harness.toml", "[linters]\ninstall = false\n");
    assert_eq!(
        text(
            &run_hook(
                &root,
                "session-start-tools",
                &json!({"cwd": root.display().to_string()}),
                &path
            )
            .stdout
        ),
        ""
    );
}

/// Passing example: a cloud session installs a linter tool with its version and asks the versions host. Failing example:
/// outside one, the name alone goes to mise and the host stays off.
#[test]
fn start_tools_asks_the_versions_host_for_linter_tools_in_a_cloud_session_only() {
    let shipped = fs::read_to_string(repo_root().join("src/agents_harness/harness-tools.toml")).expect("declaration");
    let version = shipped
        .lines()
        .find_map(|line| line.strip_prefix("shellcheck = "))
        .expect("shellcheck is declared")
        .trim_matches('"');
    for (label, remote, listed, want) in [
        (
            "shipped",
            Some("true"),
            "{}",
            format!("true 1 install shellcheck@{version}"),
        ),
        (
            "override",
            Some("true"),
            r#"{"shellcheck":[{"requested_version":"0.10"}]}"#,
            "true 1 install shellcheck@0.10".to_string(),
        ),
        ("local", None, "{}", "false unset install shellcheck".to_string()),
    ] {
        let scratch = Scratch::new(&format!("start-tools-cloud-{label}"));
        let root = git_tree(&scratch, &[("a.sh", "echo\n")]);
        let bin = root.join(".tools");
        fake_bin(
            &bin,
            "mise",
            &format!(
                "[ \"$1\" = which ] && exit 1\n[ \"$1\" = ls ] && echo '{listed}' && exit 0\necho \"$MISE_USE_VERSIONS_HOST ${{MISE_NO_CONFIG-unset}} $*\" >> '{}'",
                bin.join("calls.log").display()
            ),
        );
        let mut env = vec![("PATH", format!("{}:{}", bin.display(), bare_path(&root)))];
        env.extend(remote.map(|value| ("CLAUDE_CODE_REMOTE", value.to_string())));
        start_tools(&root, &env);
        assert_eq!(calls(&root).last(), Some(&want), "{label}");
    }
}

/// `session-start` could not start in a new cloud container: its context is given here, once. Failing example: without
/// the mark, nothing of it is said.
#[test]
fn start_tools_says_what_a_missed_session_start_would_have_said() {
    let scratch = Scratch::new("start-tools-missed");
    let root = git_tree(&scratch, &[("a.txt", "x\n")]);
    fs::create_dir_all(root.join("tmp")).expect("tmp/");
    let mark = scratch.path.join("missed-session-start");
    let env = vec![(
        "AGENTS_HARNESS_MISSED",
        scratch.path.join("missed-").display().to_string(),
    )];
    let run = || {
        let payload = json!({"cwd": root.display().to_string(), "session_id": SESSION});
        run_hook(&root, "session-start-tools", &payload, &env)
    };
    assert_eq!(text(&run().stdout), "", "no mark");
    write(&scratch.path, "missed-session-start", "");
    let context = body(&run())["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(context.contains("tmp/claude-aaaaaaaa-"), "{context:?}");
    assert!(!mark.exists(), "the mark stayed");
    assert_eq!(text(&run().stdout), "", "said a second time");
}

/// `session-start-remote` could not start in a new cloud container: `[node] install` is run here, and one line names it
/// when it did not complete. Failing examples: without the mark it is not run, and a command that completes says nothing.
#[test]
fn start_tools_runs_the_node_install_a_missed_session_start_remote_would_have_run() {
    for (label, install, said) in [
        ("completes", "echo ran >> ran.log", None),
        ("fails", "echo ran >> ran.log; exit 3", Some("3")),
    ] {
        let scratch = Scratch::new(&format!("start-tools-remote-{label}"));
        let settings = format!("[node]\ninstall = \"{install}\"\n");
        let root = git_tree(
            &scratch,
            &[
                ("package.json", "{}\n"),
                (".config/agent-harness.toml", settings.as_str()),
            ],
        );
        let env = vec![(
            "AGENTS_HARNESS_MISSED",
            scratch.path.join("missed-").display().to_string(),
        )];
        let runs = || fs::read_to_string(root.join("ran.log")).map_or(0, |log| log.lines().count());
        start_tools(&root, &env);
        assert_eq!(runs(), 0, "{label}: run without the mark");
        write(&scratch.path, "missed-session-start-remote", "");
        let done = start_tools(&root, &env);
        assert_eq!(runs(), 1, "{label}: {}", text(&done.stdout));
        match said {
            None => assert_eq!(text(&done.stdout), "", "{label}"),
            Some(code) => {
                let line = message(&done);
                assert!(line.contains(code) && line.contains(install), "{label}: {line:?}");
            }
        }
    }
}

fn cloud(env: &mut Vec<(&'static str, String)>, on: bool) {
    if on {
        env.push(("CLAUDE_CODE_REMOTE", "true".to_string()));
    }
}

/// A cloud session gets the line of a `[node] install` that did not complete in the context too, and an install that
/// completed adds nothing. Failing example for the context: outside a cloud session the output has the line for the
/// person and nothing else, as before.
#[test]
fn start_tools_tells_the_agent_of_a_cloud_session_only_of_the_node_install_that_did_not_complete() {
    for (label, on, install, failed) in [
        ("cloud-fails", true, "exit 3", true),
        ("cloud-completes", true, "true", false),
        ("local-fails", false, "exit 3", true),
    ] {
        let scratch = Scratch::new(&format!("start-tools-agent-{label}"));
        let settings = format!("[node]\ninstall = \"{install}\"\n");
        let root = git_tree(
            &scratch,
            &[
                ("package.json", "{}\n"),
                (".config/agent-harness.toml", settings.as_str()),
            ],
        );
        let mut env = vec![(
            "AGENTS_HARNESS_MISSED",
            scratch.path.join("missed-").display().to_string(),
        )];
        cloud(&mut env, on);
        write(&scratch.path, "missed-session-start-remote", "");
        let done = start_tools(&root, &env);
        if !failed {
            assert_eq!(text(&done.stdout), "", "{label}");
            continue;
        }
        let line = message(&done);
        assert!(line.contains("手動で実行する: exit 3"), "{label}: {line:?}");
        if on {
            assert_eq!(context(&done), line, "{label}");
        } else {
            assert_eq!(body(&done), json!({"systemMessage": line}), "{label}");
        }
    }
}

/// The same for a linter tool: in a cloud session the failure is in the context, and an installation that worked is not.
#[test]
fn start_tools_tells_the_agent_of_a_cloud_session_only_of_the_tools_that_were_not_installed() {
    for (label, on, works) in [
        ("cloud-fails", true, false),
        ("cloud-installs", true, true),
        ("local-fails", false, false),
    ] {
        let scratch = Scratch::new(&format!("start-tools-agent-linter-{label}"));
        let root = git_tree(&scratch, &[("a.sh", "echo\n"), (".config/agent-harness.toml", "")]);
        let bin = root.join(".tools");
        let install = if works {
            "exit 0"
        } else {
            "echo 'mise ERROR 403' >&2; exit 1"
        };
        fake_bin(
            &bin,
            "mise",
            &format!("case \"$1\" in\nwhich) exit 1;;\nls) echo '{{}}';;\ninstall) {install};;\nesac"),
        );
        let mut env = vec![("PATH", format!("{}:{}", bin.display(), bare_path(&root)))];
        cloud(&mut env, on);
        let done = start_tools(&root, &env);
        let line = message(&done);
        match (on, works) {
            (_, true) => {
                assert!(line.contains("インストールした: shellcheck"), "{label}: {line:?}");
                assert_eq!(body(&done), json!({"systemMessage": line}), "{label}");
            }
            (true, false) => {
                assert!(line.contains("mise ERROR 403"), "{label}: {line:?}");
                assert_eq!(context(&done), line, "{label}");
            }
            (false, false) => {
                assert!(line.contains("mise ERROR 403"), "{label}: {line:?}");
                assert_eq!(body(&done), json!({"systemMessage": line}), "{label}");
            }
        }
    }
}

/// The same for the dictionary of the document search.
#[test]
fn start_tools_tells_the_agent_of_a_cloud_session_only_of_a_dictionary_that_was_not_installed() {
    for (label, on, works) in [
        ("cloud-fails", true, false),
        ("cloud-installs", true, true),
        ("local-fails", false, false),
    ] {
        let scratch = Scratch::new(&format!("start-dictionary-agent-{label}"));
        let root = git_tree(&scratch, &[("a.txt", "x\n")]);
        let mut env = dictionary_mise(&root, works);
        cloud(&mut env, on);
        write(
            &root,
            ".config/agent-harness.toml",
            "[docs]\nsearch_tokenizer = \"sudachi\"\n",
        );
        let payload = json!({"cwd": root.display().to_string()});
        let done = run_hook(&root, "session-start-tools", &payload, &env);
        let want = if on && !works { message(&done) } else { String::new() };
        assert!(!message(&done).is_empty(), "{label}");
        assert_eq!(context(&done), want, "{label}");
    }
}
