//! Decision table for `harness restart` (the refusal conditions, the actual behavior in the same pane, the Codex pane, a Worker's pane restarted by the Organizer, `--closed`, `--from-config`, and the cleanup when the table ends midway).
//! The tools it shares with the table of `harness tmp-clean` are in `support`.

use super::support::{
    ALL_TMP, Fleet, ORGANIZER, Pair, Row, Server, Starts, alive, answers, ask, closed, here, log_rows, make_tmp,
    named_tree, role_line, starts, tmp_names, tree, wait_for, wait_started, write_task_log,
};
use crate::common;
use crate::common::picker::PICKER_UI;
use crate::common::watchdog::{self, Mocks, watch};
use crate::common::{Scratch, bin, repo_root, text};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Number of seconds restart delays before it restarts.
const DELAY: u64 = 2;

/// Waits for the second start in the log (the restart), and returns the log and the starts. Fails if the restart did not happen or the restarted one is not the `worker`.
fn wait_for_restart(here: &Path) -> (Vec<Row>, Starts) {
    let rows = wait_for(here, "start", 2);
    let started = starts(&rows);
    assert!(started.len() >= 2, "does not restart: {rows:?}");
    assert_eq!(started[1].1, "worker");
    (rows, started)
}

/// Types the start line of a codex worker into `pane`, after seeing that the pane's shell resolves `codex` to the mock. That keeps it from the real codex (the real `codex update` goes out to the network and rewrites the user's codex).
fn start_codex(server: &Server, pane: &str) {
    assert!(
        server.resolves_to_mock(pane, "codex"),
        "the pane shell does not resolve codex to the mock"
    );
    server.send(
        pane,
        "codex update && AGENT_ROLE=worker CODEX_THREAD_ID=u-1 codex -s read-only -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\"",
    );
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(std::string::ToString::to_string).collect()
}

// --- Refusal conditions --------------------------------------------------------------------------------------------

/// Launches restart on this repository's clone with only the given environment (always call it with `--check`).
fn run_checked(args: &[&str], env: &[(&str, &str)]) -> Output {
    assert!(
        args.contains(&"--check") || args.contains(&"--status"),
        "a way of launching without --check: {args:?}"
    );
    let mut command = Command::new(bin());
    command
        .arg("restart")
        .args(args)
        .current_dir(repo_root())
        .stdin(Stdio::null())
        .env(common::LANG_ENV, common::LANG_JA)
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .env_remove("AGENT_ROLE")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_THREAD_ID");
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("restart")
}

#[test]
fn refuses_without_acting() {
    type Case = (
        &'static str,
        Vec<(&'static str, &'static str)>,
        &'static [&'static str],
        i32,
    );

    // (description, environment, arguments, expected exit code). TMUX points at a nonexistent path (it does not reach
    // this pane's tmux).
    let good: &[(&str, &str)] = &[
        ("TMUX", "/nonexistent,1,0"),
        ("TMUX_PANE", "%0"),
        ("AGENT_ROLE", "worker"),
    ];
    let with = |extra: &[(&'static str, &'static str)]| -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&str, &str)> = good
            .iter()
            .filter(|(key, _)| !extra.iter().any(|(other, _)| other == key))
            .copied()
            .collect();
        out.extend_from_slice(extra);
        out
    };
    let rows: Vec<Case> = vec![
        (
            "outside a tmux pane",
            vec![("AGENT_ROLE", "worker")],
            &["--new", "--check"],
            1,
        ),
        ("no role", with(&[("AGENT_ROLE", "")]), &["--new", "--check"], 1),
        (
            "unknown role",
            with(&[("AGENT_ROLE", "reviewer")]),
            &["--new", "--check"],
            1,
        ),
        (
            "no id of a conversation to continue",
            with(&[]),
            &["--resume", "--check"],
            1,
        ),
        ("extra argument", with(&[]), &["--new", "--check", "--model", "x"], 2),
        ("neither --new nor --resume", with(&[]), &["--check"], 2),
        ("--status and --role", with(&[]), &["--status", "--role", "worker"], 2),
        ("--role without a value", with(&[]), &["--new", "--check", "--role"], 2),
        (
            "unknown value of --role",
            with(&[]),
            &["--role", "reviewer", "--new", "--check"],
            2,
        ),
        (
            "--role and AGENT_ROLE conflict",
            with(&[]),
            &["--role", "organizer", "--new", "--check"],
            1,
        ),
        // --closed targets a Worker's pane. Not targeting one is a malformed invocation.
        (
            "--closed without pointing at a target",
            with(&[]),
            &["--closed", "--check"],
            2,
        ),
        (
            "--closed and --new",
            with(&[]),
            &["--worker", "2", "--closed", "--new", "--check"],
            2,
        ),
    ];
    for (label, env, args, want) in rows {
        let done = run_checked(args, &env);
        assert_eq!(
            done.status.code(),
            Some(want),
            "{label}: {}{}",
            text(&done.stdout),
            text(&done.stderr)
        );
        if want == 1 {
            assert!(
                text(&done.stderr).starts_with("restart: "),
                "{label}: {}",
                text(&done.stderr)
            );
        }
    }
    // Passing example: if an ancestor agent (the session that launched this decision table) is found and has a
    // conversation id, --check exits 0 and says it does nothing. The shape of the ancestors varies with where this
    // table runs (CI with no agent, a codex pane, a clone with uncommitted changes in its settings), so when the exit
    // is not 0, only check that it prints the reason for refusing and exits 1.
    let done = run_checked(&["--new", "--check"], &with(&[]));
    let out = text(&done.stdout);
    if done.status.code() == Some(0) {
        assert!(out.ends_with("\n--check なので何もしていない。\n"), "{out}");
        assert!(out.contains("tmux: tmux run-shell -b -d 2 -C -t %0 "), "{out}");
    } else {
        assert_eq!(done.status.code(), Some(1), "{out}");
        assert!(text(&done.stderr).starts_with("restart: "), "{}", text(&done.stderr));
    }
}

/// In a derived repository, `restart` stops when the executable that is running differs in version from the pinned one, and shows the form that launches the pinned
/// version (→ docs/decisions/restart.md#固定したバージョンと違う-harness-の-restart-は止めて-bootstrap-の形を案内する). Every launch passes `--check`.
#[test]
fn stops_when_the_harness_is_not_the_pinned_version() {
    const SHOWN: &str = "固定したバージョンで実行し直す: .agents/harness/bin/bootstrap restart --resume --check";
    let args = ["restart", "--resume", "--check"];
    // Failing example: the pinned location holds another version (a pane whose PATH points at an older harness).
    let Some(other) = common::ClosedMise::new("restart-pinned-other") else {
        return;
    };
    let tree = common::DerivedTree::build(&other, "v9.9.0");
    other.fake_install("v9.9.0", "agents-harness 9.9.0");
    let done = tree.run(None, &args);
    let err = text(&done.stderr);
    assert_eq!(done.status.code(), Some(1), "{}{err}", text(&done.stdout));
    assert!(err.starts_with("restart: "), "{err}");
    assert!(err.contains(SHOWN), "{err}");
    assert!(err.contains("v9.9.0"), "{err}");
    // Passing example: the pinned location holds the same version as the one that runs (it is not stopped for this
    // reason; with no tmux pane it stops for a different one).
    let Some(same) = common::ClosedMise::new("restart-pinned-same") else {
        return;
    };
    let tree = common::DerivedTree::build(&same, "v9.9.0");
    let placed = same.install("v9.9.0");
    for exe in [None, Some(placed.as_path())] {
        let done = tree.run(exe, &args);
        let err = text(&done.stderr);
        assert!(!err.contains(SHOWN), "{exe:?}: {err}");
        assert!(err.starts_with("restart: "), "{exe:?}: {err}");
    }
}

/// Launches restart in a shape where walking up the parents finds no agent (the parent sh ends first, and restart
/// becomes a child of init or a subreaper). The third value is whether an agent is above it all the same (a subreaper
/// that is a descendant of the agent), read from `/proc` by a shell that has the same parents as restart, so that the
/// decision does not depend on what restart says.
fn run_orphaned(scratch: &Scratch, args: &str, env: &[(&str, &str)]) -> (i32, String, bool) {
    let out = scratch.path.join("orphan-out");
    let code = scratch.path.join("orphan-code");
    let above = scratch.path.join("orphan-above");
    // One line per process from the shell upwards: its name, then the first word of its argv.
    let walk = "p=$$; while [ \"$p\" -gt 1 ]; do printf \"%s %s\\n\" \"$(cat /proc/$p/comm)\" \
                \"$(tr \"\\000\" \"\\n\" < /proc/$p/cmdline | head -n 1)\"; \
                p=$(sed -n \"s/^PPid:[[:space:]]*//p\" /proc/$p/status); done";
    let _ = fs::remove_file(&code);
    // Launch it after the outer sh ends (and is reaped by this decision table). If launched earlier, walking up the
    // parents would find the outer sh and the ancestor of this table (the real agent).
    let script = format!(
        "outer=$$; ( while kill -0 \"$outer\" 2>/dev/null; do sleep 0.05; done; sh -c '{walk}' > '{}'; \
         \"$HARNESS\" restart {args} > '{}' 2>&1; echo $? > '{}' ) &",
        above.display(),
        out.display(),
        code.display()
    );
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", &script])
        .current_dir(repo_root())
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &scratch.path)
        .env("HARNESS", bin());
    for (key, value) in env {
        command.env(key, value);
    }
    assert!(command.status().unwrap().success());
    let deadline = Instant::now() + common::EVENT_LIMIT;
    while Instant::now() < deadline {
        if let Ok(found) = fs::read_to_string(&code)
            && let Ok(found) = found.trim().parse()
        {
            let agent = fs::read_to_string(&above).unwrap().lines().any(|line| {
                line.split(' ')
                    .take(2)
                    .any(|word| matches!(word.rsplit('/').next(), Some("claude" | "codex")))
            });
            return (found, fs::read_to_string(&out).unwrap_or_default(), agent);
        }
        sleep(Duration::from_millis(50));
    }
    panic!("the restart without a parent does not finish");
}

#[test]
fn sandbox_hint_only_with_codex_thread() {
    // The marker of a Codex sandbox (the conversation id variable exists but walking up the parents finds nothing). The
    // reason is added only in that case.
    // Without `/proc`, restart refuses before it looks for the agent.
    let proc = Path::new("/proc/self/cmdline").is_file();
    if !common::not_run::have(&[("/proc", proc)], "the sandbox marker pair") {
        return;
    }
    let scratch = Scratch::new("restart-orphan");
    let pane: &[(&str, &str)] = &[
        ("TMUX", "/nonexistent,1,0"),
        ("TMUX_PANE", "%0"),
        ("AGENT_ROLE", "worker"),
    ];
    let mut with_thread = pane.to_vec();
    with_thread.push(("CODEX_THREAD_ID", "u-1"));
    let (code, out, agent) = run_orphaned(&scratch, "--new --check", pane);
    let (thread_code, thread_out, thread_agent) = run_orphaned(&scratch, "--new --check", &with_thread);
    if agent || thread_agent {
        common::not_run::case(
            "the process cannot be made parentless: an agent is above it",
            "the sandbox marker pair",
        );
        return;
    }
    // Both stop for finding no agent, which is the place that adds the reason. A change of that message fails here.
    for out in [&out, &thread_out] {
        assert!(out.contains("親プロセスをたどっても claude も codex が無い"), "{out}");
    }
    assert_eq!(code, 1, "{out}");
    assert!(
        !out.contains("sandbox の外で実行する"),
        "added the sandbox reason although there is no Codex conversation id: {out}"
    );
    assert_eq!(thread_code, 1, "{thread_out}");
    assert!(
        thread_out.contains("sandbox の外で実行する"),
        "does not add the sandbox reason although there is a Codex conversation id: {thread_out}"
    );
}

// --- Actual behavior (same pane) -----------------------------------------------------------------------------------

