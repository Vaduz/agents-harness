//! Decision table: a reader that reads a host's records reads the home that `host_homes` answers, which `CLAUDE_CONFIG_DIR` can move. Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The executable is started with an emptied environment: `HOME` is the scratch directory and only the variables of a row are added, so nothing of the machine's own homes is read whatever the shell that runs the tests
//! has set. The readers that cannot be reached from a command line without a tmux server are covered by the tests next to them (`workers open`, `restart`, the waiter, the quota file, the settings of `workers set`).

mod common;

use std::path::Path;
use std::process::{Command, Stdio};

use common::live_claude::{Sleeper, spawn_retrying, start_ticks};
use common::{Scratch, bin, text, write};

/// `harness sessions --json` with `vars` added to an environment that holds only `HOME`, and the row of `pid` in it.
fn session_row(scratch: &Scratch, pid: u32, vars: &[(&str, &Path)]) -> serde_json::Value {
    let done = Command::new(bin())
        .args(["sessions", "--json"])
        .current_dir(&scratch.path)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &scratch.path)
        .env("TMUX_TMPDIR", &scratch.path)
        .envs(vars.iter().copied())
        .output()
        .expect("sessions");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let all: serde_json::Value = serde_json::from_str(&text(&done.stdout)).expect("JSON");
    all["sessions"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["pid"] == pid))
        .cloned()
        .unwrap_or_else(|| panic!("no row for pid {pid}: {all}"))
}

#[test]
fn harness_sessions_reads_the_claude_home_that_claude_config_dir_names() {
    // A live process that stands for Claude, recorded in `<scratch>/cfg/sessions/<pid>.json`; `<HOME>/.claude/sessions/<pid>.json` holds a record of another conversation. Passing example: with the variable
    // the row has the replaced record's session and status. Failing example (before the one rule): the `.claude` under `HOME` was read. Unset or empty, `HOME/.claude` is read.
    let scratch = Scratch::new("host-homes-sessions");
    let bin_dir = scratch.path.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let fake = common::fake_bin(&bin_dir, "claude", "while :; do sleep 1; done");
    let live = Sleeper(spawn_retrying(&fake));
    let pid = live.0.id();
    let ticks = start_ticks(pid);
    let record = |session: &str, status: &str| {
        format!(
            r#"{{"pid": {pid}, "sessionId": "{session}", "status": "{status}", "procStart": "{ticks}", "cwd": "/w/x"}}"#
        )
    };
    write(
        &scratch.path,
        &format!("cfg/sessions/{pid}.json"),
        &record("replaced-0000", "idle"),
    );
    write(
        &scratch.path,
        &format!(".claude/sessions/{pid}.json"),
        &record("default-0000", "busy"),
    );
    let cfg = scratch.path.join("cfg");

    let replaced = session_row(&scratch, pid, &[("CLAUDE_CONFIG_DIR", &cfg)]);
    assert_eq!(
        (replaced["sessionId"].as_str(), replaced["status"].as_str()),
        (Some("replaced-0000"), Some("idle")),
        "{replaced}"
    );
    for vars in [vec![], vec![("CLAUDE_CONFIG_DIR", Path::new(""))]] {
        let default = session_row(&scratch, pid, &vars);
        assert_eq!(
            (default["sessionId"].as_str(), default["status"].as_str()),
            (Some("default-0000"), Some("busy")),
            "{default}"
        );
    }
}

/// The 1-based lines of the starts of a child in `source` (from `Command::new(` to the call that runs it, or the end of the function) that set `HOME` but neither empty the environment nor
/// remove both variables that move a host home.
fn homes_left_open(source: &str) -> Vec<usize> {
    let ends = [".output()", ".spawn()", ".status()", "\n}\n", "\n    }\n"];
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = source[from..].find("Command::new(") {
        let start = from + at;
        let after = start + "Command::new(".len();
        let end = ends
            .iter()
            .filter_map(|end| source[after..].find(end))
            .min()
            .map_or(source.len(), |n| after + n);
        let chain = &source[start..end];
        let removed = chain.contains("CLAUDE_CONFIG_DIR") && chain.contains("CODEX_HOME");
        if chain.contains("\"HOME\"") && !chain.contains(&format!(".env_{}()", "clear")) && !removed {
            found.push(source[..start].matches('\n').count() + 1);
        }
        from = after;
    }
    found
}

#[test]
fn a_child_that_gets_its_own_home_must_not_inherit_the_variables_that_move_a_host_home() {
    let open = "let d = Command::new(x)\n    .env(\"HOME\", &h)\n    .output();\n";
    assert_eq!(
        homes_left_open(open),
        [1],
        "a launch that replaces only HOME is stopped (the variables are inherited and the home of the host is read)"
    );
    let one_removed =
        "let d = Command::new(x)\n    .env(\"HOME\", &h)\n    .env_remove(\"CODEX_HOME\")\n    .output();\n";
    assert_eq!(
        homes_left_open(one_removed),
        [1],
        "a launch that removes only one of them is stopped"
    );
    let both = "let d = Command::new(x)\n    .env(\"HOME\", &h)\n    .env_remove(\"CLAUDE_CONFIG_DIR\")\n    .env_remove(\"CODEX_HOME\")\n    .output();\n";
    assert!(
        homes_left_open(both).is_empty(),
        "a launch that removes both is allowed"
    );
    let cleared = format!(
        "let d = Command::new(x)\n    .env_{}()\n    .env(\"HOME\", &h)\n    .output();\n",
        "clear"
    );
    assert!(
        homes_left_open(&cleared).is_empty(),
        "a launch that clears the environment is allowed"
    );
    let no_home = "let d = Command::new(x).arg(\"a\").output();\n";
    assert!(
        homes_left_open(no_home).is_empty(),
        "a launch that does not set HOME is not checked"
    );
}

#[test]
fn the_children_the_tests_start_with_their_own_home_do_not_inherit_the_variables_that_move_a_host_home() {
    let mut stopped = Vec::new();
    let mut dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("cannot read tests/").flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let source = std::fs::read_to_string(&path).expect("cannot read a file in tests/");
                stopped.extend(
                    homes_left_open(&source)
                        .into_iter()
                        .map(|line| format!("{}:{line}", path.display())),
                );
            }
        }
    }
    assert!(
        stopped.is_empty(),
        "a child that replaces HOME inherits CLAUDE_CONFIG_DIR and CODEX_HOME: {stopped:?}"
    );
}
