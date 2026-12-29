//! What the dashboard does to an agent session: stop it, or restart it in its tmux pane. Each is a function that returns what happened as steps (the screen turns them into events), so it runs on a thread and
//! never touches the terminal.
//!
//! **A restart goes through the harness's own mechanism** (`crate::restart`), not through a second one: the pane is handed to tmux as `respawn-pane -k`, then a fresh interactive shell, then the launch line typed in
//! (`restart::assemble`, `restart::record::tmux_args`). The session is stopped, the pane returns to a shell, and the resume line is typed, all in one sequence the tmux server runs, and a record is left on the pane.
//! Two differences from `harness restart` run by an agent, both on purpose (→ docs/watch-design.md#セッションの再起動と停止):
//!
//! - Who ran it. The dashboard is a tool the user types at, so the rule "stop unless the side that ran it is an Organizer" is not applied (a user's instruction at the pane is the user's judgement about that operation). The rule for
//!   `harness restart` run by an agent is unchanged: this module does not call `restart::main`.
//! - The launch line. A pane the launcher or `restart` started (its process has `AGENT_ROLE`) reuses the running argv, as before. Any other session (one started by hand) gets `claude --resume <id>` /
//!   `codex resume <id>`. The record says the restart came from the dashboard (`by_role` is `dashboard`), and `harness restart --status` shows it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::launch::role_rel;
use crate::launch_flags::{Basis, Build, organizer_root};
use crate::launch_line::for_clone;
use crate::msg;
use crate::process::git::toplevel;
use crate::process::tmux::Tmux;
use crate::restart::assemble;
use crate::role::WORKER;
use crate::watch::core::ps::ancestor_chain;
use crate::watch::core::sessions::claude::is_claude_command;
use crate::watch::core::sessions::codex::invocation::is_codex_terminal_command;
use crate::watch::core::sessions::unrecorded::is_interactive_claude_command;
use crate::watch::core::tmux_panes::restartable_pane;
use crate::watch::core::types::{event::Mark, session::AgentSessionRow};
use crate::watch::io::processes::{PsReader, SIGTERM, is_signalable, proc_cmdline, send_signal, wait_gone};
use crate::watch::io::tmux::pane_now;

/// How long to wait for a session to finish after SIGTERM. If it will not, it is **left running**. Escalating to SIGKILL is wrong here: there is a person at that terminal, and a stop that failed leaving the session alive
/// beats one that took their work with it.
const SESSION_EXIT_TIMEOUT: Duration = Duration::from_secs(20);

/// The word the record puts in `by_role` for a restart from the dashboard, and the `by_pane` stand-in when the dashboard does not run in a tmux pane.
const BY_DASHBOARD: &str = "dashboard";

/// The word the record puts in `by_role` for a restart the watcher decided by itself (`watch::cli::auto_restart`).
pub const BY_WATCH: &str = "watch";

/// One step of an action, for the event log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub mark: Mark,
    pub text: String,
}

/// What an action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub ok: bool,
    pub steps: Vec<Step>,
}

impl Outcome {
    fn new() -> Outcome {
        Outcome {
            ok: false,
            steps: Vec::new(),
        }
    }

    fn step(&mut self, mark: Mark, text: String) {
        self.steps.push(Step { mark, text });
    }

    fn failed(mut self, text: String) -> Outcome {
        self.step(Mark::Error, text);
        self
    }
}

/// Checks that `row` is still the session it was when the row was read, and not the one the watcher runs under: the pid is ours to signal, the process is a CLI of the row's kind, and it is not an ancestor of this process.
/// Returns the reason when it is not.
fn check_session(row: &AgentSessionRow, procs: &[crate::watch::core::ps::ProcInfo]) -> Result<(), String> {
    let own: Vec<u32> = ancestor_chain(procs, std::process::id());
    if own.contains(&row.pid) {
        return Err(msg!(
            "sessions.action.self",
            "pid {pid} は、この watch を実行しているセッションなので操作しない",
            pid = row.pid
        ));
    }
    let command = procs
        .iter()
        .find(|proc| proc.pid == row.pid)
        .map(|proc| proc.command.as_str());
    let same_kind = command.is_some_and(|command| match row.agent.as_str() {
        "codex" => is_codex_terminal_command(command),
        _ => is_claude_command(command) || is_interactive_claude_command(command),
    });
    if !is_signalable(row.pid) || !same_kind {
        return Err(msg!(
            "sessions.action.gone",
            "pid {pid} は、もう {agent} のセッションではない（終了したか、pid が別のプロセスに割り当てられた）",
            pid = row.pid,
            agent = row.agent
        ));
    }
    Ok(())
}

/// Stops a session: SIGTERM, then up to 20 seconds of waiting. A session that will not go is left running.
pub fn stop_session(row: &AgentSessionRow) -> Outcome {
    let mut outcome = Outcome::new();
    let snapshot = PsReader::new().snapshot();
    if let Err(reason) = check_session(row, &snapshot.procs) {
        return outcome.failed(reason);
    }
    outcome.step(
        Mark::Step,
        msg!(
            "sessions.action.stop_step",
            "pid {pid} に SIGTERM を送る",
            pid = row.pid
        ),
    );
    send_signal(row.pid, SIGTERM);
    if !wait_gone(row.pid, SESSION_EXIT_TIMEOUT) {
        return outcome.failed(msg!(
            "sessions.action.stop_still",
            "pid {pid} が SIGTERM の後も {seconds} 秒動いている（SIGKILL は送らない。ターミナルの前に人がいる）",
            pid = row.pid,
            seconds = SESSION_EXIT_TIMEOUT.as_secs()
        ));
    }
    outcome.step(
        Mark::Step,
        msg!("sessions.action.stopped", "pid {pid} が終了した", pid = row.pid),
    );
    outcome.ok = true;
    outcome
}