/// The additionalContext of the SessionStart hook's answer (JSON). Empty if it cannot be read.
fn hook_context(out: &str) -> String {
    serde_json::from_str::<serde_json::Value>(out)
        .ok()
        .and_then(|value| {
            value["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .map(str::to_string)
        })
        .unwrap_or_default()
}

/// Opens a pane in `server` and starts the mock claude in it with a line in the same shape as the launcher's layout. Returns the clone's root, the directory the mock writes its
/// log in, the pane, and the pid of the first start.
fn start_claude_pane(server: &Server) -> (PathBuf, PathBuf, String, i64) {
    // Put `#` in the directory path. This checks that neither the launch line nor the record breaks under run-shell's
    // format expansion.
    let root = server.path().join("tree#1");
    tree(&root, &[("worker", "役割プロンプト v1\n")], "");
    let here = root.join(".git/mock");
    let pane = server.pane("w", &root, "");
    assert!(
        server.resolves_to_mock(&pane, "claude"),
        "the pane shell does not resolve claude to the mock"
    );
    // A line in the same shape as the launcher's layout. Put whitespace and `#` in the flag value, to check also that
    // tmux's expansion does not apply.
    server.send(
        &pane,
        "AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=s-1 claude --model 'a b#S' --remote-control --append-system-prompt \"$(cat .agents/harness/prompts/worker.md)\"",
    );
    let rows = wait_for(&here, "start", 1);
    let first_pid = starts(&rows).first().expect("the mock claude does not start").0;
    (root, here, pane, first_pid)
}

#[test]
fn restarts_claude_in_the_same_pane() {
    let Some(server) = Server::new("restart-pane") else {
        return;
    };
    // The --check flow waits longer than the delay to see that nothing restarts, and it does not depend on the flows after it. So it runs at the same time as them, in a pane of its own
    // server (own directory and own socket), and the restart flows run in the pane of `server`.
    std::thread::scope(|scope| {
        let check = crate::common::parallel::spawn_named(scope, || {
            let Some(checked) = Server::new("restart-pane-check") else {
                return;
            };
            let (_, here, pane, first_pid) = start_claude_pane(&checked);
            check_flag_does_not_restart(&checked, &pane, &here, first_pid);
        });
        let (root, here, pane, first_pid) = start_claude_pane(&server);
        resume_restarts_in_the_same_pane(&server, &pane, &root, &here, first_pid);
        status_and_hook_tell_the_restart(&server, &here);
        new_restart_does_not_continue(&server, &pane, &root, &here);
        if let Err(panic) = check.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// A pane whose start command launches the agent (the form measured in a pane of a downstream repository: a shell that runs `claude` and then `exec`s a shell) is not restarted from its own agent, with `--check` or
/// without it, and the agent keeps running: a command-less `respawn-pane` would run that command again with no `AGENT_ROLE` and the launch line would be typed into the new agent's input box. The passing
/// example is `restarts_claude_in_the_same_pane`, a pane whose start command is none and whose line is typed into the shell
/// (→ docs/decisions/restart.md#起動コマンドにエージェントを起動する行を持つペインは再起動しない).
#[test]
fn a_pane_started_with_the_agents_line_is_not_restarted_from_its_own_agent() {
    let Some(server) = Server::new("restart-start-command-own") else {
        return;
    };
    let root = server.path().join("tree#1");
    tree(&root, &[("worker", "役割プロンプト v1\n")], "");
    let here = root.join(".git/mock");
    let start = "sh -c 'AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=s-1 claude --model m; exec sh'";
    let pane = server.pane_started_with("w", &root, start);
    let first_pid = starts(&wait_for(&here, "start", 1))
        .first()
        .expect("the mock claude does not start")
        .0;
    for args in ["--resume --check", "--resume"] {
        let (code, out) = ask(&here, args, "restart");
        assert_eq!(code, 1, "{args}: {out}");
        assert!(
            out.contains(&pane) && out.contains("起動コマンド") && out.contains("claude --model m"),
            "{args}: {out}"
        );
    }
    sleep(Duration::from_secs(DELAY + 2));
    assert_eq!(starts(&log_rows(&here)).len(), 1, "restarted");
    assert!(alive(first_pid));
    assert!(server.record(&pane).is_none(), "wrote a record to the pane");
}

/// The same pane is not restarted by an Organizer either (`--pane`), and the Worker keeps running. The passing example is `restart_resumes_the_worker_pane_with_its_conversation`.
#[test]
fn a_pane_started_with_the_agents_line_is_not_restarted_by_an_organizer() {
    let Some(fleet) = Fleet::new("restart-start-command-other", "tree#1", LAUNCH, true) else {
        return;
    };
    let worker = fleet.clone_of("tree#12");
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let start = "sh -c 'AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=w-1 claude --model m; exec sh'";
    let pane = fleet.server.pane_started_with("w", &worker, start);
    wait_started(&here(&worker));
    let first_pid = starts(&log_rows(&here(&worker)))[0].0;
    for args in ["--resume --check", "--resume"] {
        let (code, out) = fleet.ask_org(&format!("--pane {pane} {args}"));
        assert_eq!(code, 1, "{args}: {out}");
        assert!(
            out.contains(&pane) && out.contains("起動コマンド") && out.contains("claude --model m"),
            "{args}: {out}"
        );
    }
    sleep(Duration::from_secs(5));
    assert_eq!(starts(&log_rows(&here(&worker))).len(), 1, "the Worker restarted");
    assert!(alive(first_pid));
    assert!(fleet.server.record(&pane).is_none(), "wrote a record to the pane");
}

/// `restart` stops when `TMUX` reaches a server other than the one that started the session (the same pane id is another server's pane), and when the agent is not in the pane `TMUX_PANE` names. The
/// passing example is the same pane with `TMUX` as the server sets it. Every launch passes `--check`, and the environment is changed by the `env` file the mock sources for restart only
/// (→ docs/decisions/restart.md#restart-は-tmux-のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する).
#[test]
fn check_refuses_a_pane_the_agent_is_not_in() {
    let Some(own) = Server::new("restart-own") else {
        return;
    };
    let Some(other) = Server::new("restart-other") else {
        return;
    };
    let (_, here, pane, _) = start_claude_pane(&own);
    // The other server has a pane with the same id as the agent's pane.
    let lookalike = other.pane("w", other.path(), "");
    assert_eq!(lookalike, pane, "the panes do not get the same id");
    let server_pid = |server: &Server| {
        text(&server.tmux(&["display-message", "-p", "#{pid}"]).stdout)
            .trim()
            .to_string()
    };
    let (own_pid, other_pid) = (server_pid(&own), server_pid(&other));
    assert_ne!(own_pid, other_pid);
    // A pane of the same server with no agent in it.
    let empty = own.pane("empty", own.path(), "");
    let tmux_of = |server: &Server, pid: &str| format!("{},{pid},0", server.sock.display());
    // (TMUX, TMUX_PANE, stops, a text the reason has)
    let rows = [
        (
            tmux_of(&other, &own_pid),
            pane.clone(),
            true,
            format!("pid {other_pid}"),
        ),
        (tmux_of(&own, &own_pid), empty, true, "ペイン".to_string()),
        (
            tmux_of(&own, &own_pid),
            pane.clone(),
            false,
            "--check なので何もしていない。".to_string(),
        ),
    ];
    for (tmux, tmux_pane, stops, has) in rows {
        fs::write(
            here.join("env"),
            format!("TMUX='{tmux}'\nTMUX_PANE='{tmux_pane}'\nexport TMUX TMUX_PANE\n"),
        )
        .unwrap();
        let (code, out) = ask(&here, "--resume --check", "restart");
        assert_eq!(code, i32::from(stops), "{tmux} {tmux_pane}: {out}");
        assert!(out.contains(&has), "{tmux} {tmux_pane}: {out}");
        if stops {
            assert!(out.starts_with("restart: "), "{out}");
            assert!(!out.contains("tmux: tmux run-shell"), "printed a plan: {out}");
        }
    }
    // `--status` reads the pane's record from the same pane, so it stops in the same way.
    for (tmux, stops) in [(tmux_of(&other, &own_pid), true), (tmux_of(&own, &own_pid), false)] {
        fs::write(
            here.join("env"),
            format!("TMUX='{tmux}'\nTMUX_PANE='{pane}'\nexport TMUX TMUX_PANE\n"),
        )
        .unwrap();
        let (_, out) = ask(&here, "--status", "restart");
        assert_eq!(
            out.contains(&format!("pid {other_pid}")),
            stops,
            "--status {tmux}: {out}"
        );
    }
    assert!(alive(starts(&log_rows(&here))[0].0), "--check ended the agent");
}

/// Before restart, the SessionStart hook is silent; with --check nothing is restarted and no record is written.
fn check_flag_does_not_restart(server: &Server, pane: &str, here: &Path, first_pid: i64) {
    // Before restart, the SessionStart hook does not announce a restart (there is no record).
    let (code, out) = ask(here, "hook", "hook");
    assert_eq!(code, 0, "{out}");
    assert!(!hook_context(&out).contains("harness restart"), "{out}");
    // With --check it does not restart and writes no record.
    let (code, out) = ask(here, "--resume --check", "restart");
    assert_eq!(code, 0, "{out}");
    assert!(out.ends_with("\n--check なので何もしていない。\n"), "{out}");
    sleep(Duration::from_secs(DELAY + 2));
    assert_eq!(starts(&log_rows(here)).len(), 1, "restarted with --check");
    assert!(alive(first_pid));
    assert!(server.record(pane).is_none(), "wrote a record to the pane with --check");
}

/// `--resume` restarts claude in the same pane with the role prompt read at restart time, ends the old process and
/// leaves the record on the pane.
fn resume_restarts_in_the_same_pane(server: &Server, pane: &str, root: &Path, here: &Path, first_pid: i64) {
    // Restart. The role prompt is changed after the tool returns and before the restart (during the delay). If the
    // shell reads it at restart time, it becomes the new one; if the tool read it and embedded it in the line, it stays
    // the old one.
    let (code, out) = ask(here, "--resume", "restart");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("2 秒後に、このペインの claude を終了させて"), "{out}");
    fs::write(root.join(".agents/harness/prompts/worker.md"), "役割プロンプト v2\n").unwrap();
    let (_, started) = wait_for_restart(here);
    assert_eq!(
        started[1].2,
        strings(&[
            "--model",
            "a b#S",
            "--remote-control",
            "--resume",
            "s-1",
            "--append-system-prompt",
            "役割プロンプト v2"
        ])
    );
    // The old process ends some milliseconds after the new one starts, so wait for it instead of looking once.
    let gone = Instant::now() + common::EVENT_LIMIT;
    while alive(first_pid) && Instant::now() < gone {
        sleep(Duration::from_millis(20));
    }
    assert!(
        !alive(first_pid),
        "the previous claude is still there after the restart"
    );
    let record = server
        .record(pane)
        .expect("the record of --resume is not attached to the pane");
    assert_eq!(record["mode"], "resume");
    assert_eq!(record["previous"], "s-1");
    assert_eq!(record["pid"], first_pid);
    assert_eq!(record["root"], root.display().to_string());
    assert_eq!(record["role"], "worker");
    assert_eq!(record["delay"], 2);
    assert!(
        record["requested_boot"].is_f64(),
        "the time since boot is not a float: {record}"
    );
}

/// The restarted side can tell that it was restarted by "harness restart", through --status and the SessionStart
/// hook; the pane stays one.
fn status_and_hook_tell_the_restart(server: &Server, here: &Path) {
    let (code, out) = ask(here, "--status", "restart");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.starts_with("このセッションは harness restart --resume で再起動された"),
        "{out}"
    );
    let (_, out) = ask(here, "hook", "hook");
    assert!(hook_context(&out).contains("harness restart --resume"), "{out}");
    let panes = text(&server.tmux(&["list-panes", "-a", "-F", "#{pane_id}"]).stdout);
    assert_eq!(
        panes.split_whitespace().count(),
        1,
        "there is no longer exactly one pane: {panes}"
    );
}

/// --new does not continue the conversation.
fn new_restart_does_not_continue(server: &Server, pane: &str, root: &Path, here: &Path) {
    let (code, out) = ask(here, "--new", "restart");
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(here, "start", 3));
    assert!(started.len() >= 3, "does not restart with --new");
    assert!(!started[2].2.contains(&"--resume".to_string()), "{:?}", started[2]);
    let record = server.record(pane).expect("the record of --new");
    assert_eq!(
        (record["mode"].as_str(), record["root"].as_str()),
        (Some("new"), Some(root.display().to_string().as_str()))
    );
}

// --- Actual behavior (Codex pane) -----------------------------------------------------------------------------

#[test]
fn restarts_codex_in_the_same_pane() {
    let Some(server) = Server::new("restart-codex") else {
        return;
    };
    let root = server.path().join("tree");
    tree(&root, &[("worker", "役割プロンプト v1\n")], "");
    let here = root.join(".git/mock");
    let pane = server.pane("c", &root, "");
    start_codex(&server, &pane);
    assert!(
        !starts(&wait_for(&here, "start", 1)).is_empty(),
        "the mock codex does not start"
    );
    // When typed from a codex outside the pane (the shape of a shared daemon), it stops without reusing that argv.
    //
    // `socket` is `<socket path>,<server pid>`, so TMUX is the value the server set (the server check passes and the reason of the codex check is seen).
    let outside = server.path().join("outside");
    let socket = text(
        &server
            .tmux(&["display-message", "-p", "-t", &pane, "#{socket_path},#{pid}"])
            .stdout,
    )
    .trim()
    .to_string();
    fs::create_dir_all(&outside).unwrap();
    common::write_whole(&outside.join("go"), "--new --check");
    let mut daemon: Child = Command::new(server.bindir.join("codex"))
        .current_dir(&root)
        .env_clear()
        .envs(crate::common::profile_env())
        .envs(server.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
        .env("MOCK_HERE", &outside)
        .env("TMUX", format!("{socket},0"))
        .env("TMUX_PANE", &pane)
        .env("AGENT_ROLE", "worker")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let refused = answers(&wait_for(&outside, "restart", 1), "restart");
    let _ = daemon.kill();
    let _ = daemon.wait();
    assert!(
        refused
            .first()
            .is_some_and(|(code, out)| *code == 1 && out.contains("このペイン")),
        "not refused when run from a codex outside the pane: {refused:?}"
    );
    // Restart. The role prompt is changed after the tool returns and before the restart.
    let (code, out) = ask(&here, "--resume", "restart");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("起動の行: codex update && sh -c ") && out.contains(" && AGENT_ROLE=worker codex"),
        "{out}"
    );
    fs::write(root.join(".agents/harness/prompts/worker.md"), "役割プロンプト v2\n").unwrap();
    let (rows, started) = wait_for_restart(&here);
    assert_eq!(
        started[1].2,
        strings(&[
            "-s",
            "read-only",
            "-c",
            "developer_instructions=役割プロンプト v2",
            "resume",
            "u-1"
        ])
    );
    // codex update is inserted immediately before the restart.
    let second = rows
        .iter()
        .position(|row| matches!(row, Row::Start { pid, .. } if *pid == started[1].0))
        .unwrap();
    assert!(
        matches!(rows[second - 1], Row::Update),
        "codex update is not inserted right before the restart: {rows:?}"
    );
    let record = server.record(&pane).expect("no record is attached to the Codex pane");
    assert_eq!(
        (record["mode"].as_str(), record["previous"].as_str()),
        (Some("resume"), Some("u-1"))
    );
}

/// A Codex restarted with `--new` is started with the first prompt as its last argument, and one restarted with `--resume` is not (Codex makes no rollout until its first turn, so `harness sessions` cannot list it
/// until then). Both are restarted in the same pane by a mock codex on a throwaway tmux server.
#[test]
fn a_new_codex_is_started_with_the_first_prompt_and_a_resumed_one_is_not() {
    let Some(server) = Server::new("restart-codex-prompt") else {
        return;
    };
    let root = server.path().join("tree");
    tree(&root, &[("worker", "役割プロンプト v1\n")], "");
    let here = root.join(".git/mock");
    let pane = server.pane("c", &root, "");
    start_codex(&server, &pane);
    assert!(
        !starts(&wait_for(&here, "start", 1)).is_empty(),
        "the mock codex does not start"
    );
    let prompt =
        "起動の確認です。ツールを使わず、何もせずに、次の指示を待ってください。返答は「待機」の 1 語にしてください。";
    // Passing example: the first start line the test typed by hand has no prompt, and `--resume` keeps the line without one.
    let (code, out) = ask(&here, "--resume", "restart");
    assert_eq!(code, 0, "{out}");
    let (_, started) = wait_for_restart(&here);
    assert!(
        !started[1].2.iter().any(|arg| arg == prompt),
        "--resume passed the first prompt: {started:?}"
    );
    // Failing example: `--new` has the prompt as the last argument, after the role prompt.
    let (code, out) = ask(&here, "--new", "restart");
    assert_eq!(code, 0, "{out}");
    let rows = wait_for(&here, "start", 3);
    let started = starts(&rows);
    assert!(started.len() >= 3, "does not restart with --new: {rows:?}");
    assert_eq!(
        started[2].2,
        strings(&[
            "-s",
            "read-only",
            "-c",
            "developer_instructions=役割プロンプト v1",
            prompt
        ])
    );
}

#[test]
fn restarts_codex_from_the_daemon_below_the_terminal() {
    let Some(server) = Server::new("restart-codex-daemon") else {
        return;
    };
    let root = server.path().join("tree");
    tree(&root, &[("worker", "役割プロンプト v1\n")], "");
    let here = root.join(".git/mock");
    let pane = server.pane("d", &root, "");
    start_codex(&server, &pane);
    let terminal = starts(&wait_for(&here, "start", 1));
    assert!(!terminal.is_empty(), "the mock codex does not start");
    // Passing example: a command run from the daemon (what a terminal that uses a daemon has above it) is read over to the terminal of the pane, so the pid and the argv are the terminal's.
    let before = answers(&log_rows(&here), "restart").len();
    common::write_whole(&here.join("go-daemon"), "--resume --check");
    let rows = wait_for(&here, "restart", before + 1);
    let (code, out) = answers(&rows, "restart")
        .get(before)
        .cloned()
        .unwrap_or((-1, "応答が無い".to_string()));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!("codex の pid {}", terminal[0].0))
            && out.contains("-s read-only")
            && out.contains(" && AGENT_ROLE=worker codex -s read-only -c developer_instructions=")
            && out.contains("resume u-1"),
        "restart run from the daemon is not redirected to the terminal: {out}"
    );
    // Failing example: a daemon outside the pane has no terminal below the pane's shell to be read over to, so it stops without using the daemon's pid or argv.
    let outside = server.path().join("outside-daemon");
    let socket = text(
        &server
            .tmux(&["display-message", "-p", "-t", &pane, "#{socket_path},#{pid}"])
            .stdout,
    )
    .trim()
    .to_string();
    fs::create_dir_all(&outside).unwrap();
    common::write_whole(&outside.join("go-daemon"), "--new --check");
    let mut daemon: Child = Command::new(server.bindir.join("codex"))
        .args(["app-server", "--listen", "unix://"])
        .current_dir(&root)
        .env_clear()
        .envs(crate::common::profile_env())
        .envs(server.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
        .env("MOCK_HERE", &outside)
        .env("MOCK_ROLLOUT", outside.join("rollout"))
        .env("TMUX", format!("{socket},0"))
        .env("TMUX_PANE", &pane)
        .env("AGENT_ROLE", "worker")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let refused = answers(&wait_for(&outside, "restart", 1), "restart");
    let _ = daemon.kill();
    let _ = daemon.wait();
    assert!(
        refused
            .first()
            .is_some_and(|(code, out)| *code == 1 && out.contains("共有の daemon") && !out.contains("起動の行")),
        "not refused when run from a daemon outside the pane: {refused:?}"
    );
}

// --- Actual behavior (the Organizer restarts a Worker's pane) -------------------------------------------
//
// Every scene below sets up only the clones and panes it needs, in its own throwaway tmux server, so that a failing
// scene is found by its name and does not hide the scenes after it.

/// The settings that build the flags of a hand-started pane. ${AGENT_REPO_NAME} becomes the name of the Organizer's
/// clone.
const LAUNCH: &str = "[launch]\norganizer_flags = \"--model o-model --name ${AGENT_REPO_NAME}-organizer\"\nworker_flags = \"--model w-model --name ${AGENT_REPO_NAME}-worker\"\n";

/// The settings that build the flags of a Worker only.
const WORKER_LAUNCH: &str = "[launch]\nworker_flags = \"--model w-model --name ${AGENT_REPO_NAME}-worker\"\n";

/// None if there is no tmux.
fn pair(label: &str) -> Option<Pair> {
    let fleet = Fleet::new(label, "tree#1", LAUNCH, true)?;
    let worker = fleet.clone_of("tree#12");
    let p_org = fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let p_w = fleet.agent(
        "w",
        &worker,
        &format!(
            "AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=w-1 claude --model 'a b#S'{}",
            role_line("worker")
        ),
    );
    Some(Pair {
        fleet,
        worker,
        p_org,
        p_w,
    })
}

/// The pane of a Worker that was started by hand (no AGENT_ROLE, and no flags to reuse), with the conversation id `id`.
fn hand_worker(fleet: &Fleet, name: &str, clone: &str, id: &str) -> (PathBuf, String) {
    let path = fleet.clone_of(clone);
    let pane = fleet.agent(name, &path, &format!("claude --resume {id}{}", role_line("worker")));
    (path, pane)
}

/// The pane of a Codex Worker (flags `-m gpt`) in the clone `clone`.
fn codex_worker(fleet: &Fleet, clone: &str) -> (PathBuf, String) {
    let path = fleet.clone_of(clone);
    let pane = fleet.agent(
        "codex",
        &path,
        "AGENT_ROLE=worker codex -m gpt -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\"",
    );
    (path, pane)
}

