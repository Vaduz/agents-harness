//! `message-wait` in a non-interactive run, with the real reading of the process above it: a script named `claude` starts the hook with the arguments of a `claude -p`, its output in a pipe
//! (→ docs/decisions/message.md#claude-の非対話の実行では待つ-hook-は保留を-1-回だけ探して終わる). The decision itself has its table in `message::core::noninteractive`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Output, Stdio};

use crate::agent_world::{Kind, World};
use crate::common;

const SID: &str = "c1c1c1c1-aaaa-bbbb";

/// Runs the script with `args` as claude's, and the hook under it. Returns the hook's exit code, its output and how long it took.
fn hook(world: &World, script: &Path, args: &[&str], event: &str) -> (Output, std::time::Duration) {
    let start = std::time::Instant::now();
    let mut child = world
        .program(
            script,
            &[
                ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
                ("CLAUDE_CODE_SESSION_ATTENDED", "0"),
            ],
        )
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let payload = format!(r#"{{"session_id": "{SID}", "hook_event_name": "{event}"}}"#);
    child.stdin.take().unwrap().write_all(payload.as_bytes()).unwrap();
    (child.wait_with_output().unwrap(), start.elapsed())
}

#[test]
fn a_print_run_takes_one_look_and_a_stream_json_run_waits() {
    let Some(mut world) = World::new("msg-print") else {
        return;
    };
    let claude = world.agent(Kind::Claude, "t", SID, Some("worker"), &world.clone_dir("w1"));
    let codex = world.agent(
        Kind::Codex,
        "t",
        "019a1b2c-cccc-dddd",
        Some("worker"),
        &world.clone_dir("w2"),
    );
    // The last line keeps the shell from replacing itself with the hook, so the hook's parent stays a process named claude.
    let script_with = |dir: &str, limit: u32| {
        let script = world.scratch.path.join(dir).join("claude");
        common::write_exec(
            &script,
            &format!("#!/bin/bash\n\"$HARNESS\" hook message-wait limit={limit} step=100\nexit $?\n"),
        );
        script
    };
    // A run that must not wait has a limit far past the bound it is checked against, so that a slow start of the hook fails nothing and a wait for the limit still does. The run that must wait has a short one.
    let script = script_with("print", 600);
    let waiting = script_with("waiting", 3);
    let print = ["-p", "hi"];
    let waits = std::time::Duration::from_secs(3);
    // Passing: nothing pending, so the run ends without waiting. Failing: the same hook for a stream-json input waits until its limit.
    let (out, took) = hook(&world, &script, &print, "Stop");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(took < common::EVENT_LIMIT, "{took:?}");
    let (out, took) = hook(&world, &waiting, &["-p", "--input-format", "stream-json"], "Stop");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(took >= waits, "{took:?}");
    // A message that arrived during the run is found by the one look, and wakes the run once.
    claude.show(Some("busy"));
    assert!(world.wait_status(&claude.ident(), "busy"));
    let body = codex.dir.join("body.txt");
    fs::write(&body, "先に着いた").unwrap();
    let (code, sent) = codex.run(&format!(
        "message send --to {} --body-file {}",
        claude.ident(),
        body.display()
    ));
    assert_eq!(code, 0, "{sent}");
    // After a failed turn nothing is taken, and nothing is scheduled.
    let (out, took) = hook(&world, &script, &print, "StopFailure");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(took < common::EVENT_LIMIT, "{took:?}");
    assert_eq!(world.messages()[0]["state"], "pending");
    let (out, took) = hook(&world, &script, &print, "Stop");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(took < common::EVENT_LIMIT, "{took:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("codex-019a1b2c-cccc-dddd"),
        "{out:?}"
    );
    let (out, _) = hook(&world, &script, &print, "Stop");
    assert_eq!(out.status.code(), Some(0), "a message wakes once: {out:?}");
}