/// What a restart will type, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    /// The line typed into the new shell.
    pub line: String,
    /// The working directory the pane restarts in.
    pub root: PathBuf,
    /// Where the flags came from, for the log.
    pub source: String,
}

/// A role is a word, because it becomes part of a path (`<prompts>/<role>.md`).
fn is_role_word(role: &str) -> bool {
    !role.is_empty()
        && role
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The launch line for `row`, chosen by where the session came from. `argv` is the running process's argv (read by the caller, so this is a table).
///
/// - It has `AGENT_ROLE` (the launcher or `restart` started it): the running argv is reused, with the role prompt of the git root of its cwd, exactly as `harness restart --resume` does.
/// - It has none (started by hand): the row's own resume line (`claude --resume <id>` / `codex resume <id>`), in its cwd.
///
/// Either way the conversation id must be known, because the dashboard always continues the conversation.
fn launch_for(row: &AgentSessionRow, argv: &[String]) -> Result<Launch, String> {
    let Some(session) = row.session_id.as_deref().filter(|session| !session.is_empty()) else {
        return Err(msg!(
            "sessions.action.no_id",
            "pid {pid} の会話の id が分からない（再起動しない）",
            pid = row.pid
        ));
    };
    let cwd = Path::new(&row.cwd);
    if let Some(role) = row.role.as_deref() {
        if !is_role_word(role) {
            return Err(msg!(
                "sessions.action.bad_role",
                "pid {pid} の役割（{role}）が名前として使えない",
                pid = row.pid,
                role = role
            ));
        }
        let Some(root) = toplevel(cwd) else {
            return Err(msg!(
                "sessions.action.not_git",
                "pid {pid} の作業ディレクトリ（{cwd}）が git の clone でない",
                pid = row.pid,
                cwd = row.cwd
            ));
        };
        let role_file = role_rel(role, &root);
        if !root.join(&role_file).is_file() {
            return Err(msg!(
                "sessions.action.no_role_file",
                "役割プロンプトが無い: {path}",
                path = root.join(&role_file).display()
            ));
        }
        let reused = assemble::flags(
            argv,
            &Build {
                agent: &row.agent,
                role,
                org_root: &organizer_root(role, &root),
                root: &root,
                basis: Basis::ArgvFirst,
                worker: (role == WORKER)
                    .then(|| crate::launch::profile::number_in(&organizer_root(role, &root), &root))
                    .flatten(),
            },
        )?;
        Ok(Launch {
            line: for_clone(role, &reused.list, session, &role_file, &row.agent, &root),
            root,
            source: reused.source,
        })
    } else {
        let Some(line) = row.resume.clone() else {
            return Err(msg!(
                "sessions.action.no_resume",
                "pid {pid} は resume できない（会話の記録が無い）。再起動しない",
                pid = row.pid
            ));
        };
        if !cwd.is_dir() {
            return Err(msg!(
                "sessions.action.no_cwd",
                "pid {pid} の作業ディレクトリ（{cwd}）が無い",
                pid = row.pid,
                cwd = row.cwd
            ));
        }
        Ok(Launch {
            line,
            root: cwd.to_path_buf(),
            source: msg!(
                "sessions.action.source_resume",
                "手動で開始したセッションなので、会話の id で続ける行を使う"
            ),
        })
    }
}

/// Restarts a session in its tmux pane, continuing the conversation.
///
/// Checked first, all of it before anything is stopped: the row has a pane and the pane still exists; the pane survives the session ending (`restartable_pane` on a fresh `ps`); the session is not the one the watcher runs under; and a launch line can be built.
/// Then the sequence goes to tmux with the record (the origin: `by_role` is `dashboard`, `by_pane` is the pane the dashboard runs in, or `dashboard` when it is not in tmux).
pub fn restart_session(row: &AgentSessionRow, tmux: &Tmux, watcher_pane: Option<&str>) -> Outcome {
    restart_session_by(row, tmux, watcher_pane, BY_DASHBOARD)
}

/// The same restart, with the record naming `by` as the side that decided it: `BY_DASHBOARD` for a verb a person typed, `BY_WATCH` for the watcher's own pass. `by` is also the `by_pane` stand-in when
/// the watcher does not run in a tmux pane.
pub fn restart_session_by(row: &AgentSessionRow, tmux: &Tmux, watcher_pane: Option<&str>, by: &str) -> Outcome {
    let mut outcome = Outcome::new();
    let Some(pane_id) = row.pane.as_deref() else {
        return outcome.failed(msg!(
            "sessions.action.no_pane",
            "pid {pid} は、再起動できる tmux のペインに居ない（再起動しない）",
            pid = row.pid
        ));
    };
    let pane = match pane_now(tmux, pane_id) {
        Ok(Some(pane)) => pane,
        Ok(None) => {
            return outcome.failed(msg!(
                "sessions.action.pane_gone",
                "tmux のペイン {pane} が無い（再起動しない）",
                pane = pane_id
            ));
        }
        Err(unanswered) => return outcome.failed(unanswered.into()),
    };
    let snapshot = PsReader::new().snapshot();
    if let Err(reason) = check_session(row, &snapshot.procs) {
        return outcome.failed(reason);
    }
    if restartable_pane(std::slice::from_ref(&pane), &snapshot.procs, row.pid).is_none() {
        return outcome.failed(msg!(
            "sessions.action.would_close",
            "ペイン {pane} は、pid {pid} を停止すると閉じる（再起動しない）",
            pane = pane_id,
            pid = row.pid
        ));
    }
    let argv = proc_cmdline(row.pid);
    let launch = match launch_for(row, &argv) {
        Ok(launch) => launch,
        Err(reason) => return outcome.failed(reason),
    };
    let by_pane = watcher_pane.filter(|pane| !pane.is_empty()).unwrap_or(by);
    let previous = row.session_id.as_deref().unwrap_or_default();
    // Not known is not "starts no agent".
    let pane_start = match tmux.pane_start_command(pane_id) {
        Ok(pane_start) => pane_start,
        Err(unanswered) => return outcome.failed(unanswered.into()),
    };
    let command = match (assemble::Sequence {
        pane: pane_id,
        root: &launch.root,
        line: &launch.line,
        mode: "resume",
        previous,
        pid: i64::from(row.pid),
        role: row.role.as_deref().unwrap_or_default(),
        delay: 0,
        requested: crate::clock::now(),
        requested_boot: crate::clock::boot_now(),
        by: Some(assemble::By {
            pane: by_pane,
            role: by,
            session: "",
        }),
        pane_start: pane_start.as_deref(),
    })
    .command()
    {
        Ok(command) => command,
        Err(reason) => return outcome.failed(reason),
    };
    outcome.step(
        Mark::Step,
        msg!(
            "sessions.action.restart_step",
            "ペイン {pane} の {agent}（pid {pid}）を再起動する: {line}",
            pane = pane_id,
            agent = row.agent,
            pid = row.pid,
            line = launch.line
        ),
    );
    outcome.step(Mark::Info, launch.source.clone());
    if let Err(reason) = tmux.send(&command) {
        return outcome.failed(reason.to_string());
    }
    outcome.step(
        Mark::Step,
        msg!(
            "sessions.action.restarted",
            "ペイン {pane} を再起動した（再起動した側は harness restart --status で確認できる）",
            pane = pane_id
        ),
    );
    outcome.ok = true;
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::restart::record;
    use crate::tempdir::TempDir;
    use crate::test_watchdog::{Lifeline, Mocks, note_panes, watch};
    use crate::watch::core::sessions::claude::{RowExtra, to_session_row};
    use crate::watch::io::sessions::SessionsReader;
    use crate::watch::io::tmux::tmux as dashboard_tmux;
    use std::fs;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    fn row(pid: u32, change: impl FnOnce(&mut AgentSessionRow)) -> AgentSessionRow {
        let mut record = crate::test_support::session_record();
        record.pid = pid;
        record.session_id = "sid-1".to_string();
        record.cwd = "/nonexistent-work".to_string();
        let mut row = to_session_row(&record, 0, RowExtra::default());
        change(&mut row);
        row
    }

    fn git_tree(dir: &TempDir, with_role_file: bool) -> PathBuf {
        let root = dir.path.join("tree");
        fs::create_dir_all(root.join(".agents/harness/prompts")).unwrap();
        if with_role_file {
            fs::write(root.join(".agents/harness/prompts/worker.md"), "role\n").unwrap();
        }
        let done = Command::new("git")
            .args(["init", "-q"])
            .arg(&root)
            .output()
            .expect("git");
        assert!(done.status.success());
        root.canonicalize().unwrap()
    }

    #[test]
    fn the_launch_line_follows_where_the_session_came_from() {
        let dir = TempDir::new("actions-launch").expect("a directory");
        let root = git_tree(&dir, true);
        let argv: Vec<String> = [
            "claude",
            "--model",
            "m",
            "--resume",
            "old",
            "--append-system-prompt",
            "old prompt",
        ]
        .iter()
        .map(|arg| (*arg).to_string())
        .collect();
        // A pane the launcher started (it has a role): the running flags are reused, the old resume and prompt flags are dropped and put back, and the role prompt of the git root is read.
        let with_role = row(10, |row| {
            row.cwd = root.display().to_string();
            row.role = Some("worker".to_string());
            row.resume = Some("claude --resume sid-1".to_string());
        });
        let launch = launch_for(&with_role, &argv).expect("a launch");
        assert_eq!(launch.root, root);
        assert!(
            launch
                .line
                .starts_with("AGENT_ROLE=worker claude --model m --resume sid-1 --append-system-prompt "),
            "{}",
            launch.line
        );
        assert!(
            launch.line.contains(".agents/harness/prompts/worker.md"),
            "{}",
            launch.line
        );
        assert!(!launch.line.contains("old"), "{}", launch.line);
        // A session started by hand (no role): the resume line, in its cwd. The argv is not used.
        let by_hand = row(11, |row| {
            row.cwd = root.display().to_string();
            row.resume = Some("claude --resume sid-1".to_string());
        });
        let launch = launch_for(&by_hand, &argv).expect("a launch");
        assert_eq!(
            (launch.line.as_str(), launch.root.clone()),
            ("claude --resume sid-1", root.clone())
        );
        let codex = row(12, |row| {
            row.agent = "codex".to_string();
            row.cwd = root.display().to_string();
            row.resume = Some("codex resume sid-1".to_string());
        });
        assert_eq!(launch_for(&codex, &[]).expect("a launch").line, "codex resume sid-1");
    }

    #[test]
    fn what_cannot_be_continued_is_refused_with_a_reason() {
        let dir = TempDir::new("actions-refuse").expect("a directory");
        let root = git_tree(&dir, true);
        let bare = TempDir::new("actions-bare").expect("a directory");
        let cwd = root.display().to_string();
        // Failing examples, each with the reason it cannot be continued: no conversation id, no resume line (no transcript), a cwd that is gone, a role that is not a word, a cwd that is not a git clone, and a
        // role prompt that is missing.
        let no_role_file = git_tree(&TempDir::new("actions-norole").expect("a directory"), false);
        let cases: Vec<(&str, AgentSessionRow)> = vec![
            (
                "no id",
                row(1, |row| {
                    row.session_id = None;
                    row.cwd = cwd.clone();
                    row.resume = Some("x".to_string());
                }),
            ),
            (
                "no resume line",
                row(2, |row| {
                    row.cwd = cwd.clone();
                }),
            ),
            (
                "cwd gone",
                row(3, |row| {
                    row.resume = Some("x".to_string());
                }),
            ),
            (
                "role not a word",
                row(4, |row| {
                    row.cwd = cwd.clone();
                    row.role = Some("a/b".to_string());
                }),
            ),
            (
                "not a git clone",
                row(5, |row| {
                    row.cwd = bare.path.display().to_string();
                    row.role = Some("worker".to_string());
                }),
            ),
            (
                "no role file",
                row(6, |row| {
                    row.cwd = no_role_file.display().to_string();
                    row.role = Some("worker".to_string());
                }),
            ),
        ];
        for (name, case) in cases {
            let refused = launch_for(&case, &["claude".to_string()]);
            assert!(refused.is_err(), "{name}: {refused:?}");
        }
    }

    #[test]
    fn the_session_the_watcher_runs_under_is_never_touched() {
        // Failing example: this very test process (an ancestor of itself) is refused for both actions, and is still running afterwards.
        let me = row(std::process::id(), |_| {});
        let stopped = stop_session(&me);
        assert!(
            !stopped.ok && stopped.steps.iter().all(|step| step.mark == Mark::Error),
            "{stopped:?}"
        );
        let restarted = restart_session(&me, &dashboard_tmux(), None);
        assert!(!restarted.ok);
        assert!(crate::watch::io::processes::is_alive(std::process::id()));
        // A restart of a session that has no pane is refused before anything is asked of tmux.
        let outside = restart_session(&row(std::process::id(), |_| {}), &dashboard_tmux(), None);
        assert!(!outside.ok && outside.steps.len() == 1);
    }

    fn fake_agent(dir: &TempDir, body: &str) -> PathBuf {
        let bin = dir.path.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let script = bin.join("claude");
        crate::process::test_exec::write_exec(&script, &format!("#!/bin/sh\n{body}\n"));
        script
    }

    fn ps_works() -> bool {
        crate::process::timed::run(Path::new("ps"), &["-A", "-o", "pid="], Path::new("."), 5).is_ok()
    }

    #[test]
    fn a_session_is_stopped_with_sigterm_and_a_pid_that_is_not_a_session_is_not() {
        if !ps_works() || !Path::new("/proc/self/stat").is_file() {
            return;
        }
        let dir = TempDir::new("actions-stop").expect("a directory");
        // The loop is bounded: if the test run is killed before the stop below, the fake agent ends by itself instead of staying without a parent.
        let script = fake_agent(&dir, "n=0; while [ $n -lt 600 ]; do sleep 1; n=$((n+1)); done");
        // A script written a moment ago can be "text file busy" while another test thread forks; try a few times.
        let mut child = (0..20)
            .find_map(|_| {
                let mut command = Command::new(&script);
                // SIGTERM at its default action whatever this test run inherited, so that the stop below ends it (`process::test_exec::term_default`).
                crate::process::test_exec::term_default(&mut command);
                command.stdin(Stdio::null()).spawn().ok().or_else(|| {
                    std::thread::sleep(Duration::from_millis(50));
                    None
                })
            })
            .expect("a child");
        let pid = child.id();
        crate::test_support::wait_for_command_line(pid);
        // The child is reaped as soon as it dies, so that "gone" is not hidden by a zombie.
        let reaper = std::thread::spawn(move || child.wait());
        // Passing example: a live session whose command is `claude`.
        let stopped = stop_session(&row(pid, |_| {}));
        let _ = reaper.join();
        assert!(stopped.ok, "{stopped:?}");
        assert!(!crate::watch::io::processes::is_alive(pid));
        // Failing example: the pid is gone now, so the row no longer describes a session and nothing is signalled.
        let again = stop_session(&row(pid, |_| {}));
        assert!(!again.ok && again.steps.len() == 1, "{again:?}");
        // Failing example: a live process that is not an agent (a `sleep`) is refused, and is still running.
        let mut sleeper = Command::new("sleep").arg("600").spawn().expect("sleep");
        let refused = stop_session(&row(sleeper.id(), |_| {}));
        assert!(!refused.ok, "{refused:?}");
        assert!(crate::watch::io::processes::is_alive(sleeper.id()));
        let _ = sleeper.kill();
        let _ = sleeper.wait();
    }

    /// A throwaway tmux server on its own socket. The watchdog ends it and what is left in its panes, on drop and when the test is killed, and the user's tmux server is never touched.
    struct Server {
        dir: TempDir,
        sock: PathBuf,
        env: Vec<(String, String)>,
        conf: PathBuf,
        lifeline: Option<Lifeline>,
    }

    impl Server {
        /// None when there is no tmux or no bash (the root shell must be named differently from the `sh` the fake agent runs under, or `restartable_pane` rightly refuses the pane).
        fn start() -> Option<Server> {
            if !ps_works() || !Path::new("/proc/self/stat").is_file() || !Path::new("/bin/bash").is_file() {
                return None;
            }
            Command::new("tmux").arg("-V").output().ok()?;
            let mut dir = TempDir::new("actions-tmux").expect("a directory");
            // tmux gives the panes the resolved path of the socket, which the watchdog compares with its own.
            dir.resolve().expect("a directory");
            let home = dir.path.join("home");
            fs::create_dir_all(home.join(".claude/sessions")).unwrap();
            fs::create_dir_all(dir.path.join("work")).unwrap();
            fake_agent(
                &dir,
                r#"sid=""; prev=""
for arg in "$@"; do [ "$prev" = "--resume" ] && sid="$arg"; prev="$arg"; done
[ -n "$sid" ] || sid="n-$$"
printf '{"pid":%s,"sessionId":"%s","cwd":"%s","status":"idle","statusUpdatedAt":1,"entrypoint":"cli"}' "$$" "$sid" "$PWD" > "$HOME/.claude/sessions/$$.json"
echo "start $$ ${AGENT_ROLE-none} $*" >> "$HOME/log"
while :; do sleep 0.2; done"#,
            );
            let conf = dir.path.join("tmux.conf");
            fs::write(
                &conf,
                "set -g default-shell /bin/bash\nset -g default-command /bin/bash\n",
            )
            .unwrap();
            let env = vec![
                (
                    "PATH".to_string(),
                    format!("{}:/usr/bin:/bin", dir.path.join("bin").display()),
                ),
                ("HOME".to_string(), home.display().to_string()),
                ("SHELL".to_string(), "/bin/bash".to_string()),
                ("TERM".to_string(), "xterm-256color".to_string()),
            ];
            let sock = dir.path.join("sock");
            let lifeline = Some(watch(&sock, &dir.path, Mocks::InPanes));
            Some(Server {
                dir,
                sock,
                env,
                conf,
                lifeline,
            })
        }

        fn tmux(&self, args: &[&str]) -> std::process::Output {
            Command::new("tmux")
                .arg("-S")
                .arg(&self.sock)
                .arg("-f")
                .arg(&self.conf)
                .args(args)
                .env_clear()
                .envs(self.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
                .stdin(Stdio::null())
                .output()
                .expect("tmux")
        }

        fn handle(&self) -> Tmux {
            dashboard_tmux().at_socket(&self.sock)
        }

        fn home(&self) -> PathBuf {
            self.dir.path.join("home")
        }

        /// Opens the pane in `cwd` (the first pane of the server), and returns its id.
        fn pane(&self, cwd: &Path) -> String {
            let done = self.tmux(&[
                "new-session",
                "-d",
                "-s",
                "t",
                "-x",
                "200",
                "-y",
                "50",
                "-c",
                &cwd.display().to_string(),
            ]);
            assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
            note_panes(&self.sock, &self.dir.path);
            String::from_utf8_lossy(&self.tmux(&["display-message", "-p", "-t", "t", "#{pane_id}"]).stdout)
                .trim()
                .to_string()
        }

        /// Opens the first pane of the server in `cwd` with `command` as its root process (not a shell), and returns its id.
        fn pane_running(&self, cwd: &Path, command: &str) -> String {
            let done = self.tmux(&[
                "new-session",
                "-d",
                "-s",
                "t",
                "-x",
                "200",
                "-y",
                "50",
                "-c",
                &cwd.display().to_string(),
                command,
            ]);
            assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
            note_panes(&self.sock, &self.dir.path);
            String::from_utf8_lossy(&self.tmux(&["display-message", "-p", "-t", "t", "#{pane_id}"]).stdout)
                .trim()
                .to_string()
        }

        fn type_line(&self, pane: &str, line: &str) {
            assert!(self.tmux(&["send-keys", "-t", pane, "-l", line]).status.success());
            assert!(self.tmux(&["send-keys", "-t", pane, "Enter"]).status.success());
        }

        /// What the fake agent logged: one line per start (`start <pid> <role> <args>`).
        fn starts(&self) -> Vec<String> {
            fs::read_to_string(self.home().join("log"))
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect()
        }

        fn wait_starts(&self, count: usize) -> Vec<String> {
            let until = Instant::now() + crate::test_support::EVENT_LIMIT;
            loop {
                let starts = self.starts();
                if starts.len() >= count {
                    return starts;
                }
                assert!(
                    Instant::now() < until,
                    "the fake agent did not start {count} times: {starts:?}"
                );
                std::thread::sleep(Duration::from_millis(100));
            }
        }

        fn record(&self, pane: &str) -> Option<record::Record> {
            let done = self.tmux(&["show-options", "-p", "-t", pane, "-v", record::OPTION]);
            record::parse_record(String::from_utf8_lossy(&done.stdout).trim())
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            drop(self.lifeline.take());
        }
    }

    #[test]
    fn a_dropped_server_leaves_no_agent_that_does_not_end_on_sighup() {
        let Some(server) = Server::start() else {
            eprintln!("tmux, bash, ps or /proc is missing, so the drop of the throwaway server was not run");
            return;
        };
        let work = server.dir.path.join("work");
        let written = work.join("pid");
        let script = work.join("stubborn.sh");
        fs::write(
            &script,
            "trap 'while :; do sleep 0.1; done' HUP\necho $$ > pid.tmp; mv pid.tmp pid\nwhile :; do sleep 0.1; done\n",
        )
        .unwrap();
        server.pane_running(&work, "bash stubborn.sh; sleep 100000");
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        while !written.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let pid: u32 = fs::read_to_string(&written).expect("the pid").trim().parse().unwrap();
        drop(server);
        while crate::watch::io::processes::is_alive(pid) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!crate::watch::io::processes::is_alive(pid), "{pid} is still running");
    }

    /// The row of the session with `session`, read by a reader that looks at the throwaway server and the fake home.
    fn find_row(server: &Server, session: &str) -> AgentSessionRow {
        let mut reader = SessionsReader::new(Some(server.home().join(".claude")), None).with_tmux(server.handle());
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        loop {
            let rows = reader.read(10_000, 1);
            if let Some(found) = rows.into_iter().find(|row| row.session_id.as_deref() == Some(session)) {
                return found;
            }
            assert!(Instant::now() < until, "no row for {session}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    // The whole of what the dashboard's restart builds for fixed inputs: the line the new agent was started with (what the fake agent logged), and the whole record on the pane (its two clocks are the only
    // fields not compared). The restarts of the own pane and of another pane are pinned in `tests/restart.rs`; the three build the line and the sequence the same way, so this and that table are what must not change when
    // the building is shared.
    #[test]
    fn the_restart_of_a_launcher_pane_builds_the_whole_line_and_record_for_fixed_inputs() {
        let Some(server) = Server::start() else {
            eprintln!("tmux, bash, ps or /proc is missing, so the whole restart of a launcher pane was not run");
            return;
        };
        let tree = git_tree(&server.dir, true);
        let pane = server.pane(&tree);
        server.type_line(&pane, "AGENT_ROLE=worker claude --model m --resume whole");
        let first = server.wait_starts(1);
        let first_pid: i64 = first[0].split_whitespace().nth(1).unwrap().parse().unwrap();
        let before = find_row(&server, "whole");
        let outcome = restart_session(&before, &server.handle(), Some("%97"));
        assert!(outcome.ok, "{outcome:?}");
        let starts = server.wait_starts(2);
        let second = starts[1].split_whitespace().skip(2).collect::<Vec<_>>().join(" ");
        assert_eq!(
            second, "worker --model m --resume whole --append-system-prompt role",
            "{starts:?}"
        );
        let found = server.record(&pane).expect("a record on the pane");
        let want = record::Record {
            mode: "resume".to_string(),
            requested: found.requested,
            delay: 0,
            previous: "whole".to_string(),
            pid: first_pid,
            root: tree.display().to_string(),
            role: "worker".to_string(),
            requested_boot: found.requested_boot,
            by_pane: Some("%97".to_string()),
            by_role: Some(BY_DASHBOARD.to_string()),
            by_session: Some(String::new()),
        };
        assert_eq!(found, want);
        assert!(found.requested > 0 && found.requested_boot > 0.0, "{found:?}");
    }

    #[test]
    fn a_session_started_by_hand_is_restarted_in_its_pane_with_its_conversation_and_the_record_names_the_dashboard() {
        let Some(server) = Server::start() else {
            eprintln!("tmux, bash, ps or /proc is missing, so the restart of a session started by hand was not run");
            return;
        };
        let work = server.dir.path.join("work").canonicalize().unwrap();
        // The transcript is what makes the conversation resumable (the row's resume line).
        let project = server
            .home()
            .join(".claude/projects")
            .join(&crate::watch::core::sessions::claude::transcript_slugs(&work.display().to_string())[0]);
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("by-hand.jsonl"), "{}\n").unwrap();
        let pane = server.pane(&work);
        server.type_line(&pane, "claude --resume by-hand");
        let first = server.wait_starts(1);
        let before = find_row(&server, "by-hand");
        let first_pid: u32 = first[0].split_whitespace().nth(1).unwrap().parse().unwrap();
        // The row is the one the dashboard would show: this pane, no role, a resume line, the cwd.
        assert_eq!(before.pid, first_pid);
        assert_eq!(
            (before.pane.as_deref(), before.role.as_deref()),
            (Some(pane.as_str()), None)
        );
        assert_eq!(before.resume.as_deref(), Some("claude --resume by-hand"));
        assert_eq!(before.cwd, work.display().to_string());

        let outcome = restart_session(&before, &server.handle(), None);
        assert!(outcome.ok, "{outcome:?}");

        // The pane restarted: the old process is gone, a new one started with the same conversation, and nothing but the resume line was typed.
        let starts = server.wait_starts(2);
        assert!(starts[1].ends_with("none --resume by-hand"), "{starts:?}");
        let second_pid: u32 = starts[1].split_whitespace().nth(1).unwrap().parse().unwrap();
        assert_ne!(first_pid, second_pid);
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        while crate::watch::io::processes::is_alive(first_pid) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            !crate::watch::io::processes::is_alive(first_pid),
            "the old session is still running"
        );

        // The record is on the pane and names the dashboard as the origin; `harness restart --status` reads it as a restart from a pane other than its own.
        let found = server.record(&pane).expect("a record on the pane");
        assert_eq!(
            (found.mode.as_str(), found.previous.as_str(), found.role.as_str()),
            ("resume", "by-hand", "")
        );
        assert_eq!(
            (found.by_role.as_deref(), found.by_pane.as_deref()),
            (Some(BY_DASHBOARD), Some(BY_DASHBOARD))
        );
        assert_eq!(found.root, work.display().to_string());
        let (claims, text) = record::verdict(
            Some(&found),
            crate::agent_process::process_started_boot(i64::from(second_pid)),
            "by-hand",
            &pane,
        );
        assert!(claims, "{text}");
        assert!(text.contains(BY_DASHBOARD), "{text}");
    }

    #[test]
    fn a_restart_is_refused_before_anything_is_stopped_when_the_pane_the_session_or_the_line_is_wrong() {
        // The pane the row names is not on the server at all: tmux is asked and the row is refused, whatever the pid is.
        let nowhere = TempDir::new("actions-nopane").expect("a directory");
        let gone = restart_session(
            &row(std::process::id(), |row| row.pane = Some("%999".to_string())),
            &dashboard_tmux().at_socket(&nowhere.path.join("no-such-socket")),
            None,
        );
        assert!(
            !gone.ok && gone.steps.len() == 1 && gone.steps[0].mark == Mark::Error,
            "{gone:?}"
        );
        assert!(gone.steps[0].text.contains("%999"), "{gone:?}");

        let Some(server) = Server::start() else {
            eprintln!("tmux, bash, ps or /proc is missing, so the refusals of a restart were not run");
            return;
        };
        let work = server.dir.path.join("work").canonicalize().unwrap();
        // A conversation without a transcript has no resume line, so the line cannot be built. The session must still be running afterwards: every check comes before the stop.
        let pane = server.pane(&work);
        // In the background, so that the pane's shell stays free to take another line.
        server.type_line(&pane, "claude --resume no-transcript &");
        let first = server.wait_starts(1);
        let first_pid: u32 = first[0].split_whitespace().nth(1).unwrap().parse().unwrap();
        let by_hand = find_row(&server, "no-transcript");
        assert_eq!(by_hand.resume, None);
        let no_line = restart_session(&by_hand, &server.handle(), None);
        assert!(
            !no_line.ok && no_line.steps.iter().all(|step| step.mark == Mark::Error),
            "{no_line:?}"
        );
        assert!(crate::watch::io::processes::is_alive(first_pid));
        assert_eq!(server.starts().len(), 1, "nothing was typed into the pane");
        // The row names a pid that is not an agent but sits below the pane's shell (a `sleep`): it is refused as no longer being the session, and it keeps running. Without that check the pane would be restarted over it.
        server.type_line(&pane, "sleep 300 & echo $! > sleep.pid");
        let pid_file = work.join("sleep.pid");
        // The shell creates the file before it writes the pid into it, so the file existing does not mean the pid is there: wait until its content parses as a pid.
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        let sleeper: u32 = loop {
            let read = fs::read_to_string(&pid_file).unwrap_or_default();
            if let Ok(pid) = read.trim().parse() {
                break pid;
            }
            assert!(
                Instant::now() < until,
                "the shell did not write a pid to {pid_file:?}: {read:?}"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut mistaken = by_hand.clone();
        mistaken.pid = sleeper;
        mistaken.resume = Some("claude --resume no-transcript".to_string());
        let refused = restart_session(&mistaken, &server.handle(), None);
        assert!(!refused.ok && refused.steps.len() == 1, "{refused:?}");
        assert!(crate::watch::io::processes::is_alive(sleeper));
        assert_eq!(server.starts().len(), 1);
    }

    #[test]
    fn a_session_that_is_the_panes_own_process_is_not_restarted_because_the_pane_would_close_with_it() {
        let Some(server) = Server::start() else {
            eprintln!("tmux, bash, ps or /proc is missing, so the restart of a session that owns its pane was not run");
            return;
        };
        let work = server.dir.path.join("work").canonicalize().unwrap();
        // Failing example: the agent is the pane's root process, so stopping it closes the pane and the restart line would have nowhere to be typed.
        let pane = server.pane_running(&work, "claude --resume owns-pane");
        let first = server.wait_starts(1);
        let first_pid: u32 = first[0].split_whitespace().nth(1).unwrap().parse().unwrap();
        // The row names the pane and says it cannot be used for a restart. The restart looks again for itself, so a row that went stale (read while a shell was still above the agent) is refused the same way.
        let mut owner = find_row(&server, "owns-pane");
        assert_eq!((owner.pane.as_deref(), owner.restartable), (Some(pane.as_str()), false));
        owner.restartable = true;
        owner.resume = Some("claude --resume owns-pane".to_string());
        let outcome = restart_session(&owner, &server.handle(), None);
        assert!(!outcome.ok && outcome.steps.len() == 1, "{outcome:?}");
        assert!(outcome.steps[0].text.contains(&pane), "{outcome:?}");
        assert!(crate::watch::io::processes::is_alive(first_pid));
        assert_eq!(server.starts().len(), 1);
    }

    #[test]
    fn a_pane_the_launcher_started_is_restarted_with_its_role_and_its_running_flags() {
        let Some(server) = Server::start() else {
            eprintln!("tmux, bash, ps or /proc is missing, so the restart of a launcher pane was not run");
            return;
        };
        let tree = git_tree(&server.dir, true);
        let pane = server.pane(&tree);
        server.type_line(&pane, "AGENT_ROLE=worker claude --model m --resume with-role");
        let first = server.wait_starts(1);
        assert!(first[0].contains(" worker --model m --resume with-role"), "{first:?}");
        let before = find_row(&server, "with-role");
        // The role comes from the process's environment, and the conversation has no transcript here: that does not matter for a pane the launcher started, whose line is built from the running argv.
        assert_eq!(
            (before.role.as_deref(), before.pane.as_deref()),
            (Some("worker"), Some(pane.as_str()))
        );
        assert_eq!(before.resume, None);

        let outcome = restart_session(&before, &server.handle(), Some("%99"));
        assert!(outcome.ok, "{outcome:?}");
        let starts = server.wait_starts(2);
        assert!(
            starts[1].contains(" worker --model m --resume with-role --append-system-prompt "),
            "{starts:?}"
        );
        let found = server.record(&pane).expect("a record on the pane");
        // The watcher's own pane is what the record names as the pane that ran it.
        assert_eq!(
            (found.by_pane.as_deref(), found.by_role.as_deref(), found.role.as_str()),
            (Some("%99"), Some(BY_DASHBOARD), "worker")
        );
        assert_eq!(found.root, tree.display().to_string());
    }

    #[test]
    fn a_pane_whose_start_command_launches_the_agent_is_not_restarted_and_nothing_is_stopped() {
        let Some(server) = Server::start() else {
            eprintln!(
                "tmux, bash, ps or /proc is missing, so the restart of a pane started with the agent's line was not run"
            );
            return;
        };
        let tree = git_tree(&server.dir, true);
        // Failing example: the pane's start command is a shell that runs the agent and then `exec bash` (the form measured in a pane of a downstream repository). A command-less `respawn-pane` would run that command again, with
        // no `AGENT_ROLE`, and the launch line would be typed into the new agent's input box. The session is not stopped, the pane's record is not written, and no second agent starts.
        let pane = server.pane_running(
            &tree,
            "bash -c 'AGENT_ROLE=worker claude --model m --resume by-command; exec bash'",
        );
        let first = server.wait_starts(1);
        let first_pid: u32 = first[0].split_whitespace().nth(1).unwrap().parse().unwrap();
        let before = find_row(&server, "by-command");
        assert_eq!(
            (before.role.as_deref(), before.pane.as_deref()),
            (Some("worker"), Some(pane.as_str()))
        );
        let outcome = restart_session_by(&before, &server.handle(), Some("%99"), BY_WATCH);
        assert!(!outcome.ok && outcome.steps.len() == 1, "{outcome:?}");
        assert!(
            outcome.steps[0].text.contains(&pane) && outcome.steps[0].text.contains("claude --model m"),
            "{outcome:?}"
        );
        assert!(crate::watch::io::processes::is_alive(first_pid));
        assert_eq!(server.starts().len(), 1);
        assert!(server.record(&pane).is_none());
    }

    #[test]
    fn a_restart_the_watcher_decides_is_recorded_under_its_own_name_and_a_typed_one_under_the_dashboard() {
        let Some(server) = Server::start() else {
            eprintln!("tmux, bash, ps or /proc is missing, so the record of an automatic restart was not run");
            return;
        };
        let tree = git_tree(&server.dir, true);
        let pane = server.pane(&tree);
        server.type_line(&pane, "AGENT_ROLE=worker claude --model m --resume by-watch");
        server.wait_starts(1);
        let before = find_row(&server, "by-watch");
        // Failing example: the same restart through the typed verb names the dashboard. Passing example: through the watcher's own pass it names the watcher.
        let outcome = restart_session_by(&before, &server.handle(), Some("%98"), BY_WATCH);
        assert!(outcome.ok, "{outcome:?}");
        server.wait_starts(2);
        let found = server.record(&pane).expect("a record on the pane");
        assert_eq!(
            (found.by_pane.as_deref(), found.by_role.as_deref()),
            (Some("%98"), Some(BY_WATCH))
        );
        assert_ne!(BY_WATCH, BY_DASHBOARD);
    }
}