// --check writes nothing, and builds the launch line from the target's conversation id and the role prompt in the
// target's directory. --new on another pane discards the flags in argv, builds from [launch], and prints the discarded
// flags ⇔ --resume, and --new on its own pane, reuse argv.
#[test]
fn check_builds_the_launch_line_from_the_target() {
    let Some(pair) = pair("restart-check") else {
        return;
    };
    let (server, worker, p_w, p_org) = (&pair.server, &pair.worker, &pair.p_w, &pair.p_org);
    let ask_org = |args: &str| pair.ask_org(args);
    let (code, out) = ask_org(&format!("--pane {p_w} --resume --check"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("--resume w-1") && out.contains(&format!("対象のペイン: {p_w}")) && out.contains("'a b##S'"),
        "{out}"
    );
    assert!(
        server.record(p_w).is_none(),
        "--check wrote a record to the Worker pane"
    );
    let (code, out) = ask_org("--worker 2 --new --check");
    assert!(
        code == 0
            && out.contains(&format!("対象のペイン: {p_w}"))
            && out.contains("AGENT_ROLE=worker claude --model w-model --name 'tree#1-worker' --append-system-prompt")
            && out.contains(
                "[launch] の worker_flags から作る（動いているエージェントの argv のフラグ --model 'a b#S' は使わない）"
            )
            && !out.contains("'a b##S'"),
        "{out}"
    );
    let (code, out) = ask(&here(worker), "--new --check", "restart");
    assert!(
        code == 0
            && out.contains("起動の行: AGENT_ROLE=worker claude --model 'a b#S' --append-system-prompt")
            && out.contains("argv から使い回す")
            && !out.contains("w-model"),
        "--new of its own pane does not reuse argv: {out}"
    );
    let (code, out) = ask_org(&format!("--pane {p_org} --new --check"));
    assert!(
        code == 0 && out.contains(&format!("ペイン: {p_org}（")) && !out.contains("対象のペイン"),
        "does not work as before when pointing at its own pane: {out}"
    );
}

// Refusal conditions (all with --check): no agent in the pane, another repository, the target is an Organizer, no such
// pane, and the sender is a Worker. The passing examples next to them are in the test above and in
// `organizer_refuses_the_pane_that_is_not_its_worker`.
#[test]
fn check_refuses_what_is_not_a_worker_of_the_organizer() {
    let Some(pair) = pair("restart-check-refuse") else {
        return;
    };
    let (worker, p_org) = (&pair.worker, &pair.p_org);
    let other = pair.base.join("tree#13");
    named_tree(&other, LAUNCH);
    let org2 = pair.clone_of("tree#14");
    let p_sh = pair.server.pane("sh", &pair.base, "");
    let p_other = pair.agent(
        "other",
        &other,
        &format!("AGENT_ROLE=worker claude{}", role_line("worker")),
    );
    let p_org2 = pair.agent(
        "org2",
        &org2,
        &format!("AGENT_ROLE=organizer claude{}", role_line("organizer")),
    );
    let ask_org = |args: &str| pair.ask_org(args);
    for (label, target) in [
        ("no agent", p_sh.as_str()),
        ("another repository", p_other.as_str()),
        ("the target is the Organizer", p_org2.as_str()),
        ("no pane", "%999"),
    ] {
        let (code, out) = ask_org(&format!("--pane {target} --new --check"));
        assert_eq!(code, 1, "not refused under the refusal condition ({label}): {out}");
    }
    let (code, out) = ask(&here(worker), &format!("--pane {p_org} --new --check"), "restart");
    assert!(code == 1 && out.contains("organizer のペインだけ"), "{out}");
}

// A codex pane restarts with --new too. The flags are built from codex_worker_flags (not in the settings, so the
// default, empty). --resume is passed for a codex pane too: the thread id is read from the rollout that the
// `codex app-server` below the terminal holds open, and the argv flags are reused (-m gpt). Failing examples: the cwd in
// the rollout is not the process's (a rollout left open by something else), and the rollout is gone (a deleted file no
// longer names a rollout). Both refuse --resume and leave --new.
#[test]
fn check_restarts_a_codex_pane_with_new_and_resume() {
    let Some(pair) = pair("restart-check-codex") else {
        return;
    };
    let base = &pair.base;
    let (codex, p_codex) = codex_worker(&pair, "tree#15");
    let ask_org = |args: &str| pair.ask_org(args);
    let (code, out) = ask_org(&format!("--pane {p_codex} --new --check"));
    assert!(
        code == 0
            && out.contains("codex update && AGENT_ROLE=worker codex -c developer_instructions=")
            && out.contains(
                "[launch] の codex_worker_flags から作る（動いているエージェントの argv のフラグ -m gpt は使わない）"
            ),
        "{out}"
    );
    let c_pid = starts(&log_rows(&here(&codex)))[0].0;
    let (code, out) = ask_org(&format!("--pane {p_codex} --resume --check"));
    assert!(
        code == 0
            && out.contains("codex update && sh -c ")
            && out.contains(&format!(
                " && AGENT_ROLE=worker codex -m gpt -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\" resume u-{c_pid}"
            )),
        "{out}"
    );
    let rollout = fs::read_dir(base.join(".codex/sessions/2026/10/16"))
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.to_string_lossy().ends_with(&format!("u-{c_pid}.jsonl")))
        .expect("no rollout of the mock codex");
    let saved = fs::read_to_string(&rollout).unwrap();
    fs::write(&rollout, saved.replace(&codex.display().to_string(), "/elsewhere")).unwrap();
    let (code, out) = ask_org(&format!("--pane {p_codex} --resume --check"));
    assert!(code == 1 && out.contains("rollout の cwd（/elsewhere）"), "{out}");
    fs::remove_file(&rollout).unwrap();
    let (code, out) = ask_org(&format!("--pane {p_codex} --resume --check"));
    assert!(
        code == 1 && out.contains("rollout を開いていない") && out.contains("--new で再起動する"),
        "{out}"
    );
    assert_eq!(ask_org(&format!("--pane {p_codex} --new --check")).0, 0);
}

// When the conversation id cannot be looked up (no ~/.claude/sessions, or the tmux field differs), --resume is
// refused and --new passes.
#[test]
fn check_refuses_resume_when_the_conversation_id_is_unknown() {
    let Some(pair) = pair("restart-check-id") else {
        return;
    };
    let (base, worker, p_w) = (&pair.base, &pair.worker, &pair.p_w);
    let ask_org = |args: &str| pair.ask_org(args);
    let w_pid = starts(&log_rows(&here(worker)))[0].0;
    let record_file = base.join(format!(".claude/sessions/{w_pid}.json"));
    let saved = fs::read_to_string(&record_file).unwrap();
    fs::remove_file(&record_file).unwrap();
    assert_eq!(ask_org(&format!("--pane {p_w} --resume --check")).0, 1);
    assert_eq!(ask_org(&format!("--pane {p_w} --new --check")).0, 0);
    fs::write(&record_file, saved.replace("\"tmux\": \"t:", "\"tmux\": \"u:")).unwrap();
    let (code, out) = ask_org(&format!("--pane {p_w} --resume --check"));
    assert!(code == 1 && out.contains("の tmux のフィールド（u:"), "{out}");
}

// A pane started by hand. --worker sets the role to worker, and the flags are built from [launch].
#[test]
fn check_builds_the_flags_of_a_hand_started_pane_from_launch() {
    let Some(pair) = pair("restart-check-hand") else {
        return;
    };
    let (_, p_hand) = hand_worker(&pair, "hand", "tree#16", "h-1");
    let ask_org = |args: &str| pair.ask_org(args);
    let (code, out) = ask_org("--worker 6 --resume --check");
    assert!(
        code == 0
            && out.contains("AGENT_ROLE=worker claude --model w-model --name 'tree#1-worker' --resume h-1")
            && out.contains("[launch] の worker_flags"),
        "{out}"
    );
    let (code, out) = ask_org(&format!("--pane {p_hand} --resume --check"));
    assert!(code == 1 && out.contains("--role worker"), "{out}");
    let (code, out) = ask_org(&format!("--pane {p_hand} --role worker --resume --check"));
    assert!(code == 0 && out.contains("--model w-model"), "{out}");
    // The pane of --pane may be the caller's own, so this is a stop (1) decided from the panes; --worker and --closed are only for a Worker's pane, so the
    // arguments alone show the mistake (2).
    for (args, expected) in [
        (format!("--pane {p_hand} --role organizer --new --check"), 1),
        (format!("--pane {p_hand} --role organizer --closed --check"), 2),
        ("--worker 6 --role organizer --new --check".to_string(), 2),
    ] {
        let (code, out) = ask_org(&args);
        assert_eq!(
            code, expected,
            "not refused when trying to restart another pane as organizer: {args}: {out}"
        );
    }
}

// If the settings have uncommitted changes, do not build from [launch] (a pane started by hand, and --new on
// another pane). A pane that has flags in argv under --resume does not read the settings.
#[test]
fn check_does_not_build_from_uncommitted_settings() {
    let Some(pair) = pair("restart-check-dirty") else {
        return;
    };
    let (org, p_w) = (&pair.org, &pair.p_w);
    hand_worker(&pair, "hand", "tree#16", "h-1");
    let ask_org = |args: &str| pair.ask_org(args);
    let config = org.join(".config/agent-harness.toml");
    fs::write(
        &config,
        LAUNCH.replace("w-model", "w-model --dangerously-skip-permissions"),
    )
    .unwrap();
    let (code, out) = ask_org("--worker 6 --resume --check");
    assert!(code == 1 && out.contains("commit していない変更"), "{out}");
    let (code, out) = ask_org(&format!("--pane {p_w} --new --check"));
    assert!(
        code == 1
            && out.contains("--new か --closed")
            && out.contains("commit していない変更")
            && !out.contains("起動の行"),
        "{out}"
    );
    let (code, out) = ask_org(&format!("--pane {p_w} --resume --check"));
    assert!(
        code == 0 && out.contains("'a b##S'") && !out.contains("w-model"),
        "{out}"
    );
}

// A hand-started Organizer can restart itself into the launcher's shape with --role organizer (--check).
#[test]
fn check_restarts_a_hand_started_organizer_with_the_role() {
    let Some(pair) = pair("restart-check-hand-organizer") else {
        return;
    };
    let hand_org = pair.clone_of("tree#17");
    pair.agent("handorg", &hand_org, &format!("claude{}", role_line("organizer")));
    let (code, out) = ask(&here(&hand_org), "--new --check", "restart");
    assert!(code == 1 && out.contains("--role"), "{out}");
    let (code, out) = ask(&here(&hand_org), "--role organizer --new --check", "restart");
    assert!(
        code == 0 && out.contains("AGENT_ROLE=organizer claude --model o-model --name 'tree#17-organizer'"),
        "{out}"
    );
}

// The restart of a Worker's claude says that it stopped at the folder confirmation when it starts a new session (`--new`), and does not read the pane when it resumes the conversation (`--resume`): the clone was trusted then.
// The mock draws the confirmation both times, so the output tells whether the pane was read.
#[test]
fn restart_of_a_claude_worker_reads_the_pane_for_the_confirmation_with_new_and_not_with_resume() {
    let Some(pair) = pair("restart-trust-claude") else {
        return;
    };
    let (worker, p_w) = (&pair.worker, &pair.p_w);
    fs::write(
        here(worker).join("screen"),
        " Quick safety check: Is this a project you created or one you trust?\n ❯ No, exit\n   Yes, I trust this folder\n",
    )
    .unwrap();
    let said = "claude が、フォルダの信頼の確認（Quick safety check）で止まっている";
    let (code, out) = pair.ask_org(&format!("--pane {p_w} --resume"));
    assert_eq!(code, 0, "{out}");
    assert!(
        !out.contains(said) && !out.contains("信頼の確認"),
        "--resume reads the pane: {out}"
    );
    assert!(
        starts(&wait_for(&here(worker), "start", 2)).len() >= 2,
        "the Worker does not restart: {out}"
    );
    let (code, out) = pair.ask_org(&format!("--pane {p_w} --new"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(said), "--new does not read the pane: {out}");
}

// Restart. The Worker's pane restarts with the same conversation id, and the Organizer's pane does not change.
#[test]
fn restart_resumes_the_worker_pane_with_its_conversation() {
    let Some(pair) = pair("restart-resume") else {
        return;
    };
    let (server, worker, p_w, p_org) = (&pair.server, &pair.worker, &pair.p_w, &pair.p_org);
    let org = &pair.org;
    let org_pid = starts(&log_rows(&here(org)))[0].0;
    let (code, out) = pair.ask_org(&format!("--pane {p_w} --resume"));
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(worker), "start", 2));
    assert!(started.len() >= 2, "the Worker does not restart: {out}");
    let args = &started[1].2;
    assert_eq!(started[1].1, "worker");
    // --resume reuses the flags in argv and does not replace them with the [launch] flags.
    assert_eq!(args[..2], strings(&["--model", "a b#S"]));
    assert_eq!(args[args.len() - 4..args.len() - 2], strings(&["--resume", "w-1"]));
    assert_eq!(args[args.len() - 1], "worker の役割プロンプト tree#1");
    assert_eq!(
        starts(&log_rows(&here(org))).len(),
        1,
        "restarting the Worker also changed the Organizer pane"
    );
    assert!(alive(org_pid));
    let record = server.record(p_w).expect("the record of the Worker pane");
    let want: BTreeMap<&str, serde_json::Value> = [
        ("mode", "resume".into()),
        ("previous", "w-1".into()),
        ("root", worker.display().to_string().into()),
        ("role", "worker".into()),
        ("delay", 0.into()),
        ("by_pane", p_org.clone().into()),
        ("by_role", "organizer".into()),
        ("by_session", "o-1".into()),
    ]
    .into_iter()
    .collect();
    for (key, value) in &want {
        assert_eq!(&record[key], value, "{key}: {record}");
    }
    assert!(record["requested_boot"].is_f64(), "{record}");
    // The restarted Worker can tell that it was restarted from the Organizer's pane.
    let (code, out) = ask(&here(worker), "--status", "restart");
    assert!(
        code == 0
            && out.contains(&format!(
                "organizer のペイン（{p_org}・セッション id o-1）から harness restart --resume"
            )),
        "{out}"
    );
    let (_, out) = ask(&here(worker), "hook", "hook");
    assert!(
        hook_context(&out).contains(&format!("organizer のペイン（{p_org}")),
        "{out}"
    );
}

// Restarting a hand-started Worker with --worker restarts it into the same conversation, with AGENT_ROLE=worker and
// the [launch] flags.
#[test]
fn restart_resumes_a_hand_started_worker_with_the_worker_flag() {
    let Some(pair) = pair("restart-resume-hand") else {
        return;
    };
    let (server, p_org) = (&pair.server, &pair.p_org);
    let (hand, p_hand) = hand_worker(&pair, "hand", "tree#16", "h-1");
    let (code, out) = pair.ask_org("--worker 6 --resume");
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(&hand), "start", 2));
    assert!(
        started.len() >= 2,
        "the manually started Worker does not restart: {out}"
    );
    assert_eq!(started[0].1, "<none>");
    assert_eq!(started[1].1, "worker");
    let args = &started[1].2;
    assert_eq!(args[..4], strings(&["--model", "w-model", "--name", "tree#1-worker"]));
    assert_eq!(args[args.len() - 4..args.len() - 2], strings(&["--resume", "h-1"]));
    assert_eq!(args[args.len() - 1], "worker の役割プロンプト tree#1");
    let record = server
        .record(&p_hand)
        .expect("the record of the manually started Worker pane");
    assert_eq!(
        (
            record["role"].as_str(),
            record["previous"].as_str(),
            record["by_pane"].as_str()
        ),
        (Some("worker"), Some("h-1"), Some(p_org.as_str()))
    );
}

// When targeting with --pane, restart with --role worker added.
#[test]
fn restart_resumes_a_hand_started_pane_with_the_role() {
    let Some(pair) = pair("restart-resume-role") else {
        return;
    };
    let (hand2, p_hand2) = hand_worker(&pair, "hand2", "tree#18", "h-2");
    let (code, out) = pair.ask_org(&format!("--pane {p_hand2} --role worker --resume"));
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(&hand2), "start", 2));
    assert!(
        started.len() >= 2,
        "does not restart with --pane and --role worker: {out}"
    );
    assert_eq!(started[1].1, "worker");
    let args = &started[1].2;
    assert_eq!(args[..4], strings(&["--model", "w-model", "--name", "tree#1-worker"]));
    assert_eq!(args[args.len() - 4..args.len() - 2], strings(&["--resume", "h-2"]));
    assert_eq!(
        pair.server
            .record(&p_hand2)
            .and_then(|record| record["role"].as_str().map(str::to_string)),
        Some("worker".to_string())
    );
}

/// The panes of a repository's clones that the Organizer points at: the ones that are Workers of this repository in this
/// tmux session and the ones that are not.
struct Refusal {
    fleet: Fleet,
    p12: String,
    p123: String,
    p14: String,
    p15: String,
    p16: String,
    p17a: String,
    p17b: String,
    p18: String,
    pnogit: String,
    p_sh: String,
    p_org2: String,
}

impl Refusal {
    /// None if there is no tmux.
    fn new(label: &str) -> Option<Refusal> {
        let fleet = Fleet::new(label, "tree#1", WORKER_LAUNCH, true)?;
        let base = fleet.base.clone();
        let worker_line = "AGENT_ROLE=worker claude";
        // Clones of the Organizer's repository: tree#12 and tree#123 (the second one's name begins with the first one's), tree#14 is
        // in another tmux session, tree#15 has no role prompt, tree#16 is a pane whose TMUX_PANE is not its own, and tree#17 has two panes.
        let (c12, c123, c14, c15, c16, c17) = (
            fleet.clone_of("tree#12"),
            fleet.clone_of("tree#123"),
            fleet.clone_of("tree#14"),
            fleet.clone_of("tree#15"),
            fleet.clone_of("tree#16"),
            fleet.clone_of("tree#17"),
        );
        fs::remove_file(c15.join(".agents/harness/prompts/worker.md")).unwrap();
        fs::create_dir_all(c17.join("sub")).unwrap();
        // A repository that is not a clone of the Organizer's (the first commit differs), and a directory that is not a git clone at all.
        let stranger = base.join("tree#18");
        named_tree(&stranger, WORKER_LAUNCH);
        let org2 = fleet.clone_of("org2");
        let nogit = base.join("nogit");
        fs::create_dir_all(&nogit).unwrap();
        let nogit_here = base.join("nogit-mock");

        fleet.organizer(ORGANIZER);
        let p12 = fleet.agent("w12", &c12, worker_line);
        let p123 = fleet.agent("w123", &c123, worker_line);
        let p15 = fleet.agent("w15", &c15, worker_line);
        let p16 = fleet.agent("w16", &c16, "AGENT_ROLE=worker TMUX_PANE=%99 claude");
        let p17a = fleet.agent("w17a", &c17, worker_line);
        let p17b = fleet.agent("w17b", &c17.join("sub"), worker_line);
        let p18 = fleet.agent("w18", &stranger, worker_line);
        let pnogit = fleet.agent_logging_to(
            "wnogit",
            &nogit,
            &format!("MOCK_HERE={} AGENT_ROLE=worker claude", nogit_here.display()),
            &nogit_here,
        );
        let p_sh = fleet.server.pane("sh", &base, "");
        let p_org2 = fleet.agent("org2", &org2, "AGENT_ROLE=organizer claude");
        let p14 = fleet.server.pane_in_new_session("u", &c14, worker_line);
        wait_started(&here(&c14));
        Some(Refusal {
            fleet,
            p12,
            p123,
            p14,
            p15,
            p16,
            p17a,
            p17b,
            p18,
            pnogit,
            p_sh,
            p_org2,
        })
    }
}

impl std::ops::Deref for Refusal {
    type Target = Fleet;

    fn deref(&self) -> &Fleet {
        &self.fleet
    }
}

