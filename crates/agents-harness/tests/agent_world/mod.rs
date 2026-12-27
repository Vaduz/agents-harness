//! A tool-only directory (it is not an executable of its own): the throwaway tmux server, the fake agents, and running `harness` as a child of an agent or detached from every agent. The executables that use it load it with `mod agent_world;`.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::common::watchdog::{Lifeline, Mocks, note_panes, watch};
use crate::common::{self, EVENT_LIMIT, LANG_ENV, LANG_JA, Scratch, bin, text};

/// A fake Claude. `--version` prints a version that is never behind the newest release (so the auto-update of the watch does not start `claude update`), and any other call with arguments ends at once. Without that the script runs its loop on a closed
/// standard input and never ends, and a `claude --version` or `claude update` of a watch that is stopped before its time-out stays as a process using the CPU. It also starts, in the background, `harness <args>` for each `spawn-<tag>.args` file (reading the standard input from `spawn-<tag>.in`, writing the output to `spawn-<tag>.out` and the exit code
/// to `spawn-<tag>.rc`), as a child of its own: a hook that waits would otherwise hold the agent from changing its state and reading the lines typed to it. It writes `~/.claude/sessions/<pid>.json` as the real one does (the state is `idle` unless `$MOCK_DIR/status` says otherwise, and the time of a change is recorded), appends each line typed into
/// its pane to `$MOCK_DIR/received` and shows itself busy for a moment after each, and runs the arguments in `$MOCK_DIR/go` as `harness`, a child of its own, writing the output to `out` and the exit code to `rc`.
/// A line is read with `read -t 0.05`, which on a time-out returns the part it already read but fails; when the machine is busy and the loop is slow to run, the time-out can come in the middle of a line, so the part
/// is kept and put in front of the rest, as one line (otherwise the line reaches `received` in two pieces, and a case that counts the lines of the notice fails).
const CLAUDE: &str = r#"
if [ "$1" = --version ]; then echo "99.0.0 (Claude Code)"; exit 0; fi
if [ $# -gt 0 ]; then exit 0; fi
sid="$SID"
export CLAUDE_CODE_SESSION_ID="$sid"
ticks=$(cut -d' ' -f22 "/proc/$$/stat")
ref=$(tmux display-message -p -t "$TMUX_PANE" '#{session_name}:#{window_id}.#{pane_id}')
mkdir -p "$HOME/.claude/sessions"
started=$(date +%s%3N)
write_state() {
  now=$(date +%s%3N)
  printf '{"pid": %s, "sessionId": "%s", "procStart": "%s", "tmux": "%s", "cwd": "%s", "status": "%s", "statusUpdatedAt": %s, "startedAt": %s, "kind": "interactive", "entrypoint": "cli", "version": "2.1.316"}' "$$" "$sid" "$ticks" "$ref" "$PWD" "$1" "$now" "$started" > "$HOME/.claude/sessions/$$.json.tmp"
  mv "$HOME/.claude/sessions/$$.json.tmp" "$HOME/.claude/sessions/$$.json"
}
cur=""
buf=""
while true; do
  if [ -f "$MOCK_DIR/status" ]; then read -r want < "$MOCK_DIR/status"; else want=idle; fi
  if [ "$want" != "$cur" ]; then cur="$want"; write_state "$cur"; fi
  IFS= read -r -t 0.05 part; got=$?
  if [ "$got" -gt 128 ]; then buf="$buf$part"; fi
  if [ "$got" -eq 0 ]; then
    line="$buf$part"; buf=""
    printf '%s\n' "$line" >> "$MOCK_DIR/received"
    if [ ! -f "$MOCK_DIR/deaf" ]; then
      write_state busy
      sleep 0.3
      cur=""
    fi
  fi
  if [ -f "$MOCK_DIR/go" ]; then
    args=$(cat "$MOCK_DIR/go"); rm -f "$MOCK_DIR/go"
    eval "\"\$HARNESS\" $args" > "$MOCK_DIR/out" 2>&1
    echo $? > "$MOCK_DIR/rc.tmp"; mv "$MOCK_DIR/rc.tmp" "$MOCK_DIR/rc"
  fi
  for spec in "$MOCK_DIR"/spawn-*.args; do
    [ -e "$spec" ] || continue
    tag=${spec##*/spawn-}; tag=${tag%.args}
    mv "$spec" "$spec.run"
    ( eval "\"\$HARNESS\" $(cat "$spec.run")" < "$MOCK_DIR/spawn-$tag.in" > "$MOCK_DIR/spawn-$tag.out" 2>&1
      echo $? > "$MOCK_DIR/spawn-$tag.rc.tmp"; mv "$MOCK_DIR/spawn-$tag.rc.tmp" "$MOCK_DIR/spawn-$tag.rc" ) &
  done
done
"#;

/// A fake Codex: `--version` and any other call with arguments (except the `app-server` child) behave as those of the fake Claude. The terminal holds nothing, and a `codex app-server` child holds the rollout open, as codex-cli does. The state is the last event of the rollout (`task_complete` for idle, `task_started` for busy), and the same
/// `received`, `status`, `go`, `out`, `rc` files as the fake Claude.
const CODEX: &str = r#"
if [ "$1" = --version ]; then echo "codex-cli 99.0.0"; exit 0; fi
if [ "$1" = app-server ]; then
  exec 3>>"$MOCK_ROLLOUT"
  while kill -0 "$PPID" 2>/dev/null; do sleep 0.2; done
  exit 0
fi
if [ $# -gt 0 ]; then exit 0; fi
sid="$SID"
export CODEX_THREAD_ID="$sid"
rollouts="$HOME/.codex/sessions/2026/11/02"
mkdir -p "$rollouts"
rollout="$rollouts/rollout-2026-11-02T00-00-00-$sid.jsonl"
stamp() { local secs=${EPOCHREALTIME%.*} frac=${EPOCHREALTIME#*.}; TZ=UTC printf -v stamped '%(%Y-%m-%dT%H:%M:%S)T.%sZ' "$secs" "${frac:0:3}"; }
event() { stamp; printf '{"timestamp":"%s","type":"event_msg","payload":{"type":"%s"}}\n' "$stamped" "$1" >> "$rollout"; }
stamp
printf '{"timestamp":"%s","type":"session_meta","payload":{"id":"%s","cwd":"%s","originator":"codex-tui","thread_source":"user"}}\n' "$stamped" "$sid" "$PWD" > "$rollout"
MOCK_ROLLOUT="$rollout" "$0" app-server --listen unix:// --managed-daemon &
cur=""
buf=""
while true; do
  if [ -f "$MOCK_DIR/status" ]; then read -r want < "$MOCK_DIR/status"; else want=idle; fi
  if [ "$want" != "$cur" ]; then
    cur="$want"
    if [ "$cur" = idle ]; then event task_complete; else event task_started; fi
  fi
  IFS= read -r -t 0.05 part; got=$?
  if [ "$got" -gt 128 ]; then buf="$buf$part"; fi
  if [ "$got" -eq 0 ]; then
    line="$buf$part"; buf=""
    printf '%s\n' "$line" >> "$MOCK_DIR/received"
    if [ ! -f "$MOCK_DIR/deaf" ]; then
      event task_started
      sleep 0.3
      cur=""
    fi
  fi
  if [ -f "$MOCK_DIR/go" ]; then
    read -r args < "$MOCK_DIR/go"; rm -f "$MOCK_DIR/go"
    eval "\"\$HARNESS\" $args" > "$MOCK_DIR/out" 2>&1
    echo $? > "$MOCK_DIR/rc.tmp"; mv "$MOCK_DIR/rc.tmp" "$MOCK_DIR/rc"
  fi
  for spec in "$MOCK_DIR"/spawn-*.args; do
    [ -e "$spec" ] || continue
    tag=${spec##*/spawn-}; tag=${tag%.args}
    mv "$spec" "$spec.run"
    ( eval "\"\$HARNESS\" $(cat "$spec.run")" < "$MOCK_DIR/spawn-$tag.in" > "$MOCK_DIR/spawn-$tag.out" 2>&1
      echo $? > "$MOCK_DIR/spawn-$tag.rc.tmp"; mv "$MOCK_DIR/spawn-$tag.rc.tmp" "$MOCK_DIR/spawn-$tag.rc" ) &
  done
done
"#;

/// Which CLI a fake agent takes the shape of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Claude,
    Codex,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
        }
    }
}

/// One fake agent in a pane.
pub struct Agent {
    pub kind: Kind,
    pub pane: String,
    pub dir: PathBuf,
    pub sid: String,
}

impl Agent {
    /// The canonical identifier of this agent.
    pub fn ident(&self) -> String {
        format!("{}-{}", self.kind.name(), self.sid)
    }

    /// Runs `harness <args>` as a child of this agent and returns (exit code, output). (-1, a note) when no answer comes in time.
    pub fn run(&self, args: &str) -> (i32, String) {
        let _ = fs::remove_file(self.dir.join("rc"));
        crate::common::write_whole(&self.dir.join("go"), args);
        let deadline = Instant::now() + EVENT_LIMIT;
        while Instant::now() < deadline {
            if let Ok(code) = fs::read_to_string(self.dir.join("rc")) {
                let out = fs::read_to_string(self.dir.join("out")).unwrap_or_default();
                return (code.trim().parse().unwrap_or(-2), out);
            }
            sleep(Duration::from_millis(20));
        }
        (-1, "応答が無い".to_string())
    }

    /// Starts `harness <args>` in the background as a child of this agent, with `stdin` as its standard input. `tag` names the run for `ended`.
    pub fn spawn(&self, tag: &str, args: &str, stdin: &str) {
        for suffix in ["rc", "out"] {
            let _ = fs::remove_file(self.dir.join(format!("spawn-{tag}.{suffix}")));
        }
        fs::write(self.dir.join(format!("spawn-{tag}.in")), stdin).unwrap();
        crate::common::write_whole(&self.dir.join(format!("spawn-{tag}.args")), args);
    }

    /// The exit code and the output of the run `tag`, once it ended. None while it runs.
    pub fn ended(&self, tag: &str) -> Option<(i32, String)> {
        let code = fs::read_to_string(self.dir.join(format!("spawn-{tag}.rc"))).ok()?;
        let out = fs::read_to_string(self.dir.join(format!("spawn-{tag}.out"))).unwrap_or_default();
        Some((code.trim().parse().unwrap_or(-2), out))
    }

    /// Waits for the run `tag` to end.
    pub fn wait_ended(&self, tag: &str) -> Option<(i32, String)> {
        wait_until(|| self.ended(tag).is_some());
        self.ended(tag)
    }

    /// The lines typed into this agent's pane, as the agent read them.
    pub fn received(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("received")).map_or_default(|body| body.lines().map(str::to_string).collect())
    }

    /// Makes the agent take typed lines without showing any change of state (a CLI whose Enter was lost, as far as `harness` can tell). `false` undoes it.
    pub fn deaf(&self, on: bool) {
        let file = self.dir.join("deaf");
        if on {
            fs::write(&file, "").unwrap();
        } else {
            let _ = fs::remove_file(&file);
        }
    }

    /// Makes the agent show this state (`busy`, `waiting`, `shell`), or go back to `idle` with None. The state is seen by `harness` once the agent has written it.
    pub fn show(&self, status: Option<&str>) {
        let file = self.dir.join("status");
        match status {
            Some(status) => crate::common::write_whole(&file, status),
            None => {
                let _ = fs::remove_file(&file);
            }
        }
    }
}

/// A throwaway tmux server with a home, a state directory and a temporary directory of its own.
pub struct World {
    pub scratch: Scratch,
    pub sock: PathBuf,
    pub state: PathBuf,
    pub tmp: PathBuf,
    env: Vec<(String, String)>,
    lifeline: Option<Lifeline>,
}

impl World {
    /// None (with a note) when there is no tmux.
    pub fn new(label: &str) -> Option<World> {
        if Command::new("tmux").arg("-V").output().is_err() {
            eprintln!("no tmux, so the pair that really runs harness message ({label}) is not run");
            return None;
        }
        let scratch = Scratch::new(label);
        let sock = scratch.path.join("sock");
        let lifeline = Some(watch(&sock, &scratch.path, Mocks::InPanes));
        let (home, state, tmp, bindir) = (
            scratch.path.join("home"),
            scratch.path.join("state"),
            scratch.path.join("tmp"),
            scratch.path.join("bin"),
        );
        for dir in [&home, &tmp] {
            fs::create_dir_all(dir).unwrap();
        }
        common::write_exec(&bindir.join("claude"), &format!("#!/bin/bash\n{CLAUDE}"));
        common::write_exec(&bindir.join("codex"), &format!("#!/bin/bash\n{CODEX}"));
        let env = vec![
            ("PATH".to_string(), format!("{}:/usr/bin:/bin", bindir.display())),
            ("HOME".to_string(), home.display().to_string()),
            ("XDG_STATE_HOME".to_string(), state.display().to_string()),
            ("TMPDIR".to_string(), tmp.display().to_string()),
            ("SHELL".to_string(), "/bin/sh".to_string()),
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("HARNESS".to_string(), bin().display().to_string()),
            ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
            ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
            (LANG_ENV.to_string(), LANG_JA.to_string()),
        ];
        Some(World {
            scratch,
            sock,
            state,
            tmp,
            env,
            lifeline,
        })
    }

    /// tmux aimed only at this server, with the environment rebuilt (the user's `TMUX` is not inherited).
    pub fn tmux(&self, args: &[&str]) -> Output {
        Command::new("tmux")
            .arg("-S")
            .arg(&self.sock)
            .arg("-f")
            .arg("/dev/null")
            .args(args)
            .env_clear()
            .envs(crate::common::profile_env())
            .envs(self.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
            .stdin(Stdio::null())
            .output()
            .expect("tmux")
    }

    /// The server's pid, for the `TMUX` of a command typed outside a pane.
    fn server_pid(&self) -> String {
        text(&self.tmux(&["display-message", "-p", "#{pid}"]).stdout)
            .trim()
            .to_string()
    }

    /// Starts a fake agent of `kind` in a new window of the tmux session `session` (made by the first agent), working in `cwd`, with `role` as its `AGENT_ROLE` when given, and waits until `harness sessions`
    /// lists it as idle.
    pub fn agent(&mut self, kind: Kind, session: &str, sid: &str, role: Option<&str>, cwd: &Path) -> Agent {
        self.start_agent(kind, session, sid, role, cwd, false)
    }

    /// `agent`, started as the pane's own command: no shell is left above it, so the pane's root process is the agent.
    pub fn agent_as_pane_command(&mut self, kind: Kind, session: &str, sid: &str, cwd: &Path) -> Agent {
        self.start_agent(kind, session, sid, None, cwd, true)
    }

    fn start_agent(
        &mut self,
        kind: Kind,
        session: &str,
        sid: &str,
        role: Option<&str>,
        cwd: &Path,
        as_pane_command: bool,
    ) -> Agent {
        fs::create_dir_all(cwd).unwrap();
        let dir = self.scratch.path.join(format!("mock-{}-{sid}", kind.name()));
        fs::create_dir_all(&dir).unwrap();
        let role_part = role.map_or(String::new(), |role| format!("AGENT_ROLE={role} "));
        let (start, after) = if as_pane_command {
            ("exec ", "")
        } else {
            ("", "; sleep 100000")
        };
        let command = format!(
            "{role_part}SID={sid} MOCK_DIR={} {start}{}{after}",
            dir.display(),
            kind.name()
        );
        let cwd_text = cwd.display().to_string();
        let has = self.tmux(&["has-session", "-t", session]).status.success();
        // `<session>:` names the session and leaves the window index free, so the new window takes the next one; the bare name can read as the existing window and fail with "index in use".
        let window_target = format!("{session}:");
        let done = if has {
            self.tmux(&[
                "new-window",
                "-d",
                "-P",
                "-F",
                "#{pane_id}",
                "-t",
                &window_target,
                "-c",
                &cwd_text,
                "sh",
                "-c",
                &command,
            ])
        } else {
            self.tmux(&[
                "new-session",
                "-d",
                "-P",
                "-F",
                "#{pane_id}",
                "-s",
                session,
                "-c",
                &cwd_text,
                "-x",
                "200",
                "-y",
                "50",
                "sh",
                "-c",
                &command,
            ])
        };
        assert!(done.status.success(), "cannot open a pane: {}", text(&done.stderr));
        note_panes(&self.sock, &self.scratch.path);
        let pane = text(&done.stdout).trim().to_string();
        let agent = Agent {
            kind,
            pane,
            dir,
            sid: sid.to_string(),
        };
        self.wait_idle(&agent);
        agent
    }

    /// Waits until `harness sessions --json` lists the agent with the status `idle`.
    fn wait_idle(&self, agent: &Agent) {
        let want = agent.ident();
        let deadline = Instant::now() + EVENT_LIMIT;
        while Instant::now() < deadline {
            let out = self.outside(&["sessions", "--json"], &[]);
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout)
                && json["sessions"].as_array().is_some_and(|rows| {
                    rows.iter()
                        .any(|row| row["identifier"] == want.as_str() && row["status"] == "idle")
                })
            {
                return;
            }
            sleep(Duration::from_millis(50));
        }
        panic!(
            "fake agent {want} does not appear as idle in harness sessions\n{}",
            self.screen(&agent.pane)
        );
    }

    /// `harness <args>` from outside every pane and every agent, reaching this tmux server through `TMUX` (not in a pane, so `TMUX_PANE` is absent). `extra` adds to the environment.
    pub fn outside(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        self.outside_command(args, extra)
            .stdin(Stdio::null())
            .output()
            .expect("harness")
    }

    /// The command of `outside`, not yet started, for a case that starts it its own way (in the background, or under another program).
    pub fn outside_command(&self, args: &[&str], extra: &[(&str, &str)]) -> Command {
        let tmux = format!("{},{},0", self.sock.display(), self.server_pid());
        let mut command = Command::new(bin());
        command
            .args(args)
            .env_clear()
            .envs(crate::common::profile_env())
            .envs(self.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
            .env("TMUX", tmux)
            .envs(extra.iter().copied());
        command
    }

    /// The command of a program of the case's own (a script that takes the place of an agent), with the environment of this world and nothing of the user's. `extra` adds to it.
    pub fn program(&self, program: &Path, extra: &[(&str, &str)]) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .envs(crate::common::profile_env())
            .envs(self.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
            .envs(extra.iter().copied());
        command
    }

    /// `harness <args>` as an orphan: no `claude` or `codex` is among its parents, the way a command inside Codex's sandbox sees it. `extra` adds to the environment; there is no `TMUX` (the socket is
    /// not reachable in the sandbox). Returns (exit code, output of both streams).
    pub fn orphan(&self, args: &[&str], extra: &[(&str, &str)]) -> (i32, String) {
        self.orphan_in(None, args, extra)
    }

    /// `orphan`, started in the directory `cwd` (a clone, for a command that reads the clone it is typed in).
    pub fn orphan_in(&self, cwd: Option<&Path>, args: &[&str], extra: &[(&str, &str)]) -> (i32, String) {
        let out = self.scratch.path.join("orphan-out");
        let rc = self.scratch.path.join("orphan-rc");
        let _ = fs::remove_file(&rc);
        let mut script = String::from("( \"$HARNESS\"");
        for arg in args {
            script.push_str(" '");
            script.push_str(&arg.replace('\'', "'\\''"));
            script.push('\'');
        }
        script.push_str(" > \"$ORPHAN_OUT\" 2>&1 < /dev/null; echo $? > \"$ORPHAN_RC\" ) &");
        let mut shell = Command::new("/bin/sh");
        if let Some(cwd) = cwd {
            shell.current_dir(cwd);
        }
        let status = shell
            .args(["-c", &script])
            .env_clear()
            .envs(crate::common::profile_env())
            .envs(self.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
            .env("ORPHAN_OUT", &out)
            .env("ORPHAN_RC", &rc)
            .envs(extra.iter().copied())
            .stdin(Stdio::null())
            .status()
            .expect("sh");
        assert!(status.success());
        let deadline = Instant::now() + EVENT_LIMIT;
        while Instant::now() < deadline {
            // The redirection creates the file before `echo` writes into it: an empty one is not there yet.
            if let Ok(code) = fs::read_to_string(&rc)
                && code.ends_with('\n')
            {
                return (
                    code.trim().parse().unwrap_or(-2),
                    fs::read_to_string(&out).unwrap_or_default(),
                );
            }
            sleep(Duration::from_millis(20));
        }
        (-1, "応答が無い".to_string())
    }

    /// The status `harness sessions --json` gives the session with this identifier now. "" when it is not listed.
    pub fn status_of(&self, ident: &str) -> String {
        let out = self.outside(&["sessions", "--json"], &[]);
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        json["sessions"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["identifier"] == ident))
            .and_then(|row| row["status"].as_str())
            .unwrap_or_default()
            .to_string()
    }

    /// Waits, for up to `EVENT_LIMIT`, until the session with this identifier has this status.
    pub fn wait_status(&self, ident: &str, status: &str) -> bool {
        wait_until(|| self.status_of(ident) == status)
    }

    /// What the pane shows.
    pub fn screen(&self, pane: &str) -> String {
        text(&self.tmux(&["capture-pane", "-p", "-t", pane]).stdout)
    }

    /// The directory that holds the store (`messages/`) under this world's state directory.
    pub fn store(&self) -> PathBuf {
        self.state.join("agents-harness").join("messages")
    }

    /// The message files in the store, with their JSON, oldest first.
    pub fn messages(&self) -> Vec<serde_json::Value> {
        let Ok(entries) = fs::read_dir(self.store()) else {
            return Vec::new();
        };
        let mut found: Vec<serde_json::Value> = entries
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                name.starts_with("m-") && name.ends_with(".json")
            })
            .filter_map(|entry| serde_json::from_str(&fs::read_to_string(entry.path()).ok()?).ok())
            .collect();
        found.sort_by_key(|json| json["sentAt"].as_str().unwrap_or_default().to_string());
        found
    }

    /// The lines of the log, as JSON.
    pub fn log(&self) -> Vec<serde_json::Value> {
        fs::read_to_string(self.store().join("messages.jsonl")).map_or_default(|body| {
            body.lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect()
        })
    }

    /// The directory where the outbox of this world lives.
    pub fn outbox(&self) -> PathBuf {
        // SAFETY: getuid has no preconditions and cannot fail.
        let uid = unsafe { libc_getuid() };
        self.tmp.join(format!("agents-harness-{uid}")).join("outbox")
    }

    /// The directory of a clone with a git repository, for an agent to work in.
    pub fn clone_dir(&self, name: &str) -> PathBuf {
        let dir = self.scratch.path.join("clones").join(name);
        fs::create_dir_all(&dir).unwrap();
        if !dir.join(".git").exists() {
            common::git(&dir, &["init", "-q", "-b", "main", "."]);
        }
        dir
    }
}

unsafe extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

impl Drop for World {
    /// The watchdog stops the server and what is left in its panes, and removes the directory; this returns when it has.
    fn drop(&mut self) {
        drop(self.lifeline.take());
    }
}

/// Waits for `done` to be true, for up to `EVENT_LIMIT`.
pub fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + EVENT_LIMIT;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        sleep(Duration::from_millis(25));
    }
    done()
}

/// The processes whose command line names a path under `dir`: the pid and the command line (arguments joined by a space). A fake agent or a probe that a case started and that is still there shows up with the directory of its world in its command line,
/// even after the directory itself has been removed.
#[allow(dead_code)]
pub fn processes_under(dir: &Path) -> Vec<(u32, String)> {
    let needle = dir.display().to_string();
    let mut found = Vec::new();
    for entry in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        let Ok(raw) = fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let line = String::from_utf8_lossy(&raw).replace('\0', " ");
        if line.contains(&needle) {
            found.push((pid, line.trim_end().to_string()));
        }
    }
    found
}