/// Restarting another pane stops, with its own reason, wherever the pointed pane is not a Worker of this repository in this tmux session.
/// Each failing example (a stop with the message of that reason) has a passing example next to it (the same kind of pane that restarts; the next test).
#[test]
fn organizer_refuses_the_pane_that_is_not_its_worker() {
    let Some(refusal) = Refusal::new("restart-refused") else {
        return;
    };
    let Refusal {
        p12,
        p14,
        p15,
        p16,
        p18,
        pnogit,
        p_sh,
        p_org2,
        ..
    } = &refusal;
    let ask_org = |args: &str| refusal.ask_org(args);
    // (what the target is, the arguments, the reason in the message). Every one is --check and stops with 1.
    let stops: Vec<(&str, String, &str)> = vec![
        (
            "pane of another session",
            format!("--pane {p14} --new --check"),
            "別の tmux セッションにある",
        ),
        ("no pane", "--pane %999 --new --check".to_string(), "が無い"),
        (
            "pane without an agent",
            format!("--pane {p_sh} --new --check"),
            "0 個で、1 個ではない",
        ),
        (
            "Organizer pane",
            format!("--pane {p_org2} --new --check"),
            "役割が worker ではない（organizer）",
        ),
        (
            "Worker pane with --role organizer",
            format!("--pane {p12} --role organizer --new --check"),
            "食い違う",
        ),
        (
            "pane with a different TMUX_PANE",
            format!("--pane {p16} --new --check"),
            "TMUX_PANE（%99）",
        ),
        (
            "directory that is not a git clone",
            format!("--pane {pnogit} --new --check"),
            "git の clone ではない",
        ),
        (
            "another repository",
            format!("--pane {p18} --new --check"),
            "最初の commit が違う",
        ),
        (
            "directory without a role prompt",
            format!("--pane {p15} --new --check"),
            "役割プロンプトが無い",
        ),
        (
            "--worker, exists only in another session",
            "--worker 4 --new --check".to_string(),
            "0 個で、1 個ではない",
        ),
        (
            "--worker, a number that does not exist",
            "--worker 9 --new --check".to_string(),
            "0 個で、1 個ではない",
        ),
        (
            "--worker, two panes",
            "--worker 7 --new --check".to_string(),
            "のペインが 2 個ある",
        ),
    ];
    for (label, args, reason) in &stops {
        let (code, out) = ask_org(args);
        assert!(
            code == 1 && out.contains(reason),
            "{label}: not refused, or the reason differs: {code} {out}"
        );
    }
    // The panes that were refused were not restarted (--check writes nothing).
    for pane in [&p14, &p15, &p16, &p18, &pnogit, &p_sh] {
        assert!(
            refusal.server.record(pane).is_none(),
            "wrote a record to the refused pane {pane}"
        );
    }
}

// Passing examples next to the stops of the test above: a Worker of this repository in this session restarts, and a number
// is told apart from another number that it is the beginning of (tree#12 is not picked up for tree#123, nor tree#123 for
// tree#12).
#[test]
fn organizer_accepts_the_worker_next_to_each_refusal() {
    let Some(refusal) = Refusal::new("restart-accepted") else {
        return;
    };
    let Refusal {
        p12, p123, p17a, p17b, ..
    } = &refusal;
    let ask_org = |args: &str| refusal.ask_org(args);
    for (label, args, pane) in [
        (
            "--pane, a pane of the same kind",
            format!("--pane {p12} --new --check"),
            &p12,
        ),
        (
            "--worker 2 selects only tree#12",
            "--worker 2 --new --check".to_string(),
            &p12,
        ),
        (
            "--worker 23 selects only tree#123",
            "--worker 23 --new --check".to_string(),
            &p123,
        ),
        (
            "the first pane with --worker (one of the two panes, with --pane)",
            format!("--pane {p17a} --new --check"),
            &p17a,
        ),
        (
            "the second pane with --worker",
            format!("--pane {p17b} --new --check"),
            &p17b,
        ),
    ] {
        let (code, out) = ask_org(&args);
        assert!(
            code == 0 && out.contains(&format!("対象のペイン: {pane}（")),
            "{label}: does not pass, or chose another pane: {code} {out}"
        );
    }
}

/// What `organizer_and_worker_of` set up: the fleet, the clone of the Worker `tree#12`, and its pane.
struct OrganizerAndWorker {
    fleet: Fleet,
    worker_clone: PathBuf,
    worker_pane: String,
}

/// The Organizer's pane and the pane of the Worker `tree#12` of a repository whose Worker has the role prompt.
fn organizer_and_worker_of(label: &str) -> Option<OrganizerAndWorker> {
    let fleet = Fleet::new(label, "tree#1", WORKER_LAUNCH, true)?;
    let c12 = fleet.clone_of("tree#12");
    fleet.organizer(ORGANIZER);
    let p12 = fleet.agent("w12", &c12, "AGENT_ROLE=worker claude");
    Some(OrganizerAndWorker {
        fleet,
        worker_clone: c12,
        worker_pane: p12,
    })
}

// The conversation id: a record that is not a session, and a record of a session that is not running (the start time of the
// process differs), each refuse --resume and leave --new; the record as the mock wrote it passes.
#[test]
fn organizer_refuses_resume_for_a_record_that_is_not_a_running_session() {
    let Some(OrganizerAndWorker {
        fleet,
        worker_clone: c12,
        worker_pane: p12,
    }) = organizer_and_worker_of("restart-refused-record")
    else {
        return;
    };
    let ask_org = |args: &str| fleet.ask_org(args);
    let pid12 = starts(&log_rows(&here(&c12)))[0].0;
    let record_file = fleet.base.join(format!(".claude/sessions/{pid12}.json"));
    let saved = fs::read_to_string(&record_file).unwrap();
    let resume = format!("--pane {p12} --resume --check");
    let (code, out) = ask_org(&resume);
    assert!(code == 0 && out.contains("--resume "), "{out}");
    fs::write(&record_file, "{\"pid\": 1}").unwrap();
    let (code, out) = ask_org(&resume);
    assert!(code == 1 && out.contains("sessionId が無い"), "{out}");
    assert_eq!(ask_org(&format!("--pane {p12} --new --check")).0, 0);
    fs::write(&record_file, "[1]").unwrap();
    let (code, out) = ask_org(&resume);
    assert!(code == 1 && out.contains("を読めない"), "{out}");
    let started_at = saved
        .split("\"procStart\": \"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("procStart")
        .to_string();
    fs::write(
        &record_file,
        saved.replace(&format!("\"procStart\": \"{started_at}\""), "\"procStart\": \"1\""),
    )
    .unwrap();
    let (code, out) = ask_org(&resume);
    assert!(code == 1 && out.contains("のセッションが動いていない"), "{out}");
    assert_eq!(ask_org(&format!("--pane {p12} --new --check")).0, 0);
    fs::write(&record_file, &saved).unwrap();
    assert_eq!(ask_org(&resume).0, 0);
}

// Restarting one's own pane needs the role prompt of one's own clone: the Worker of tree#15 (no role prompt) is refused, and
// the Worker of tree#12 (the pair) is not.
#[test]
fn a_worker_restarting_its_own_pane_needs_its_role_prompt() {
    let Some(OrganizerAndWorker {
        fleet,
        worker_clone: c12,
        ..
    }) = organizer_and_worker_of("restart-refused-own")
    else {
        return;
    };
    let c15 = fleet.clone_of("tree#15");
    fs::remove_file(c15.join(".agents/harness/prompts/worker.md")).unwrap();
    fleet.agent("w15", &c15, "AGENT_ROLE=worker claude");
    let (code, out) = ask(&here(&c15), "--new --check", "restart");
    assert!(code == 1 && out.contains("役割プロンプトが無い"), "{code} {out}");
    let (code, out) = ask(&here(&c12), "--new --check", "restart");
    assert!(code == 0 && out.contains("起動の行"), "{code} {out}");
}

// --- Actual behavior (--closed after the Organizer closes an Issue) ------------------------------------------

/// Commits `body` as the settings of the Organizer's clone.
fn commit_settings(org: &Path, body: &str) {
    let config = ".config/agent-harness.toml";
    common::write(org, config, body);
    common::git(org, &["add", "-f", "--", config]);
    common::git(
        org,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "commit",
            "-q",
            "-m",
            "config",
            "--",
            config,
        ],
    );
}

// With `worker_on_close = "restart"`, it prints the same launch line as --new. The flags discard --model w-model in argv
// and are built from worker_flags in [launch] (the default, since there is no [launch] in the settings). It is --check,
// so nothing is written. A Codex pane is also restarted the same way as with --new (the flags are built from the
// default, empty codex_worker_flags, and -m gpt is discarded), and so it is with the default `auto` and with `clear`, which a Codex pane cannot take. Targeting its own pane is refused (the form that targets
// another pane is accepted), and so is a sender that is a Worker.
#[test]
fn closed_check_prints_the_same_launch_line_as_new() {
    let Some(closed) = closed("restart-closed-check") else {
        return;
    };
    let (server, worker, p_w, p_org) = (&closed.server, &closed.worker, &closed.p_w, &closed.p_org);
    let (_, p_codex) = {
        let path = closed.clone_of("c#13");
        let pane = closed.agent(
            "codex",
            &path,
            "AGENT_ROLE=worker codex -m gpt -c developer_instructions=\"$(cat .agents/harness/prompts/worker.md)\"",
        );
        (path, pane)
    };
    let ask_org = |args: &str| closed.ask_org(args);
    // A Codex pane is restarted with the default `auto` too (nothing is written to the settings yet), whatever its version: no version is read for it.
    let (code, out) = ask_org(&format!("--pane {p_codex} --closed --check"));
    assert!(
        code == 0
            && out.contains("が書かれていない（既定の auto）")
            && !out.contains("のバージョン: 動いているもの")
            && out.contains("Codex には /new を送らず")
            && out.contains("codex update && AGENT_ROLE=worker codex -c developer_instructions="),
        "{out}"
    );
    commit_settings(&closed.org, "[harness]\nworker_on_close = \"restart\"\n");
    let (code, out) = ask_org("--worker 2 --closed --check");
    assert!(
        code == 0
            && out.contains("worker_on_close = restart")
            && out.contains(&format!("対象のペイン: {p_w}"))
            && out.contains(
                "[launch] の worker_flags から作る（動いているエージェントの argv のフラグ --model w-model は使わない）"
            )
            && out.contains("--model sonnet --effort high --advisor opus --remote-control")
            && !out.contains("claude --model w-model")
            && !out.contains("--resume"),
        "{out}"
    );
    assert!(
        server.record(p_w).is_none(),
        "--check wrote a record to the Worker pane"
    );
    let (code, out) = ask_org(&format!("--pane {p_codex} --closed --check"));
    assert!(
        code == 0
            && out.contains("codex update && AGENT_ROLE=worker codex -c developer_instructions=")
            && out.contains("-m gpt は使わない"),
        "{out}"
    );
    let (code, out) = ask_org(&format!("--pane {p_org} --closed --check"));
    assert!(code == 1 && out.contains("自分のペイン"), "{out}");
    // Refused if the sender is a Worker.
    let (code, out) = ask(&here(worker), &format!("--pane {p_codex} --closed --check"), "restart");
    assert!(code == 1 && out.contains("organizer のペインだけ"), "{out}");
}

// Refused for settings with uncommitted changes ⇔ a committed false is read, and no restart. Even with false, refused if
// the targeted pane does not exist ⇔ for an existing pane, it does nothing and exits 0.
#[test]
fn closed_check_reads_a_committed_false_and_refuses_uncommitted_settings() {
    let Some(closed) = closed("restart-closed-false") else {
        return;
    };
    let (server, org, p_w) = (&closed.server, &closed.org, &closed.p_w);
    let ask_org = |args: &str| closed.ask_org(args);
    let off = "[harness]\nrestart_worker_on_close = false\n";
    common::write(org, ".config/agent-harness.toml", off);
    let (code, out) = ask_org("--worker 2 --closed --check");
    assert!(code == 1 && out.contains("commit していない変更"), "{out}");
    commit_settings(org, off);
    // The earlier key alone: false is read as `none`.
    let (code, out) = ask_org("--worker 2 --closed --check");
    assert!(
        code == 0
            && out.contains(
                "restart_worker_on_close = false（以前のキー。worker_on_close が書かれていないので none と解釈する）"
            )
            && out.contains("何もしない")
            && !out.contains("起動の行"),
        "{out}"
    );
    // The new key wins over the earlier one: `none` with the earlier key true, and `restart` with the earlier key false.
    commit_settings(
        org,
        "[harness]\nworker_on_close = \"none\"\nrestart_worker_on_close = true\n",
    );
    let (code, out) = ask_org("--worker 2 --closed --check");
    assert!(
        code == 0 && out.contains("worker_on_close = none") && out.contains("何もしない") && !out.contains("起動の行"),
        "{out}"
    );
    commit_settings(
        org,
        "[harness]\nworker_on_close = \"restart\"\nrestart_worker_on_close = false\n",
    );
    let (code, out) = ask_org("--worker 2 --closed --check");
    assert!(
        code == 0 && out.contains("worker_on_close = restart") && out.contains("起動の行"),
        "{out}"
    );
    commit_settings(org, off);
    let (code, out) = ask_org("--pane %999 --closed --check");
    assert!(
        code == 1 && out.contains("対象のペイン %999 が無い") && !out.contains("何もしない"),
        "{out}"
    );
    let (code, out) = ask_org(&format!("--pane {p_w} --closed --check"));
    assert!(
        code == 0 && out.contains(&format!("対象のペイン: {p_w}")) && out.contains("何もしない"),
        "{out}"
    );
    assert!(
        server.record(p_w).is_none(),
        "wrote a record although the value is none"
    );
}

// A value of the wrong type and unreadable settings are refused instead of falling back to the default (true) (the
// form that reads a boolean is in the test above). A wrongly typed value in [launch] is also refused instead of
// falling back to the default flags.
#[test]
fn closed_check_refuses_settings_it_cannot_read() {
    let Some(closed) = closed("restart-closed-unreadable") else {
        return;
    };
    let ask_org = |args: &str| closed.ask_org(args);
    for (label, body) in [
        (
            "string value for the old key",
            "[harness]\nrestart_worker_on_close = \"yes\"\n",
        ),
        ("boolean value for the new key", "[harness]\nworker_on_close = true\n"),
        ("cannot be read as TOML", "[harness\nrestart_worker_on_close = true\n"),
    ] {
        commit_settings(&closed.org, body);
        let (code, out) = ask_org("--worker 2 --closed --check");
        assert!(
            code == 1 && out.contains("設定を読めない") && !out.contains("起動の行"),
            "{label}: {out}"
        );
    }
    // A word the new key does not take is refused with its own sentence, and is not read as the default.
    commit_settings(&closed.org, "[harness]\nworker_on_close = \"yes\"\n");
    let (code, out) = ask_org("--worker 2 --closed --check");
    assert!(
        code == 1
            && out.contains("worker_on_close は auto・clear・restart・none のどれか")
            && !out.contains("起動の行"),
        "{out}"
    );
    commit_settings(
        &closed.org,
        "[harness]\nworker_on_close = \"restart\"\n\n[launch]\nworker_flags = 1\n",
    );
    let (code, out) = ask_org("--worker 2 --closed --check");
    assert!(
        code == 1
            && out.contains("[launch] の worker_flags から起動の引数を作るが、設定を読めない")
            && !out.contains("起動の行"),
        "{out}"
    );
}

// Restart. With `none` (and with the earlier key false), the Worker's pane does not change.
#[test]
fn closed_restart_with_false_leaves_the_worker_pane() {
    let Some(closed) = closed("restart-closed-restart-false") else {
        return;
    };
    let (server, worker, p_w) = (&closed.server, &closed.worker, &closed.p_w);
    for body in [
        "[harness]\nrestart_worker_on_close = false\n",
        "[harness]\nworker_on_close = \"none\"\n",
    ] {
        commit_settings(&closed.org, body);
        let (code, out) = closed.ask_org("--worker 2 --closed");
        assert!(code == 0 && out.contains("何もしない"), "{body}: {out}");
        sleep(Duration::from_secs(DELAY));
        assert_eq!(
            starts(&log_rows(&here(worker))).len(),
            1,
            "{body}: the Worker restarted although the value is none"
        );
        assert!(
            server.record(p_w).is_none(),
            "{body}: wrote a record although the value is none"
        );
    }
}

// With true, as with --new, it restarts without continuing the conversation, and the Organizer's pane does not
// change. The new process's flags are not the running argv (--model w-model) but the committed worker_flags in
// [launch].
#[test]
fn closed_restart_with_true_restarts_the_worker_pane_without_the_conversation() {
    let Some(closed) = closed("restart-closed-restart-true") else {
        return;
    };
    let (server, worker, org, p_w, p_org) = (&closed.server, &closed.worker, &closed.org, &closed.p_w, &closed.p_org);
    commit_settings(
        org,
        "[harness]\nrestart_worker_on_close = true\n\n[launch]\nworker_flags = \"--model c-model --effort high --name ${AGENT_REPO_NAME}-worker\"\n",
    );
    let (code, out) = closed.ask_org("--worker 2 --closed");
    assert!(code == 0 && out.contains("--model w-model は使わない"), "{out}");
    let started = starts(&wait_for(&here(worker), "start", 2));
    assert!(started.len() >= 2, "the Worker does not restart: {out}");
    assert_eq!(started[1].1, "worker");
    let args = &started[1].2;
    assert!(!args.contains(&"--resume".to_string()), "{args:?}");
    assert_eq!(
        args[..6],
        strings(&["--model", "c-model", "--effort", "high", "--name", "c#1-worker"])
    );
    assert_eq!(args[args.len() - 1], "worker の役割プロンプト");
    assert_eq!(
        starts(&log_rows(&here(org))).len(),
        1,
        "restarting the Worker also changed the Organizer pane"
    );
    let record = server.record(p_w).expect("the record of the Worker pane");
    assert_eq!(
        (
            record["mode"].as_str(),
            record["previous"].as_str(),
            record["by_pane"].as_str()
        ),
        (Some("new"), Some("w-1"), Some(p_org.as_str()))
    );
}

// --- Cleanup when the decision table ends midway ------------------------------------------------------------

/// The variable that gives the directory of the server to the stand-in for a table that ends midway (`held_server`). If
/// unset, `held_server` does nothing.
const HELD: &str = "AGENTS_HARNESS_RESTART_HELD";

/// If set, `held_server` attaches no watchdog (cleanup by drop only, the shape before the watchdog).
const HELD_BARE: &str = "AGENTS_HARNESS_RESTART_HELD_BARE";

/// A child that is killed and reaped on drop.
struct Held(Child);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Stand-in for a table that ends midway. `leftovers_after_kill` launches it in another process and kills it. In the
/// directory of `HELD`, it starts a throwaway server, launches a mock claude in a pane and a mock codex outside the
/// pane (the daemon shape of `restarts_codex_in_the_same_pane`), writes `ready` in the directory, and waits. If it is
/// not killed, it ends after 600 seconds by going through drop.
#[test]
#[ignore = "leftovers_after_kill が別のプロセスで起動する"]
fn held_server() {
    let Some(dir) = env::var_os(HELD).map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let scratch = Scratch {
        path: dir.canonicalize().unwrap(),
    };
    let server = Server::start(scratch, env::var_os(HELD_BARE).is_none());
    let root = server.path().join("tree");
    tree(&root, &[("worker", "役割プロンプト\n")], "");
    let pane = server.pane("w", &root, "");
    assert!(
        server.resolves_to_mock(&pane, "claude"),
        "the pane shell does not resolve claude to the mock"
    );
    server.send(
        &pane,
        "AGENT_ROLE=worker claude --model 'a b#S' --remote-control --resume s-1",
    );
    assert!(
        !starts(&wait_for(&root.join(".git/mock"), "start", 1)).is_empty(),
        "the mock claude of the pane does not start"
    );
    let outside = server.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    let _daemon = Held(
        Command::new(server.bindir.join("codex"))
            .current_dir(&root)
            .env_clear()
            .envs(crate::common::profile_env())
            .envs(server.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
            .env("MOCK_HERE", &outside)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    assert!(
        !starts(&wait_for(&outside, "start", 1)).is_empty(),
        "the mock codex outside the pane does not start"
    );
    fs::write(server.path().join("ready"), "").unwrap();
    sleep(Duration::from_secs(600));
}

/// Processes that have `dir` in argv or have HOME pointed at `dir` (pid and argv). A pane's shell does not have the
/// directory in argv, so the environment is also checked (the server and the inside of the panes inherit the
/// environment of the tmux client that started the server).
fn holders(dir: &Path) -> Vec<(i64, String)> {
    let marker = dir.display().to_string();
    let home = format!("HOME={marker}");
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: i64 = entry.file_name().to_str()?.parse().ok()?;
            let args = fs::read(entry.path().join("cmdline")).ok()?;
            let args = String::from_utf8_lossy(&args).replace('\0', " ").trim_end().to_string();
            let homed = fs::read(entry.path().join("environ"))
                .is_ok_and(|environ| environ.split(|byte| *byte == 0).any(|item| item == home.as_bytes()));
            (args.contains(&marker) || homed).then_some((pid, args))
        })
        .collect()
}

/// Whether the server, the mock claude in the pane, and the mock codex outside the pane each exist.
fn kinds(found: &[(i64, String)]) -> [bool; 3] {
    [
        found.iter().any(|(_, args)| args.starts_with("tmux -S ")),
        found.iter().any(|(_, args)| args.contains("/bin/claude ")),
        found.iter().any(|(_, args)| args.ends_with("/bin/codex")),
    ]
}

/// Launches the stand-in for a table that ends midway in another process and stops it with SIGKILL after the mocks have
/// started. `watched` is whether to attach the watchdog, and `group` is whether to stop the whole process group (the
/// same way a terminal Ctrl-C reaches it).
fn kill_held(base: &Path, index: usize, (label, watched, group): (&str, bool, bool)) {
    let dir = base.join(format!("held-{index}"));
    // A watchdog that cleans up what the failing example left, and what the passing examples leave when they fail (so
    // that nothing remains even if this table ends midway). It has the directory in neither argv nor HOME, so holders
    // does not count it.
    let backstop = watch(&dir.join("sock"), &dir, Mocks::InPanesAndOutside);
    let log = base.join(format!("held-{index}.log"));
    let filter = watchdog::exact_name(module_path!(), "held_server");
    let mut held = Held(watchdog::spawn_stand_in(
        &filter, HELD, &dir, HELD_BARE, watched, &log, true,
    ));
    watchdog::wait_stand_in(
        &mut held.0,
        || dir.join("ready").exists(),
        || {
            format!(
                "{label}: the mock does not start: {}",
                fs::read_to_string(&log).unwrap_or_default()
            )
        },
    );
    let before = holders(&dir);
    assert_eq!(
        kinds(&before),
        [true; 3],
        "{label}: the server, the mock in the pane and the mock outside the pane are not all present: {before:?}"
    );
    if group {
        let pgid = format!("-{}", held.0.id());
        let done = Command::new("kill").args(["-KILL", "--", &pgid]).status().unwrap();
        assert!(done.success(), "{label}: cannot stop the process group");
    } else {
        held.0.kill().unwrap();
    }
    held.0.wait().unwrap();
    if watched {
        watchdog::assert_cleaned_by_watchdog(label, &dir, holders);
    } else {
        // Failing example: in the shape cleaned up by drop only, the server, the pane's mock and the outside mock
        // remain even after 3 seconds.
        sleep(watchdog::RESIDUE_WAIT);
        let left = holders(&dir);
        assert_eq!(
            kinds(&left),
            [true; 3],
            "{label}: what should remain does not remain: {left:?}"
        );
    }
    // Teardown. The watchdog also cleans up what the failing example left.
    drop(backstop);
    let left = watchdog::settle(&dir, holders);
    assert!(
        left.is_empty() && !dir.exists(),
        "{label}: still left after the watchdog cleaned up: {left:?}"
    );
}

#[test]
fn leftovers_after_kill() {
    if !common::tmux::have_tmux("the pair for cleanup when the decision table ends midway") {
        return;
    }
    let scratch = Scratch::new("restart-held");
    // (description, whether to attach the watchdog, whether to stop the whole process group).
    let rows = [
        (
            "failing example: the form that cleans up only by drop, stopped by SIGKILL to the pid",
            false,
            false,
        ),
        (
            "passing example: the form with a watchdog, stopped by SIGKILL to the pid",
            true,
            false,
        ),
        (
            "passing example: the form with a watchdog, stopped by SIGKILL to the whole process group",
            true,
            true,
        ),
    ];
    std::thread::scope(|scope| {
        for (index, row) in rows.into_iter().enumerate() {
            let base = scratch.path.as_path();
            crate::common::parallel::spawn_named(scope, move || kill_held(base, index, row));
        }
    });
}

#[test]
fn a_fable_organizer_restarts_without_the_advisor() {
    let Some(server) = Server::new("restart-advisor") else {
        return;
    };
    let base = server.path().to_path_buf();
    let pair = "--settings '{\"env\":{\"CLAUDE_CODE_DISABLE_ADVISOR_TOOL\":\"1\"}}'";
    let role_line = " --append-system-prompt \"$(cat .agents/harness/prompts/organizer.md)\"";
    // (name, the line the pane runs, whether `--resume` carries the pair, whether the source says the pair was added).
    let rows: &[(&str, String, bool, bool)] = &[
        (
            "failing example: a Fable Organizer started before the rule (argv has no pair)",
            format!("AGENT_ROLE=organizer claude --model fable{role_line}"),
            true,
            true,
        ),
        (
            "passing example: a Fable Organizer that already has the pair",
            format!("AGENT_ROLE=organizer claude --model fable {pair}{role_line}"),
            true,
            false,
        ),
        (
            "passing example: an Opus Organizer",
            format!("AGENT_ROLE=organizer claude --model opus{role_line}"),
            false,
            false,
        ),
        (
            "passing example: a Fable Worker",
            "AGENT_ROLE=worker claude --model fable --append-system-prompt \"$(cat .agents/harness/prompts/worker.md)\""
                .to_string(),
            false,
            false,
        ),
    ];
    let mut panes = Vec::new();
    for (index, (_, line, _, _)) in rows.iter().enumerate() {
        let path = base.join(format!("adv#{index}"));
        tree(
            &path,
            &[
                ("organizer", "organizer の役割プロンプト\n"),
                ("worker", "worker の役割プロンプト\n"),
            ],
            "",
        );
        server.pane(&format!("adv{index}"), &path, line);
        panes.push(path);
    }
    for path in &panes {
        assert!(
            !starts(&wait_for(&path.join(".git/mock"), "start", 1)).is_empty(),
            "the mock agent does not start: {}",
            path.display()
        );
    }
    for ((label, _, carries, added), path) in rows.iter().zip(&panes) {
        let (code, out) = ask(&path.join(".git/mock"), "--resume --check", "restart");
        assert_eq!(code, 0, "{label}: {out}");
        let line = out
            .lines()
            .find(|line| line.contains("起動の行: "))
            .unwrap_or_else(|| panic!("{label}: no start line: {out}"));
        assert_eq!(line.matches(pair).count(), usize::from(*carries), "{label}: {line}");
        assert_eq!(
            out.contains("advisor ツールを無効にするフラグ"),
            *added,
            "{label}: {out}"
        );
    }
}

/// Records the assignment of Issue 656 to Worker 2 of the Organizer's clone `org` in the state directory of the throwaway server's panes (their `HOME`, with no `XDG_STATE_HOME`), with
/// `--record-only` (the record is written, no message is sent). Returns the exit code and the output.
fn record_task(home: &Path, org: &Path, args: &str) -> (i32, String) {
    let args: Vec<&str> = args.split_whitespace().collect();
    let done = common::run_isolated(
        org,
        &args,
        &[
            ("HOME", home.display().to_string()),
            ("PATH", format!("{}:/usr/bin:/bin", common::bare_path(home))),
            // The sender is the Organizer's conversation (o-1 of the pair), which the command reads from its environment.
            ("CLAUDE_CODE_SESSION_ID", "o-1".to_string()),
        ],
    );
    (
        done.status.code().unwrap_or(-1),
        format!("{}{}", common::text(&done.stdout), common::text(&done.stderr)),
    )
}

// A new conversation of a Worker whose task is being worked is started with a first input made from the record (the clone, the Issue, and the command that reads the assignment), in the Organizer's
// restart of the pane and in the Worker's restart of its own pane; with no task, with the task done, and with --resume, the line has none.
#[test]
fn a_new_conversation_with_a_task_being_worked_starts_with_the_first_input() {
    let Some(pair) = pair("restart-first-input") else {
        return;
    };
    let (worker, org, home) = (&pair.worker, &pair.fleet.org, pair.fleet.server.path().to_path_buf());
    let line_of = |out: &str| -> String {
        out.lines()
            .find_map(|line| line.strip_prefix("起動の行: "))
            .unwrap_or_else(|| panic!("no start line: {out}"))
            .to_string()
    };
    let id = "m-1a1c8d23866-d04b1b1d";
    // Passing example: no task, so the line is the one it was.
    let (code, out) = pair.ask_org("--worker 2 --new --check");
    assert_eq!(code, 0, "{out}");
    assert!(!line_of(&out).contains("Issue 656"), "{out}");
    // Failing example: with the task being worked, both ways of restarting a new conversation carry the input; the text has no message id and no
    // sentence that someone wrote.
    let (code, out) = record_task(
        &home,
        org,
        &format!("tasks assign 656 --worker 2 --note 急ぎ --record-only {id}"),
    );
    assert_eq!(code, 0, "{out}");
    let (code, out) = pair.ask_org("--worker 2 --new --check");
    assert_eq!(code, 0, "{out}");
    let line = line_of(&out);
    assert!(
        line.contains("Issue 656")
            && line.contains("harness tasks brief")
            && line.contains("harness tasks report")
            && !line.contains(id)
            && !line.contains("急ぎ"),
        "{line}"
    );
    let (code, out) = ask(&here(worker), "--new --check", "restart");
    assert_eq!(code, 0, "{out}");
    assert!(line_of(&out).contains("harness tasks brief"), "{out}");
    // Passing example: `--resume` continues the conversation, which has it.
    let (code, out) = pair.ask_org(&format!("--pane {} --resume --check", pair.p_w));
    assert_eq!(code, 0, "{out}");
    assert!(!line_of(&out).contains("Issue 656"), "{out}");
    // Passing example: the task is done (withdrawn), so the line is the one it was again.
    let (code, out) = record_task(&home, org, "tasks withdraw 656");
    assert_eq!(code, 0, "{out}");
    let (code, out) = pair.ask_org("--worker 2 --new --check");
    assert_eq!(code, 0, "{out}");
    assert!(!line_of(&out).contains("Issue 656"), "{out}");
}

// The first input that a running Worker was started with (the last positional argument of its claude) is not carried into the next launch line as a flag to reuse: a restart with `--new` has the input of its
// own task, and a restart of a clone with no task has none. Found in a measurement with a real claude, where the old input was in the new line and the new session read it again.
#[test]
fn the_first_input_of_the_running_worker_is_not_reused_in_the_next_line() {
    let Some(pair) = pair("restart-old-input") else {
        return;
    };
    let (org, home) = (&pair.fleet.org, pair.fleet.server.path().to_path_buf());
    let path = pair.fleet.clone_of("tree#13");
    let line = format!(
        "AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=w-3 claude --model x{} 'OLD-FIRST-INPUT'",
        role_line("worker")
    );
    let _pane = pair.fleet.agent("w3", &path, &line);
    let line_of = |out: &str| -> String {
        out.lines()
            .find_map(|line| line.strip_prefix("起動の行: "))
            .unwrap_or_else(|| panic!("no start line: {out}"))
            .to_string()
    };
    // Passing example: no task, so the new line has no input at all, and not the old one.
    let (code, out) = ask(&here(&path), "--new --check", "restart");
    assert_eq!(code, 0, "{out}");
    assert!(!line_of(&out).contains("OLD-FIRST-INPUT"), "{out}");
    // Failing example: with a task being worked the new line has the input of the task, and not the old one.
    let (code, out) = record_task(
        &home,
        org,
        "tasks assign 656 --worker 3 --record-only m-1a1c8d23866-d04b1b1d",
    );
    assert_eq!(code, 0, "{out}");
    let (code, out) = ask(&here(&path), "--new --check", "restart");
    assert_eq!(code, 0, "{out}");
    let line = line_of(&out);
    assert!(
        line.contains("harness tasks brief") && !line.contains("OLD-FIRST-INPUT"),
        "{line}"
    );
}

// --- --from-config --------------------------------------------------------------------------------------------------
//
// --- --from-config ----------------------------------------------------------------------------------------------------

/// The `起動の行:` line of the output of `--check`.
fn launch_line_of(out: &str) -> String {
    out.lines()
        .find_map(|line| line.strip_prefix("起動の行: "))
        .unwrap_or_else(|| panic!("no start line: {out}"))
        .to_string()
}

/// The line that starts an Organizer the way the pane in the incident was started: `--remote-control ../..` and a shortened `--resume`
/// value in the argv, while the conversation the running claude holds has the full id `full` (`MOCK_SESSION_ID`).
fn wrong_organizer_line(role: Option<&str>, full: &str) -> String {
    let role = role.map_or(String::new(), |role| format!("AGENT_ROLE={role} "));
    format!(
        "MOCK_SESSION_ID={full} {role}claude --remote-control ../.. --resume {}{}",
        &full[..3],
        role_line("organizer")
    )
}

// A pane whose argv is wrong keeps the wrong flags when it is restarted as before, and `--from-config` discards them and builds the line from the committed
// `[launch]`. The conversation id in the line is the full id the running claude holds in both, and not the shortened value in the argv. Each failing example
// (`--from-config` replaces the flags) has its passing example next to it (without it the argv is reused, and the same line is built from the same id).
// With `--new` the line has no conversation. Settings with uncommitted changes, and settings that cannot be read, stop even with `--check`.
#[test]
fn from_config_builds_the_own_pane_from_the_committed_launch() {
    let Some(fleet) = Fleet::new("restart-from-config-own", "tree#1", LAUNCH, true) else {
        return;
    };
    fleet.organizer(&wrong_organizer_line(Some("organizer"), "o-full-0123"));
    let ask_org = |args: &str| fleet.ask_org(args);
    // Passing example: without the flag the argv is reused, and the wrong `--remote-control ../..` is carried over. The id is still the full one.
    let (code, out) = ask_org("--resume --check");
    let line = launch_line_of(&out);
    assert!(
        code == 0
            && out.contains("argv から使い回す")
            && line.starts_with(
                "AGENT_ROLE=organizer claude --remote-control ../.. --resume o-full-0123 --append-system-prompt"
            )
            && !line.contains("o-model")
            && !line.contains("--resume o-fu ")
            && !line.contains("--resume o-f "),
        "{out}"
    );
    // Failing example: with `--from-config` the argv flags are discarded and the line is built from the committed settings, with the same full id.
    let (code, out) = ask_org("--resume --from-config --check");
    let line = launch_line_of(&out);
    assert!(
        code == 0
            && line.starts_with(
                "AGENT_ROLE=organizer claude --model o-model --name 'tree#1-organizer' --resume o-full-0123 --append-system-prompt"
            )
            && !line.contains("--remote-control")
            && out.contains(
                "[launch] の organizer_flags から作る（動いているエージェントの argv のフラグ --remote-control ../.. は使わない）"
            )
            && out.contains("--check なので何もしていない"),
        "{out}"
    );
    // With `--new` the line starts a new conversation (no `--resume`), with the flags of the settings.
    let (code, out) = ask_org("--new --from-config --check");
    let line = launch_line_of(&out);
    assert!(
        code == 0
            && line.starts_with(
                "AGENT_ROLE=organizer claude --model o-model --name 'tree#1-organizer' --append-system-prompt"
            )
            && !line.contains("--resume")
            && !line.contains("--remote-control"),
        "{out}"
    );
    // Settings that cannot be read stop, with the reason that names the flag, and the line is not printed.
    commit_settings(&fleet.org, "[launch]\norganizer_flags = 1\n");
    let (code, out) = ask_org("--resume --from-config --check");
    assert!(
        code == 1
            && out.contains("--from-config は [launch] の organizer_flags から起動の引数を作るが、設定を読めない")
            && !out.contains("起動の行"),
        "{out}"
    );
    // Settings with uncommitted changes stop, and the passing example next to it (without the flag the argv is reused and the settings are not read) still passes.
    commit_settings(&fleet.org, LAUNCH);
    fs::write(
        fleet.org.join(".config/agent-harness.toml"),
        LAUNCH.replace("o-model", "o-model --dangerously-skip-permissions"),
    )
    .unwrap();
    let (code, out) = ask_org("--resume --from-config --check");
    assert!(
        code == 1
            && out.contains("--from-config は [launch] の organizer_flags から起動の引数を作るが、")
            && out.contains("commit していない変更")
            && !out.contains("起動の行"),
        "{out}"
    );
    let (code, out) = ask_org("--resume --check");
    assert!(
        code == 0 && !launch_line_of(&out).contains("--dangerously-skip-permissions"),
        "{out}"
    );
}

// The restart itself, not only `--check`: the restarted pane runs with the flags of the committed settings and the full conversation id, and the record says it
// was a `resume`. The conversation is the one the running claude held, and not the shortened value of the argv.
#[test]
fn from_config_restarts_the_own_pane_with_the_committed_flags() {
    let Some(fleet) = Fleet::new("restart-from-config-run", "tree#1", LAUNCH, true) else {
        return;
    };
    let p_org = fleet.organizer(&wrong_organizer_line(Some("organizer"), "o-full-0123"));
    let (code, out) = fleet.ask_org("--resume --from-config");
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(&fleet.org), "start", 2));
    assert!(started.len() >= 2, "does not restart with --from-config: {out}");
    assert_eq!(started[1].1, "organizer");
    assert_eq!(
        started[1].2,
        strings(&[
            "--model",
            "o-model",
            "--name",
            "tree#1-organizer",
            "--resume",
            "o-full-0123",
            "--append-system-prompt",
            "organizer の役割プロンプト tree#1"
        ])
    );
    let record = fleet.server.record(&p_org).expect("no record is attached to the pane");
    assert_eq!(record["mode"], "resume");
    assert_eq!(record["previous"], "o-full-0123");
    assert_eq!(record["role"], "organizer");
}

// A pane started by hand has no `AGENT_ROLE`: `--role` gives the role as with `--new`, and without it the restart stops and says so. A `--role` that disagrees with
// `AGENT_ROLE` stops (as before). A Worker does not restart its own pane with `--from-config`; the same line passes for an Organizer, and for a Worker pointed at by the
// Organizer (the next test).
#[test]
fn from_config_takes_the_role_of_a_hand_started_pane_from_the_role_flag() {
    let Some(fleet) = Fleet::new("restart-from-config-hand", "tree#1", LAUNCH, true) else {
        return;
    };
    let hand = fleet.clone_of("tree#17");
    fleet.agent("hand", &hand, &wrong_organizer_line(None, "h-full-0456"));
    let ask_hand = |args: &str| ask(&here(&hand), args, "restart");
    // Failing example: no role, so it stops and says what to pass.
    let (code, out) = ask_hand("--resume --from-config --check");
    assert!(
        code == 1 && out.contains("--role") && !out.contains("起動の行"),
        "{out}"
    );
    // Passing example: the role given, so the line has the role and the flags of the settings, and the full conversation id.
    let (code, out) = ask_hand("--role organizer --resume --from-config --check");
    assert!(
        code == 0
            && launch_line_of(&out).starts_with(
                "AGENT_ROLE=organizer claude --model o-model --name 'tree#17-organizer' --resume h-full-0456 --append-system-prompt"
            ),
        "{out}"
    );
    // Failing example: `--role worker` for a pane that restarts itself with `--from-config` is refused (the Organizer restarts a Worker's pane).
    let (code, out) = ask_hand("--role worker --resume --from-config --check");
    assert!(
        code == 1 && out.contains("Worker は自分のペインに --from-config を使えない") && !out.contains("起動の行"),
        "{out}"
    );
}

// A Worker does not restart its own pane with `--from-config`, since the flags would come from the settings of its own clone; the same pane without the flag restarts as
// before (the argv is reused). A `--role` that disagrees with `AGENT_ROLE` stops. The Organizer points at the Worker pane with `--from-config`, and the line is built from the
// Organizer's committed settings with the Worker's conversation id; the flag the Worker was started with is discarded and named. The Organizer's settings with uncommitted
// changes stop it, and the restart itself starts the Worker again with the flags of the settings, while the Organizer's own pane does not change.
#[test]
fn from_config_on_a_worker_pane_is_the_organizers() {
    let Some(pair) = pair("restart-from-config-worker") else {
        return;
    };
    let (worker, p_w, org) = (&pair.worker, &pair.p_w, &pair.org);
    // Failing example: the Worker itself. Passing example next to it: the same pane without the flag.
    let (code, out) = ask(&here(worker), "--resume --from-config --check", "restart");
    assert!(
        code == 1 && out.contains("Worker は自分のペインに --from-config を使えない") && !out.contains("起動の行"),
        "{out}"
    );
    let (code, out) = ask(&here(worker), "--resume --check", "restart");
    assert!(code == 0 && out.contains("--model 'a b#S'"), "{out}");
    let (code, out) = ask(
        &here(worker),
        "--role organizer --resume --from-config --check",
        "restart",
    );
    assert!(
        code == 1 && out.contains("食い違う") && !out.contains("起動の行"),
        "{out}"
    );
    // The Organizer points at it.
    for pointer in ["--worker 2".to_string(), format!("--pane {p_w}")] {
        let (code, out) = pair.ask_org(&format!("{pointer} --resume --from-config --check"));
        let line = launch_line_of(&out);
        assert!(
            code == 0
                && line.starts_with(
                    "AGENT_ROLE=worker claude --model w-model --name 'tree#1-worker' --resume w-1 --append-system-prompt"
                )
                && !line.contains("a b")
                && out.contains(
                    "[launch] の worker_flags から作る（動いているエージェントの argv のフラグ --model 'a b#S' は使わない）"
                ),
            "{pointer}: {out}"
        );
    }
    // Without the flag the same pointer reuses the argv (the behavior does not change).
    let (code, out) = pair.ask_org("--worker 2 --resume --check");
    assert!(
        code == 0 && launch_line_of(&out).contains("--model 'a b#S'") && out.contains("argv から使い回す"),
        "{out}"
    );
    // The restart itself.
    let org_pid = starts(&log_rows(&here(org)))[0].0;
    let (code, out) = pair.ask_org("--worker 2 --resume --from-config");
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(worker), "start", 2));
    assert!(started.len() >= 2, "the Worker does not restart: {out}");
    assert_eq!(
        started[1].2,
        strings(&[
            "--model",
            "w-model",
            "--name",
            "tree#1-worker",
            "--resume",
            "w-1",
            "--append-system-prompt",
            "worker の役割プロンプト tree#1"
        ])
    );
    assert!(alive(org_pid), "restarting the Worker ended the Organizer pane");
    // Uncommitted settings of the Organizer stop it, with the reason that names the flag.
    fs::write(
        org.join(".config/agent-harness.toml"),
        LAUNCH.replace("w-model", "w-model --dangerously-skip-permissions"),
    )
    .unwrap();
    let (code, out) = pair.ask_org("--worker 2 --resume --from-config --check");
    assert!(
        code == 1
            && out.contains("--from-config は [launch] の worker_flags から起動の引数を作るが、")
            && out.contains("commit していない変更")
            && !out.contains("起動の行"),
        "{out}"
    );
}

// A Worker pane started by hand (no `AGENT_ROLE`, no flags of the launcher, a shortened-or-wrong argv) is repaired by the Organizer with `--worker <number> --resume --from-config`:
// the line has the role and the flags of the committed settings, and the conversation id the pane holds (this is the way the notice for a session without a role names). The pane itself cannot
// do it (a Worker may not use `--from-config` on its own pane, and without `AGENT_ROLE` it must pass `--role worker` first, which then stops for the same reason). The same pointer without the flag
// builds from the settings too, since this pane has no argv flags to reuse.
#[test]
fn the_organizer_repairs_a_worker_pane_without_a_role_with_from_config() {
    let Some(pair) = pair("restart-from-config-roleless") else {
        return;
    };
    let (hand, _p_hand) = hand_worker(&pair, "hand", "tree#16", "h-1");
    // Without the flag the pane has no argv flags to reuse, so the settings are read as a fallback (and say so); with the flag they are read because it was asked for, and say that.
    let (code, out) = pair.ask_org("--worker 6 --resume --check");
    assert!(code == 0 && out.contains("使い回すフラグが無いので"), "{out}");
    // The pane itself stops, whichever way it is typed.
    let (code, out) = ask(&here(&hand), "--role worker --resume --from-config --check", "restart");
    assert!(
        code == 1 && out.contains("Worker は自分のペインに --from-config を使えない"),
        "{out}"
    );
    // Failing example: the Organizer's `--from-config`, then the real restart.
    let (code, out) = pair.ask_org("--worker 6 --resume --from-config --check");
    assert!(
        code == 0
            && !out.contains("使い回すフラグが無いので")
            && out.contains("[launch] の worker_flags から作る")
            && launch_line_of(&out).starts_with(
                "AGENT_ROLE=worker claude --model w-model --name 'tree#1-worker' --resume h-1 --append-system-prompt"
            ),
        "{out}"
    );
    let (code, out) = pair.ask_org("--worker 6 --resume --from-config");
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(&hand), "start", 2));
    assert!(
        started.len() >= 2,
        "the Worker pane without a role does not restart: {out}"
    );
    assert_eq!(started[1].1, "worker");
    assert_eq!(
        started[1].2,
        strings(&[
            "--model",
            "w-model",
            "--name",
            "tree#1-worker",
            "--resume",
            "h-1",
            "--append-system-prompt",
            "worker の役割プロンプト tree#1"
        ])
    );
}

// --- Clearing the working directories of a Worker whose task is over (--closed and --new) -------------------

// A Worker whose task is over: `--check` says what would go and deletes nothing; `--closed` deletes only the directory that no running conversation owns and that has no tracked file, and keeps the rest (a tracked file, a
// running conversation, the date form, a person's). A task that is being worked, was sent back after a report, or has no record deletes nothing, and neither does the setting false. `--new` does the same as `--closed`.
#[test]
fn closed_clears_the_directories_of_ended_owners_only_when_the_task_is_over() {
    let Some(closed) = closed("restart-closed-clean") else {
        return;
    };
    let worker = closed.worker.clone();
    // The pane is restarted (`worker_on_close = "restart"`); the clearing after `/clear` is in the tests of `clear` above.
    commit_settings(&closed.org, "[harness]\nworker_on_close = \"restart\"\n");
    make_tmp(&closed, &worker);
    let every = || ALL_TMP.iter().map(ToString::to_string).collect::<Vec<_>>();
    // Failing, task by task: no record, being worked, reported, sent back. Nothing goes, and the output says why.
    for (then, why) in [
        (None, "担当の記録が無い"),
        (Some(vec![]), "担当が作業中"),
        (Some(vec!["reported"]), "報告済み"),
        (Some(vec!["reported", "rejected"]), "作業中"),
    ] {
        if let Some(then) = &then {
            write_task_log(&closed, then);
        }
        let (code, out) = closed.ask_org("--worker 2 --new --check");
        assert!(
            code == 0 && out.contains(why) && out.contains("作業用のディレクトリは消さない"),
            "{why}: {out}"
        );
        assert_eq!(tmp_names(&worker), every(), "{why}");
    }
    // Passing: the task is over. `--check` deletes nothing and names the one directory.
    write_task_log(&closed, &["reported", "accepted"]);
    let (code, out) = closed.ask_org("--worker 2 --closed --check");
    assert!(
        code == 0 && out.contains("--check なので消さない") && out.contains("claude-aaaaaaaa-gone"),
        "{out}"
    );
    assert_eq!(tmp_names(&worker), every(), "--check");
    // The setting false keeps them all, and a committed true goes on.
    commit_settings(
        &closed.org,
        "[harness]\nworker_on_close = \"restart\"\nworker_tmp_clean = false\n",
    );
    let (code, out) = closed.ask_org("--worker 2 --closed");
    assert!(code == 0 && out.contains("worker_tmp_clean = false"), "{out}");
    sleep(Duration::from_secs(DELAY));
    assert_eq!(tmp_names(&worker), every(), "the setting is false");
    commit_settings(
        &closed.org,
        "[harness]\nworker_on_close = \"restart\"\nworker_tmp_clean = true\n",
    );
    let (code, out) = closed.ask_org("--worker 2 --closed");
    assert!(
        code == 0 && out.contains("作業用のディレクトリを消した（1 個）: claude-aaaaaaaa-gone"),
        "{out}"
    );
    assert_eq!(
        tmp_names(&worker),
        [
            "2026-11-13-notes",
            "claude-aaaaaaaa-kept",
            "claude-bbbbbbbb-alive",
            "material"
        ]
    );
    assert!(
        out.contains("claude-aaaaaaaa-kept（git が追跡するファイルを含む）"),
        "{out}"
    );
    assert!(out.contains("claude-bbbbbbbb-alive（持ち主が生きている）"), "{out}");
}

// --- --closed with `clear` ------------------------------------------------------------------------------------------------

/// The screen of Claude Code with its input box as `capture-pane -e -p` shows it, between two rules, with `inside` as its line, under the banner that tells a restarted session has started (the mock draws it once when it starts).
fn input_box(inside: &str) -> String {
    let rule = "\u{1b}[2m────────────────────────────────────────\u{1b}[0m";
    format!("Claude Code v2.1.317\n● done\n{rule}\n{inside}\n{rule}\n  ⏵⏵ auto mode on\n")
}

/// A Worker pane the mock runs in, with the record that says `idle` (`MOCK_STATUS`), the conversation id `id` and the screen `screen`. Returns (the clone, the pane, the pid of the mock).
fn idle_worker(fleet: &Fleet, name: &str, clone: &str, id: &str, screen: &str) -> (PathBuf, String, i64) {
    idle_worker_running(fleet, name, clone, id, screen, "")
}

/// `idle_worker` whose session started with the version `running` (its record has it; an empty string writes none).
fn idle_worker_running(
    fleet: &Fleet,
    name: &str,
    clone: &str,
    id: &str,
    screen: &str,
    running: &str,
) -> (PathBuf, String, i64) {
    let path = fleet.clone_of(clone);
    fs::create_dir_all(here(&path)).unwrap();
    fs::write(here(&path).join("screen"), screen).unwrap();
    let pane = fleet.agent(
        name,
        &path,
        &format!(
            "MOCK_STATUS=idle MOCK_VERSION={running} AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID={id} claude --model w-model{}",
            role_line("worker")
        ),
    );
    let pid = starts(&log_rows(&here(&path)))[0].0;
    (path, pane, pid)
}

/// Writes `status` into the session record of the mock with this pid (the real CLI changes it as the session works).
fn set_status(home: &Path, pid: i64, status: &str) {
    let file = home.join(format!(".claude/sessions/{pid}.json"));
    let mut record: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    record["status"] = status.into();
    record["statusUpdatedAt"] = serde_json::json!(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    );
    fs::write(&file, record.to_string()).unwrap();
}

/// What the mock in `clone` wrote when `/clear` was typed: the lines `<old id> <new id>`.
fn cleared(clone: &Path) -> Vec<String> {
    fs::read_to_string(here(clone).join("cleared"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The conversation id of the Worker of the clear tests, and the first 8 characters of it that a working directory is named with.
const OLD_ID: &str = "ab12cd34-0000-4000-8000-000000000001";

const OLD_PREFIX: &str = "ab12cd34";

// `--closed` with the default (`auto`), for a session that is not known to be behind (the mock writes no version, so it is `clear`'s `/clear`), sends `/clear` to the session of the Worker whose task has ended, and only to that: the same process goes on (no restart, no record on the pane), the conversation id changes, and
// the Organizer's pane does not change. Each failing example (a task not ended: none, being worked, reported) has its passing example next to it (the task done). The settings with `worker_on_close = "clear"` written say the same.
#[test]
fn closed_with_clear_sends_clear_only_when_the_task_has_ended() {
    let Some(fleet) = Fleet::new("restart-clear-sent", "c#1", "", false) else {
        return;
    };
    let home = fleet.server.path().to_path_buf();
    let p_org = fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let (worker, p_w, pid) = idle_worker(&fleet, "w", "c#12", OLD_ID, &input_box("❯\u{a0}"));
    let org_pid = starts(&log_rows(&here(&fleet.org)))[0].0;
    let id = "m-1a1c8d23866-d04b1b1d";
    // Failing example: no task. Nothing is typed, and the exit code is 1.
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert!(
        code == 1 && out.contains("担当が終了していない（担当の記録が無い）") && out.contains("既定の auto"),
        "{out}"
    );
    // Failing example: the task is being worked (assigned), and then reported.
    let (code, out) = record_task(
        &home,
        &fleet.org,
        &format!("tasks assign 656 --worker 2 --record-only {id}"),
    );
    assert_eq!(code, 0, "{out}");
    let (code, out) = fleet.ask_org("--worker 2 --closed --check");
    assert!(code == 1 && out.contains("担当が終了していない（作業中）"), "{out}");
    assert!(cleared(&worker).is_empty());
    // Passing example: the task ended (withdrawn). `--check` says it would send, and types nothing.
    let (code, out) = record_task(&home, &fleet.org, "tasks withdraw 656");
    assert_eq!(code, 0, "{out}");
    let (code, out) = fleet.ask_org("--worker 2 --closed --check");
    assert!(
        code == 0
            && out.contains(&format!("対象のペイン: {p_w}"))
            && out.contains(&format!("会話: {OLD_ID}（状態 idle）"))
            && out.contains(&format!("ペイン {p_w} に /clear を入力し")),
        "{out}"
    );
    assert!(cleared(&worker).is_empty(), "--check typed /clear");
    // The working directories: the one named with the id of the conversation that `/clear` ends goes once it has ended, and the ones that are not of that form stay (a name that is not eight hex digits, one with no owner in it).
    // Before `/clear` the conversation is still running, so `--check` says nothing would go.
    for name in [
        format!("claude-{OLD_PREFIX}-notes"),
        "claude-zzzzzzzz-other".to_string(),
        "2026-11-13-by-hand".to_string(),
    ] {
        fs::create_dir_all(worker.join("tmp").join(&name)).unwrap();
        fs::write(worker.join("tmp").join(&name).join("f.txt"), "x\n").unwrap();
    }
    let (code, out) = fleet.ask_org("--worker 2 --closed --check");
    assert!(code == 0 && out.contains("消す作業用のディレクトリは無い"), "{out}");
    assert!(
        worker.join("tmp").join(format!("claude-{OLD_PREFIX}-notes")).is_dir(),
        "--check deleted the directory"
    );
    // The real one: `/clear` is typed, the conversation id changes, the process and the Organizer's pane stay.
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert!(
        code == 0
            && out.contains(&format!("会話の id が {OLD_ID} から c-"))
            && out.contains(&format!(
                "作業用のディレクトリを消した（1 個）: claude-{OLD_PREFIX}-notes"
            )),
        "{out}"
    );
    assert!(
        !out.contains("プロファイル"),
        "mentioned it although no profile is written: {out}"
    );
    let changes = cleared(&worker);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(changes[0].starts_with(&format!("{OLD_ID} c-{pid}-1")), "{changes:?}");
    sleep(Duration::from_secs(DELAY));
    assert_eq!(
        starts(&log_rows(&here(&worker))).len(),
        1,
        "the Worker restarted in the /clear case"
    );
    assert!(alive(pid));
    assert!(
        fleet.server.record(&p_w).is_none(),
        "wrote a record to the pane in the /clear case"
    );
    assert_eq!(starts(&log_rows(&here(&fleet.org))).len(), 1);
    assert!(alive(org_pid) && !p_org.is_empty());
    assert!(
        !worker.join("tmp").join(format!("claude-{OLD_PREFIX}-notes")).exists(),
        "the directory of the ended conversation remains"
    );
    assert!(worker.join("tmp/claude-zzzzzzzz-other").is_dir() && worker.join("tmp/2026-11-13-by-hand").is_dir());
}

// A restart builds the Worker's flags with the profile of its number, whichever way it gets them: `--new` from `[launch]`, and `--resume` from the argv of the running session (which would bring the value of the earlier launch
// back: the auto restart of `harness watch` is this form). The clone `c#12` of the Organizer's `c#1` is Worker 2, an even number. A Worker of an odd number, for which no profile is written, keeps its argv.
#[test]
fn a_restart_applies_the_profile_of_the_workers_number_whichever_way_it_gets_the_flags() {
    let config = "[launch]\nworker_even_model = \"haiku\"\nworker_even_effort = \"low\"\n";
    let Some(fleet) = Fleet::new("restart-profile", "c#1", config, false) else {
        return;
    };
    let _ = fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let (worker, p_w, _) = idle_worker(&fleet, "w", "c#12", OLD_ID, &input_box("❯\u{a0}"));
    let (_, p_3, _) = idle_worker(&fleet, "w3", "c#13", "w3-id", &input_box("❯\u{a0}"));
    // --new: built from [launch], with the profile (the launch of the Worker 2 was `--model w-model`).
    let (code, out) = fleet.ask_org("--worker 2 --new --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(" --model haiku --effort low "), "{out}");
    assert!(
        out.contains("Worker 2 のプロファイル（model haiku, effort low）を適用する"),
        "{out}"
    );
    // --resume of the pane: the argv's `--model w-model` is replaced, and nothing else is lost.
    let (code, out) = fleet.ask_org(&format!("--pane {p_w} --resume --check"));
    assert_eq!(code, 0, "{out}");
    // The model is replaced in its place, and the effort, which the argv had none of, is appended.
    assert!(
        out.contains(" --model haiku ") && out.contains(" --effort low "),
        "{out}"
    );
    let line = out
        .lines()
        .find(|line| line.starts_with("起動の行: "))
        .unwrap_or_default();
    assert_eq!(line.matches("--model").count(), 1, "{out}");
    assert!(!out.contains("w-model"), "{out}");
    assert!(out.contains("動いているエージェントの argv から使い回す"), "{out}");
    assert!(
        out.contains("Worker 2 のプロファイル（model haiku, effort low）を適用する"),
        "{out}"
    );
    // Failing example: the Worker restarting its own pane reuses its argv and reads no profile (only the Organizer side puts one on a Worker).
    let (code, out) = ask(&here(&worker), "--resume --check", "restart");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(" --model w-model ") && !out.contains("プロファイル") && !out.contains("haiku"),
        "{out}"
    );
    // Passing example: Worker 3 has no odd profile, so its argv is reused as it is.
    let (code, out) = fleet.ask_org(&format!("--pane {p_3} --resume --check"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(" --model w-model ") && !out.contains("プロファイル"),
        "{out}"
    );
}

// When the settings write a profile for the Worker's number, `--closed` puts the session on it after `/clear` took effect: the mock answers `/model` with the picker of the real CLI after `/clear` (`picker-ui.sh`), and what it
// was asked is in `applied`. The cases are in pairs: a picker that is drawn and the values are applied ⇔ one that is not drawn (a warning that names the cause on the screen) ⇔ settings that cannot give a profile (a warning that names the cause in the settings), and
// the exit code stays 0, because `/clear` took effect) ⇔ a change of the user's settings, which is no warning but a failure (exit code 1, the path in the sentence, no advice to apply again).
fn profile_fleet(label: &str, with_picker: bool) -> Option<(Fleet, PathBuf)> {
    profile_fleet_with(
        label,
        with_picker,
        "[launch]\nworker_even_model = \"haiku\"\nworker_even_effort = \"low\"\n",
    )
}

/// `profile_fleet` with the settings the Organizer's clone commits.
fn profile_fleet_with(label: &str, with_picker: bool, config: &str) -> Option<(Fleet, PathBuf)> {
    // The Organizer's `c#1`: Worker 2 (`c#12`) is even (haiku, low). One Worker only, to keep the number of mocks that poll the terminal small: the table is timing sensitive (`/clear` is typed into a mock that reads its line by a
    // short `timeout`), and "the session already has the profile" is a case of `workers.rs`, whose mock runs on the picker from the start.
    let fleet = Fleet::new(label, "c#1", config, false)?;
    let _ = fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let home = fleet.server.path().to_path_buf();
    let (even, _, _) = idle_worker(&fleet, "w", "c#12", OLD_ID, &input_box("❯\u{a0}"));
    let (code, out) = record_task(
        &home,
        &fleet.org,
        "tasks assign 652 --worker 2 --record-only m-1a1c8d23866-d04b1b1d",
    );
    assert_eq!(code, 0, "{out}");
    let (code, out) = record_task(&home, &fleet.org, "tasks withdraw 652");
    assert_eq!(code, 0, "{out}");
    if with_picker {
        fs::write(here(&even).join("picker-ui.sh"), PICKER_UI).unwrap();
    }
    Some((fleet, even))
}

fn applied_in(worker: &Path) -> Vec<String> {
    fs::read_to_string(here(worker).join("applied"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn closed_with_clear_applies_the_profile_after_clear() {
    let Some((fleet, even)) = profile_fleet("restart-clear-profile", true) else {
        return;
    };
    // Passing example: Worker 2 runs on sonnet/high and its profile is haiku/low, so the picker is driven (the mock was asked, and the user's settings are as they were).
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!("会話の id が {OLD_ID} から c-")),
        "/clear did not take effect: {out}"
    );
    assert!(
        out.contains("Worker 2 に設定のプロファイル（model haiku, effort low）を適用した"),
        "{out}"
    );
    assert_eq!(applied_in(&even), ["model=Haiku effort=low"]);
    assert!(
        !here(&even).join("saved").exists(),
        "made the selection that saves the choice as the default"
    );
}

fn clear_warns_when_no_picker_is_drawn() {
    // Warning: the mock draws no picker (no `picker-ui.sh`), so the keys cannot be driven. The sentence names the Worker and the command, and also the cause; the exit code stays 0 because `/clear` took effect.
    let Some((fleet, _)) = profile_fleet("restart-clear-profile-warn", false) else {
        return;
    };
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("警告: Worker 2 に設定のプロファイルを適用できなかった")
            && out.contains("選択画面が表示されなかった")
            && out.contains("中止したときの画面:")
            && out.contains("`harness workers set --worker 2` でもう一度適用する"),
        "{out}"
    );
}

fn clear_warns_when_the_settings_cannot_give_a_profile() {
    // Warning whose cause is the settings: the Organizer's clone has committed a value that is refused (`worker_even_effort = "ultra"`). `--closed` goes on (it reads `[harness]` only) and `/clear` takes effect, and the warning names
    // that cause and what to fix (the settings), and says nothing of `workers set`, which would be refused for the same reason. The picker is drawn here, so a cause of the screen is not the one told and nothing is typed into it.
    // An uncommitted edit never gets this far: `--closed` stops before `/clear` (the table of the refusals above).
    let Some((fleet, even)) = profile_fleet_with(
        "restart-clear-profile-config",
        true,
        "[launch]\nworker_even_effort = \"ultra\"\n",
    ) else {
        return;
    };
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!("会話の id が {OLD_ID} から c-")),
        "/clear did not take effect: {out}"
    );
    assert!(
        out.contains("警告: Worker 2 に設定のプロファイルを適用しなかった")
            && out.contains("worker_even_effort")
            && out.contains("直すのは Organizer の clone の設定")
            && !out.contains("`harness workers set --worker 2`"),
        "{out}"
    );
    assert!(
        applied_in(&even).is_empty(),
        "operated the selection screen although the settings are not certain: {:?}",
        applied_in(&even)
    );
}

fn clear_fails_when_the_users_settings_changed() {
    // Failure: the picker is drawn but the user's settings were written too. It is no warning: exit code 1, the path of the file in the sentence, and no advice to apply again. `/clear` took effect.
    let Some((fleet, even)) = profile_fleet("restart-clear-profile-leak", true) else {
        return;
    };
    fs::write(here(&even).join("leak"), "1").unwrap();
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(&format!("会話の id が {OLD_ID} から c-")),
        "/clear did not take effect: {out}"
    );
    assert!(
        out.contains("ユーザの設定")
            && out.contains("settings.json")
            && out.contains("変わった")
            && !out.contains("もう一度適用する"),
        "{out}"
    );
    assert_eq!(applied_in(&even), ["model=Haiku effort=low"]);
}

fn clear_fails_when_the_screen_stays_open() {
    // Failure: the picker takes neither `s` nor `Escape`, so it is left open. It is no warning: exit code 1, because the next line typed into the pane would be read as keys. `/clear` took effect.
    // The passing example is the warning above (no picker is drawn: the screen is closed, exit code 0).
    let Some((fleet, even)) = profile_fleet("restart-clear-profile-stuck", true) else {
        return;
    };
    fs::write(here(&even).join("no-s"), "1").unwrap();
    fs::write(here(&even).join("stuck"), "1").unwrap();
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(&format!("会話の id が {OLD_ID} から c-")),
        "/clear did not take effect: {out}"
    );
    assert!(
        out.contains("画面が閉じたと確認できない") && out.contains("画面が開いたまま"),
        "{out}"
    );
    assert!(
        !here(&even).join("saved").exists(),
        "made the selection that saves the choice as the default"
    );
}

#[test]
fn closed_with_clear_says_the_cause_when_the_profile_cannot_be_applied_and_fails_when_the_users_settings_changed() {
    // Each scene has a server of its own, so they are run at the same time.
    std::thread::scope(|scope| {
        crate::common::parallel::spawn_named(scope, clear_warns_when_no_picker_is_drawn);
        crate::common::parallel::spawn_named(scope, clear_warns_when_the_settings_cannot_give_a_profile);
        crate::common::parallel::spawn_named(scope, clear_fails_when_the_users_settings_changed);
        crate::common::parallel::spawn_named(scope, clear_fails_when_the_screen_stays_open);
    });
}

// `/clear` is not typed unless the session is `idle`, and not into a box that holds text, and not while a message is pending for it: each is refused with its reason and exit code 1, and nothing reaches the pane
// (a typed `/clear` would be sent to the model with the text, would be answered by the permission dialog's Enter, or would leave the message for a conversation that ended: measured with Claude Code 2.1.323). The
// pane of the same shape that is idle, with an empty box and no message, takes it (the test above).
#[test]
fn closed_with_clear_is_refused_for_a_session_that_is_not_idle_has_a_draft_or_has_a_pending_message() {
    let Some(fleet) = Fleet::new("restart-clear-held", "c#1", "", false) else {
        return;
    };
    let home = fleet.server.path().to_path_buf();
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let (worker, _, pid) = idle_worker(&fleet, "w", "c#12", "w-1", &input_box("❯\u{a0}"));
    let (drafted, _, _) = idle_worker(&fleet, "d", "c#13", "d-1", &input_box("\u{1b}[39m❯\u{a0}half typed"));
    let (empty, _, _) = idle_worker(
        &fleet,
        "e",
        "c#14",
        "e-1",
        &input_box("❯\u{a0}\u{1b}[2mTry \"fix lint\"\u{1b}[0m"),
    );
    for number in [2, 3, 4] {
        let (code, out) = record_task(
            &home,
            &fleet.org,
            &format!("tasks assign {number}56 --worker {number} --record-only m-1a1c8d23866-d04b1b1{number}"),
        );
        assert_eq!(code, 0, "{out}");
        let (code, out) = record_task(&home, &fleet.org, &format!("tasks withdraw {number}56"));
        assert_eq!(code, 0, "{out}");
    }
    // A status that is not idle: busy, waiting (the permission dialog), and shell (a background shell).
    for status in ["busy", "waiting", "shell"] {
        set_status(&home, pid, status);
        let (code, out) = fleet.ask_org("--worker 2 --closed");
        assert!(
            code == 1 && out.contains(&format!("宛先の状態が idle でない（{status}）")),
            "{status}: {out}"
        );
        assert!(cleared(&worker).is_empty(), "{status}: typed /clear");
    }
    set_status(&home, pid, "idle");
    // A box with typed text, and the passing example next to it: an empty box with the dim suggestion the CLI draws after a turn.
    let (code, out) = fleet.ask_org("--worker 3 --closed");
    assert!(code == 1 && out.contains("入力欄に文字がある"), "{out}");
    assert!(
        cleared(&drafted).is_empty(),
        "typed /clear into an input box with unsent text"
    );
    let (code, out) = fleet.ask_org("--worker 4 --closed");
    assert!(code == 0 && out.contains("会話の id が e-1 から c-"), "{out}");
    assert_eq!(cleared(&empty).len(), 1);
    // A message pending for the session: refused, and sent once it is gone.
    let store = home.join(".local/state/agents-harness/messages");
    fs::create_dir_all(&store).unwrap();
    let message = store.join("m-1a1d4b00000-00000001.json");
    fs::write(
        &message,
        r#"{"schema":1,"id":"m-1a1d4b00000-00000001","from":"claude-o-1","to":"claude-w-1","body":"x","sentAt":"2026-11-13T00:00:00.000Z","state":"pending"}"#,
    )
    .unwrap();
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert!(code == 1 && out.contains("保留のメッセージが 1 件ある"), "{out}");
    assert!(
        cleared(&worker).is_empty(),
        "typed /clear although there is a pending message"
    );
    fs::remove_file(&message).unwrap();
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert!(code == 0 && out.contains("会話の id が w-1 から c-"), "{out}");
    assert_eq!(cleared(&worker).len(), 1);
}

// A Codex pane is restarted when the setting says `clear` (its `/new` is not sent), and the setting `restart` restarts a Claude pane as before, while the earlier key alone (true) still does: the
// pane's process ends and a new one starts in the same pane, with no `/clear`. The settings with `restart` and with `none` are in the tests above.
#[test]
fn closed_with_restart_still_restarts_the_claude_pane_and_never_types_clear() {
    let Some(fleet) = Fleet::new("restart-clear-restart", "c#1", "", false) else {
        return;
    };
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let (worker, p_w, pid) = idle_worker(&fleet, "w", "c#12", "w-1", &input_box("❯\u{a0}"));
    commit_settings(&fleet.org, "[harness]\nrestart_worker_on_close = true\n");
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(&worker), "start", 2));
    assert!(
        started.len() >= 2,
        "the Worker does not restart although the setting is restart: {out}"
    );
    assert!(
        cleared(&worker).is_empty(),
        "typed /clear although the setting is restart"
    );
    assert_eq!(fleet.server.record(&p_w).unwrap()["mode"], "new");
    let gone = Instant::now() + common::EVENT_LIMIT;
    while alive(pid) && Instant::now() < gone {
        sleep(Duration::from_millis(20));
    }
    assert!(!alive(pid));
}

// --- --closed with `auto` ---------------------------------------------------------------------------------------------------

/// Writes the installed version of the mock claude (`claude --version` prints it); `None` removes it, so that the installed version cannot be read.
fn install_version(home: &Path, version: Option<&str>) {
    let file = home.join(".mock-claude-version");
    match version {
        Some(version) => fs::write(&file, format!("{version}\n")).unwrap(),
        None => {
            let _ = fs::remove_file(&file);
        }
    }
}

/// Ends the task of Worker `number` (assigned and withdrawn, as recorded), so that `--closed` has something to act on.
fn end_task(home: &Path, fleet: &Fleet, number: u32) {
    let (code, out) = record_task(
        home,
        &fleet.org,
        &format!("tasks assign {number}56 --worker {number} --record-only m-1a1c8d23866-d04b1b1{number}"),
    );
    assert_eq!(code, 0, "{out}");
    let (code, out) = record_task(home, &fleet.org, &format!("tasks withdraw {number}56"));
    assert_eq!(code, 0, "{out}");
}

// With the default (`auto`), `--closed` restarts the pane of a session that runs an older CLI than the installed one, and sends `/clear` to one that does not. `--check` says which of the two, with the two versions it compared,
// and does neither. The failing example (behind: restarted, no `/clear`) has its passing example next to it (the same version: `/clear`, no restart). The versions are ranked as numbers (2.1.9 is older than 2.1.10).
#[test]
fn closed_with_auto_restarts_a_session_behind_the_installed_version_and_clears_one_that_is_not() {
    let Some(fleet) = Fleet::new("restart-auto-behind", "c#1", "", false) else {
        return;
    };
    let home = fleet.server.path().to_path_buf();
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    install_version(&home, Some("2.1.10"));
    let (behind, p_behind, behind_pid) =
        idle_worker_running(&fleet, "b", "c#12", "b-1", &input_box("❯\u{a0}"), "2.1.9");
    let (current, p_current, current_pid) =
        idle_worker_running(&fleet, "c", "c#13", "c-1", &input_box("❯\u{a0}"), "2.1.10");
    for number in [2, 3] {
        end_task(&home, &fleet, number);
    }
    // `--check`: the behind one says restart (the launch line of `--new`), the one with the same version says `/clear`; the two versions are named, and nothing is done.
    let (code, out) = fleet.ask_org("--worker 2 --closed --check");
    assert!(
        code == 0
            && out.contains("設定: ")
            && out.contains("既定の auto")
            && out.contains("claude のバージョン: 動いているもの 2.1.9・インストール済み 2.1.10")
            && out.contains("インストール済みより古いので、ペインを再起動する")
            && out.contains("起動の行")
            && !out.contains("に /clear を入力し"),
        "{out}"
    );
    let (code, out) = fleet.ask_org("--worker 3 --closed --check");
    assert!(
        code == 0
            && out.contains("claude のバージョン: 動いているもの 2.1.10・インストール済み 2.1.10")
            && out.contains("同じなので、ペインは再起動せず、/clear を送る")
            && out.contains(&format!("ペイン {p_current} に /clear を入力し"))
            && !out.contains("起動の行"),
        "{out}"
    );
    assert!(
        cleared(&behind).is_empty() && cleared(&current).is_empty(),
        "--check typed /clear"
    );
    assert!(alive(behind_pid) && alive(current_pid) && fleet.server.record(&p_behind).is_none());
    // The real ones. The session with the same version gets `/clear` and goes on as the same process.
    let (code, out) = fleet.ask_org("--worker 3 --closed");
    assert!(code == 0 && out.contains("会話の id が c-1 から c-"), "{out}");
    assert_eq!(cleared(&current).len(), 1);
    assert!(alive(current_pid) && fleet.server.record(&p_current).is_none());
    // The session that is behind is restarted in the same pane (a new process, the record of `--new`), and no `/clear` is typed.
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 0, "{out}");
    let started = starts(&wait_for(&here(&behind), "start", 2));
    assert!(
        started.len() >= 2,
        "the Worker does not restart although it is behind: {out}"
    );
    assert!(cleared(&behind).is_empty(), "typed /clear although it restarts");
    assert_eq!(fleet.server.record(&p_behind).unwrap()["mode"], "new");
    let gone = Instant::now() + common::EVENT_LIMIT;
    while alive(behind_pid) && Instant::now() < gone {
        sleep(Duration::from_millis(20));
    }
    assert!(!alive(behind_pid));
}

// With `auto`, a session whose lateness cannot be decided is sent `/clear`, not restarted: the installed version cannot be read, the session's own version is not in its record, the session runs a newer version than
// the installed one. Each says that it cannot be decided, and nothing restarts.
#[test]
fn closed_with_auto_clears_when_the_lateness_cannot_be_decided() {
    let Some(fleet) = Fleet::new("restart-auto-unjudged", "c#1", "", false) else {
        return;
    };
    let home = fleet.server.path().to_path_buf();
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    // (the version the session started with, the installed version), for the Workers 2, 3 and 4. A version that cannot be ranked (`nightly`) is in the table of `auto_choice`.
    let rows: [(&str, Option<&str>); 3] = [("2.1.9", None), ("", Some("2.1.10")), ("2.1.11", Some("2.1.10"))];
    let mut workers = Vec::new();
    for (index, (running, _)) in rows.iter().enumerate() {
        let number = u32::try_from(index).unwrap() + 2;
        let (path, _, pid) = idle_worker_running(
            &fleet,
            &format!("w{number}"),
            &format!("c#1{number}"),
            &format!("u-{number}"),
            &input_box("❯\u{a0}"),
            running,
        );
        end_task(&home, &fleet, number);
        workers.push((number, path, pid));
    }
    for ((number, path, pid), (running, installed)) in workers.iter().zip(rows) {
        install_version(&home, installed);
        let (code, out) = fleet.ask_org(&format!("--worker {number} --closed"));
        assert!(
            code == 0
                && out.contains("古いかを判定できない")
                && out.contains("古くないとみなして /clear を送る")
                && !out.contains("起動の行")
                && out.contains("会話の id が u-"),
            "{running:?} {installed:?}: {out}"
        );
        assert_eq!(cleared(path).len(), 1, "{running:?} {installed:?}");
        assert!(alive(*pid), "{running:?} {installed:?}: restarted in the /clear case");
    }
}

// The written words decide over the versions: `clear` sends `/clear` to a session that is behind (and reads no version), `restart` restarts one that is not behind, `auto` written is the default. The earlier key alone
// (`restart_worker_on_close`) reads true as `restart` and false as `none`, whatever the versions are.
#[test]
fn the_written_worker_on_close_decides_over_the_versions() {
    let Some(fleet) = Fleet::new("restart-auto-written", "c#1", "", false) else {
        return;
    };
    let home = fleet.server.path().to_path_buf();
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    install_version(&home, Some("2.1.10"));
    // Worker 2 is behind and worker 3 is not.
    idle_worker_running(&fleet, "b", "c#12", "b-1", &input_box("❯\u{a0}"), "2.1.9");
    idle_worker_running(&fleet, "c", "c#13", "c-1", &input_box("❯\u{a0}"), "2.1.10");
    for number in [2, 3] {
        end_task(&home, &fleet, number);
    }
    // (the settings, the worker, whether the output has the versions line, the line that the output has instead, and one that it has not)
    let table: [(&str, &str, bool, &str, &str); 6] = [
        (
            "[harness]\nworker_on_close = \"clear\"\n",
            "2",
            false,
            "に /clear を入力し",
            "起動の行",
        ),
        (
            "[harness]\nworker_on_close = \"restart\"\n",
            "3",
            false,
            "起動の行",
            "に /clear を入力し",
        ),
        (
            "[harness]\nworker_on_close = \"auto\"\n",
            "2",
            true,
            "インストール済みより古いので、ペインを再起動する",
            "に /clear を入力し",
        ),
        (
            "[harness]\nworker_on_close = \"auto\"\n",
            "3",
            true,
            "同じなので、ペインは再起動せず、/clear を送る",
            "起動の行",
        ),
        (
            "[harness]\nrestart_worker_on_close = true\n",
            "3",
            false,
            "起動の行",
            "に /clear を入力し",
        ),
        (
            "[harness]\nrestart_worker_on_close = false\n",
            "2",
            false,
            "none なので、対象のペインには何もしない",
            "起動の行",
        ),
    ];
    let mut committed = "";
    for (settings, number, versions, has, lacks) in table {
        // The same settings twice in a row are one commit (an empty commit fails).
        if settings != committed {
            commit_settings(&fleet.org, settings);
            committed = settings;
        }
        let (code, out) = fleet.ask_org(&format!("--worker {number} --closed --check"));
        let found = out.contains("のバージョン: 動いているもの");
        assert!(
            code == 0 && found == versions && out.contains(has) && !out.contains(lacks),
            "{settings} worker {number}: {out}"
        );
    }
}

// With `auto`, a restart goes through the same gate as `/clear` (the task ended, the session idle, the input box empty, no message pending): the value is the same whatever the versions are, so when `--closed` may be typed does
// not depend on them. A session that is behind is refused, with the reason and exit code 1 and nothing restarted, while its task is not ended (none, being worked) and while its input box holds text; once the task has ended it is restarted. Next to
// them, `restart` written is as it was: it restarts a session behind whose task has not ended.
#[test]
fn closed_with_auto_restarts_a_session_behind_only_through_the_gate_of_clear() {
    let Some(fleet) = Fleet::new("restart-auto-gate", "c#1", "", false) else {
        return;
    };
    let home = fleet.server.path().to_path_buf();
    fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    install_version(&home, Some("2.1.10"));
    let (worker, p_w, pid) = idle_worker_running(&fleet, "w", "c#12", "w-1", &input_box("❯\u{a0}"), "2.1.9");
    let (drafted, _, d_pid) = idle_worker_running(
        &fleet,
        "d",
        "c#13",
        "d-1",
        &input_box("\u{1b}[39m❯\u{a0}half typed"),
        "2.1.9",
    );
    let (loose, p_l, _) = idle_worker_running(&fleet, "l", "c#14", "l-1", &input_box("❯\u{a0}"), "2.1.9");
    // Failing examples: no task, and a task being worked. Each says why and restarts nothing, with `--check` and without.
    for (stage, assign) in [
        ("担当が終了していない（担当の記録が無い）", true),
        ("担当が終了していない（作業中）", false),
    ] {
        for args in ["--worker 2 --closed --check", "--worker 2 --closed"] {
            let (code, out) = fleet.ask_org(args);
            assert!(
                code == 1
                    && out.contains("インストール済みより古いので、ペインを再起動する")
                    && out.contains("ペインを再起動しない")
                    && out.contains(stage)
                    && !out.contains("起動の行"),
                "{stage} {args}: {out}"
            );
        }
        assert!(alive(pid) && fleet.server.record(&p_w).is_none() && starts(&log_rows(&here(&worker))).len() == 1);
        if assign {
            let (code, out) = record_task(
                &home,
                &fleet.org,
                "tasks assign 256 --worker 2 --record-only m-1a1c8d23866-d04b1b12",
            );
            assert_eq!(code, 0, "{out}");
        }
    }
    // A box with typed text, with its task ended: refused too.
    end_task(&home, &fleet, 3);
    let (code, out) = fleet.ask_org("--worker 3 --closed");
    assert!(
        code == 1 && out.contains("入力欄に文字がある") && !out.contains("起動の行"),
        "{out}"
    );
    assert!(alive(d_pid) && starts(&log_rows(&here(&drafted))).len() == 1);
    // Passing example: the task of worker 2 ended (withdrawn). `--check` plans the restart, and the real one restarts it in the same pane, with no `/clear`.
    let (code, out) = record_task(&home, &fleet.org, "tasks withdraw 256");
    assert_eq!(code, 0, "{out}");
    let (code, out) = fleet.ask_org("--worker 2 --closed --check");
    assert!(code == 0 && out.contains("起動の行"), "{out}");
    let (code, out) = fleet.ask_org("--worker 2 --closed");
    assert_eq!(code, 0, "{out}");
    assert!(starts(&wait_for(&here(&worker), "start", 2)).len() >= 2, "{out}");
    assert!(cleared(&worker).is_empty());
    assert_eq!(fleet.server.record(&p_w).unwrap()["mode"], "new");
    // `restart` written is as it was: worker 4 has no task and is restarted.
    commit_settings(&fleet.org, "[harness]\nworker_on_close = \"restart\"\n");
    let (code, out) = fleet.ask_org("--worker 4 --closed");
    assert_eq!(code, 0, "{out}");
    assert!(starts(&wait_for(&here(&loose), "start", 2)).len() >= 2, "{out}");
    assert_eq!(fleet.server.record(&p_l).unwrap()["mode"], "new");
}

/// The launch line and the tmux sequence of a plan (`起動の行:` and `tmux:` of the output), with what changes from run to run (the clone's path, the agent's pid, the two clocks of the record)
/// replaced by fixed words. The clone's path is written in the sequence with `#` doubled, so both forms are replaced.
fn plan_lines(out: &str, root: &Path, pid: i64) -> (String, String) {
    let root = root.display().to_string();
    let fixed = |text: &str| {
        let mut text = text
            .replace(&root.replace('#', "##"), "<root>")
            .replace(&root, "<root>")
            .replace(&format!("\"pid\":{pid},"), "\"pid\":<pid>,");
        for key in ["\"requested\":", "\"requested_boot\":"] {
            let start = text.find(key).expect(key) + key.len();
            let end = start
                + text[start..]
                    .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
                    .unwrap();
            text.replace_range(start..end, "<time>");
        }
        text
    };
    let line_of = |prefix: &str| {
        out.lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("{prefix} is not in the output: {out}"))
            .to_string()
    };
    (line_of("起動の行: "), fixed(&line_of("tmux: ")))
}

// What the restart of a pane builds, whole, for fixed inputs, through each of the two restart paths of this command (the own pane and another pane, which an Organizer restarts): the launch line, and the tmux
// sequence with the record in it. The path and the clocks are replaced by fixed words (`plan_lines`). Both paths build the same way (the flags, the line, the record, the sequence), so the table
// pins what a path must still build when the building is shared. The dashboard's path is pinned in `watch/cli/session_actions.rs`.
#[test]
fn the_plan_of_each_path_builds_the_whole_line_and_sequence_for_fixed_inputs() {
    let Some(pair) = pair("restart-whole") else {
        return;
    };
    let (worker, p_w) = (&pair.worker, &pair.p_w);
    let pid = starts(&log_rows(&here(worker)))[0].0;
    // The tail the paths share after the record: the option set on the pane, the respawn in the root, the line typed and Enter.
    let sequence = |delay: u32, record: &str, line: &str| {
        format!(
            "tmux run-shell -b -d {delay} -C -t {p_w} 'set-option -p -t {p_w} @agents-harness-restart '\"'\"'{record}'\"'\"' ; respawn-pane -k -t {p_w} -c '\"'\"'<root>'\"'\"' ; send-keys -t {p_w} -l '\"'\"'{line}'\"'\"' ; send-keys -t {p_w} Enter'"
        )
    };
    let by = r#","by_pane":"%0","by_role":"organizer","by_session":"o-1""#;
    let resume_line = r#"AGENT_ROLE=worker claude --model 'a b#S' --resume w-1 --append-system-prompt "$(cat .agents/harness/prompts/worker.md)""#;
    let resume_typed = r#"AGENT_ROLE=worker claude --model '"'"'"'"'"'"'"'"'a b##S'"'"'"'"'"'"'"'"' --resume w-1 --append-system-prompt "$(cat .agents/harness/prompts/worker.md)""#;
    let record = |mode: &str, delay: u32, by: &str| {
        format!(
            r#"{{"mode":"{mode}","requested":<time>,"delay":{delay},"previous":"w-1","pid":<pid>,"root":"<root>","role":"worker","requested_boot":<time>{by}}}"#
        )
    };
    // The own pane: `--resume` keeps the conversation, `--new` does not; both reuse the running argv, wait 2 seconds, and carry no `by_*`.
    let (_, out) = ask(&here(worker), "--resume --check", "restart");
    assert_eq!(
        plan_lines(&out, worker, pid),
        (
            resume_line.to_string(),
            sequence(2, &record("resume", 2, ""), resume_typed)
        ),
        "{out}"
    );
    let (_, out) = ask(&here(worker), "--new --check", "restart");
    let new_line =
        r#"AGENT_ROLE=worker claude --model 'a b#S' --append-system-prompt "$(cat .agents/harness/prompts/worker.md)""#;
    let new_typed = r#"AGENT_ROLE=worker claude --model '"'"'"'"'"'"'"'"'a b##S'"'"'"'"'"'"'"'"' --append-system-prompt "$(cat .agents/harness/prompts/worker.md)""#;
    assert_eq!(
        plan_lines(&out, worker, pid),
        (new_line.to_string(), sequence(2, &record("new", 2, ""), new_typed)),
        "{out}"
    );
    // Another pane, restarted by the Organizer: no delay, and the record names the Organizer's pane, role and session. `--resume` reuses the target's argv, `--new` builds from `[launch]`.
    let (_, out) = pair.ask_org(&format!("--pane {p_w} --resume --check"));
    assert_eq!(
        plan_lines(&out, worker, pid),
        (
            resume_line.to_string(),
            sequence(0, &record("resume", 0, by), resume_typed)
        ),
        "{out}"
    );
    let (_, out) = pair.ask_org("--worker 2 --new --check");
    let config_line = r#"AGENT_ROLE=worker claude --model w-model --name 'tree#1-worker' --append-system-prompt "$(cat .agents/harness/prompts/worker.md)""#;
    // The `#` of the clone's name is doubled in the sequence (written with a placeholder so the line does not read as a reference to an Issue number).
    let config_typed = r#"AGENT_ROLE=worker claude --model w-model --name '"'"'"'"'"'"'"'"'tree<h>1-worker'"'"'"'"'"'"'"'"' --append-system-prompt "$(cat .agents/harness/prompts/worker.md)""#.replace("<h>", "##");
    assert_eq!(
        plan_lines(&out, worker, pid),
        (
            config_line.to_string(),
            sequence(0, &record("new", 0, by), &config_typed)
        ),
        "{out}"
    );
}
