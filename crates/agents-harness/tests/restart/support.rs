//! The tools shared by the tables of `harness restart` and `harness tmp-clean`: the mock `claude` and `codex`, the throwaway tmux server (`Server`), the clones of the Organizer and the Workers (`Fleet`, `Pair`), and the helpers
//! that read the log of the mocks and write a task's records.

use crate::common;
use crate::common::watchdog::{Lifeline, Mocks, note_panes, watch};
use crate::common::{EVENT_LIMIT, Scratch, bin, text};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const OPTION: &str = "@agents-harness-restart";

/// Mock claude. As the real one does, when started with `--resume <id>` it passes that conversation id to its child;
/// otherwise it passes the inherited CLAUDE_CODE_SESSION_ID or a new id (`MOCK_SESSION_ID`, when set, is the id of the conversation whatever the argv says: the
/// argv of a pane started by hand may carry a shortened or wrong value of `--resume`), and writes the conversation id, start time and
/// pane to `$HOME/.claude/sessions/<pid>.json` (the shape of Claude Code 2.1.283). With the arguments written to `go`
/// in the directory (`$MOCK_HERE`, or .git/mock under the cwd), it launches restart; for `hook`, it launches the
/// SessionStart hook; it draws `$here/screen` (the folder confirmation of Claude Code) or, with no such file, the banner of Claude Code once started (the restart of a Worker's new session watches the pane for it); what happened and the output are written to log, one line each (arguments are separated by \037,
/// newlines in the output by \036). With `MOCK_STATUS` set (`idle`, `busy`, …) the record also has `status` and `statusUpdatedAt`, and a line `/clear` typed into the pane changes the conversation id (the old and the new one are written to `cleared`).
/// With `MOCK_VERSION` set the record also has `version` (the version the session started with), and `--version` prints, as the installed version, what is in `$HOME/.mock-claude-version`.
pub const MOCK_CLAUDE: &str = r#"#!/bin/sh
# `claude --version` prints the installed version the test wrote to `$HOME/.mock-claude-version` (nothing when there is no such file), and starts no session.
if [ "${1:-}" = "--version" ]; then
  [ ! -f "$HOME/.mock-claude-version" ] || printf '%s (Claude Code)\n' "$(cat "$HOME/.mock-claude-version")"
  exit 0
fi
here="${MOCK_HERE:-$PWD/.git/mock}"
mkdir -p "$here"
sid=""
prev=""
for arg in "$@"; do
  if [ "$prev" = "--resume" ]; then sid="$arg"; fi
  prev="$arg"
done
[ -n "$sid" ] || sid="${CLAUDE_CODE_SESSION_ID:-n-$$}"
[ -z "${MOCK_SESSION_ID:-}" ] || sid="$MOCK_SESSION_ID"
CLAUDE_CODE_SESSION_ID="$sid"
export CLAUDE_CODE_SESSION_ID
ticks=$(cut -d' ' -f22 "/proc/$$/stat")
ref=$(tmux display-message -p -t "$TMUX_PANE" '#{session_name}:#{window_id}.#{pane_id}')
mkdir -p "$HOME/.claude/sessions"
write_record() {
  extra=""
  [ -z "${MOCK_STATUS:-}" ] || extra=$(printf ', "status": "%s", "statusUpdatedAt": %s' "$MOCK_STATUS" "$(date +%s%3N)")
  [ -z "${MOCK_VERSION:-}" ] || extra="$extra$(printf ', "version": "%s"' "$MOCK_VERSION")"
  printf '{"pid": %s, "sessionId": "%s", "procStart": "%s", "tmux": "%s", "cwd": "%s"%s}' "$$" "$sid" "$ticks" "$ref" "$PWD" "$extra" > "$HOME/.claude/sessions/$$.json"
}
write_record
{ printf 'start\t%s\t%s\t' "$$" "${AGENT_ROLE-<none>}"; for arg in "$@"; do printf '%s\037' "$arg"; done; printf '\n'; } >> "$here/log"
if [ -f "$here/screen" ]; then cat "$here/screen"; else echo "Claude Code v2.1.317"; fi
n=0
while :; do
  if [ -f "$here/go" ]; then
    args=$(cat "$here/go")
    rm -f "$here/go"
    if [ "$args" = hook ]; then
      printf '{"session_id": "%s", "cwd": "%s", "hook_event_name": "SessionStart"}' "$sid" "$PWD" > "$here/payload"
      "$HARNESS" hook session-start < "$here/payload" > "$here/out" 2>&1
      code=$?
      kind=hook
    else
      ( [ -f "$here/env" ] && . "$here/env"; "$HARNESS" restart $args ) > "$here/out" 2>&1
      code=$?
      kind=restart
    fi
    { printf '%s\t%s\t' "$kind" "$code"; tr '\n' '\036' < "$here/out"; printf '\n'; } >> "$here/log"
  fi
  # A line typed into the pane (`harness restart --closed` types `/clear`): the conversation id changes, as it does in the real one, and the old and the new id are written to `cleared`.
  # The line is read by a bash that first asks whether a whole line can be read (`read -t 0` reads nothing and only tells whether the input is ready; on a terminal in line mode that means a whole line), and only then reads it, with no time-out. The `timeout 0.1 head -n 1`
  # that was here killed `head` from outside, and a `read -t 0.1` hands back only the part it had taken when its time-out came and drops the rest of a line already in its buffer: both lost the line under load (measured: Issue 695, the pane's `/clear` never arrived and the second Enter read as an empty
  # line). Nothing here is interrupted while a line is in it. This script is `sh`, and its arguments and process name are what the product finds it by, so it stays `sh`; only the reading is bash.
  # 行は、まず「1 行まるごと読めるか」を調べる bash に読ませる（`read -t 0` は何も読まず、入力が用意できているかだけを答える。行のモードの端末では、1 行まるごと用意できていること）。読めるときだけ、時間切れなしで読む。ここにあった `timeout 0.1 head -n 1` は外から `head` を
  # 殺し、`read -t 0.1` は、時間切れの時点で取っていた分だけを返して、すでに buffer に入った行の残りを捨てた。どちらも負荷の下で行を失った（測定: Issue 695。ペインの `/clear` が届かず、2 回目の Enter が空行として読まれた）。行が入っている間は、何も中断しない。
  # この script は `sh` で、引数とプロセスの名前が、製品がこれを見つける手がかりなので、`sh` のままにして、読むところだけ bash にする。
  line=$(bash -c 'for i in 1 2 3 4 5; do if read -t 0; then IFS= read -r l; printf "%s" "$l"; exit 0; fi; sleep 0.02; done; exit 1' 2>/dev/null); got=$?
  [ "$got" -eq 0 ] || line=""
  if [ "$line" = "/clear" ]; then
    old="$sid"
    n=$((n + 1))
    sid="c-$$-$n"
    CLAUDE_CODE_SESSION_ID="$sid"
    export CLAUDE_CODE_SESSION_ID
    write_record
    printf '%s %s\n' "$old" "$sid" >> "$here/cleared"
    # With `picker-ui.sh` in the mock's directory, the new conversation answers `/model` and `/effort` with the screens of the real CLI (the profile that `--closed` applies after `/clear`); the process stays the same one.
    # `picker-ui.sh` が在れば、新しい会話は `/model` と `/effort` に実物の CLI の画面で答える（`--closed` が `/clear` の後に当てるプロファイル）。プロセスは同じ。
    if [ -f "$here/picker-ui.sh" ]; then
      MOCK_DIR="$here"; export MOCK_DIR
      exec bash -c 'exec -a claude bash "$0"' "$here/picker-ui.sh"
    fi
  fi
done
"#;

/// Mock codex. `codex update` is recorded and exits with 0 (the real one goes out to the network
/// and rewrites the user's codex, so it is not called). Otherwise, as with the mock claude, when started with `resume
/// <id>` it passes that id to its child; otherwise it passes CODEX_THREAD_ID or a new id. As the real one does, it writes
/// the first line (`session_meta`: the thread id and the cwd) of a rollout under `$HOME/.codex/sessions/` and has a
/// `codex app-server` hold the file open (codex-cli 0.162.1 does the same: the terminal process holds none and its
/// `codex app-server` daemon holds the rollout; here the daemon is the mock itself started with `app-server`, a child of
/// the terminal, and it ends when the terminal does), so that another process can find the thread id from `/proc/<pid>/fd`
/// of the daemon below the terminal (no unix socket joins the two here, so the parent-child tree is what finds it).
/// It launches restart with the arguments written to `go`, and its daemon with the arguments written to `go-daemon` (the command a terminal that uses a daemon runs comes from the daemon).
pub const MOCK_CODEX: &str = r#"#!/bin/sh
here="${MOCK_HERE:-$PWD/.git/mock}"
if [ "$1" = app-server ]; then
  # The daemon: holds the rollout and ends when its parent (the terminal) does.
  exec 3>>"$MOCK_ROLLOUT"
  while kill -0 "$PPID" 2>/dev/null; do
    # A command run for the terminal comes from the daemon: restart is launched here with the arguments written to `go-daemon`.
    #
    # 端末のために走らせるコマンドは daemon から来る: `go-daemon` に書いた引数で、ここから restart を起動する。
    if [ -f "$here/go-daemon" ]; then
      args=$(cat "$here/go-daemon")
      rm -f "$here/go-daemon"
      "$HARNESS" restart $args > "$here/out-daemon" 2>&1
      code=$?
      { printf 'restart\t%s\t' "$code"; tr '\n' '\036' < "$here/out-daemon"; printf '\n'; } >> "$here/log"
    fi
    sleep 0.1
  done
  exit 0
fi
mkdir -p "$here"
if [ "$1" = update ]; then
  printf 'update\t%s\n' "$$" >> "$here/log"
  exit 0
fi
sid=""
prev=""
for arg in "$@"; do
  if [ "$prev" = resume ]; then sid="$arg"; fi
  prev="$arg"
done
[ -n "$sid" ] || sid="${CODEX_THREAD_ID:-u-$$}"
CODEX_THREAD_ID="$sid"
export CODEX_THREAD_ID
rollouts="$HOME/.codex/sessions/2026/10/16"
mkdir -p "$rollouts"
rollout="$rollouts/rollout-2026-10-16T00-00-00-$sid.jsonl"
printf '{"timestamp":"2026-10-16T00:00:00.000Z","type":"session_meta","payload":{"id":"%s","cwd":"%s","originator":"codex-tui","thread_source":"user"}}\n' "$sid" "$PWD" > "$rollout"
MOCK_ROLLOUT="$rollout" "$0" app-server --listen unix:// --managed-daemon &
{ printf 'start\t%s\t%s\t' "$$" "${AGENT_ROLE-<none>}"; for arg in "$@"; do printf '%s\037' "$arg"; done; printf '\n'; } >> "$here/log"
while :; do
  if [ -f "$here/go" ]; then
    args=$(cat "$here/go")
    rm -f "$here/go"
    "$HARNESS" restart $args > "$here/out" 2>&1
    code=$?
    { printf 'restart\t%s\t' "$code"; tr '\n' '\036' < "$here/out"; printf '\n'; } >> "$here/log"
  fi
  sleep 0.1
done
"#;

/// One line of log. `start` is (pid, AGENT_ROLE, arguments), `restart` and `hook` are (exit code, output), `update` is
/// pid.
#[derive(Clone, Debug)]
pub enum Row {
    Start { pid: i64, role: String, args: Vec<String> },
    Answer { kind: String, code: i32, out: String },
    Update,
}

impl Row {
    pub fn kind(&self) -> &str {
        match self {
            Row::Start { .. } => "start",
            Row::Answer { kind, .. } => kind,
            Row::Update => "update",
        }
    }
}

pub fn log_rows(here: &Path) -> Vec<Row> {
    let Ok(body) = fs::read_to_string(here.join("log")) else {
        return Vec::new();
    };
    // The mock writes one line in several writes, so the last line, if it does not end in a newline (still being
    // written), is not read.
    let complete = &body[..body.rfind('\n').map_or(0, |end| end + 1)];
    complete
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.splitn(4, '\t').collect();
            match fields[..] {
                ["start", pid, role, args] => Some(Row::Start {
                    pid: pid.parse().ok()?,
                    role: role.to_string(),
                    args: args
                        .split('\u{1f}')
                        .filter(|arg| !arg.is_empty())
                        .map(str::to_string)
                        .collect(),
                }),
                ["update", _pid] => Some(Row::Update),
                [kind, code, out] | [kind, code, out, _] => Some(Row::Answer {
                    kind: kind.to_string(),
                    code: code.parse().ok()?,
                    out: out.replace('\u{1e}', "\n"),
                }),
                _ => None,
            }
        })
        .collect()
}

/// Waits until the log has `count` lines of `kind`, for up to `EVENT_LIMIT`.
pub fn wait_for(here: &Path, kind: &str, count: usize) -> Vec<Row> {
    let deadline = Instant::now() + EVENT_LIMIT;
    loop {
        let rows = log_rows(here);
        if rows.iter().filter(|row| row.kind() == kind).count() >= count || Instant::now() > deadline {
            return rows;
        }
        sleep(Duration::from_millis(100));
    }
}

/// The starts in the log: (pid, role, arguments) each.
pub type Starts = Vec<(i64, String, Vec<String>)>;

pub fn starts(rows: &[Row]) -> Starts {
    rows.iter()
        .filter_map(|row| match row {
            Row::Start { pid, role, args } => Some((*pid, role.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

pub fn answers(rows: &[Row], kind: &str) -> Vec<(i32, String)> {
    rows.iter()
        .filter_map(|row| match row {
            Row::Answer { kind: found, code, out } if found == kind => Some((*code, out.clone())),
            _ => None,
        })
        .collect()
}

/// Writes the arguments to `go` and waits until the answers of that kind increase by one. If none comes, it returns
/// (-1, "応答が無い").
pub fn ask(here: &Path, args: &str, kind: &str) -> (i32, String) {
    let before = answers(&log_rows(here), kind).len();
    common::write_whole(&here.join("go"), args);
    let rows = wait_for(here, kind, before + 1);
    answers(&rows, kind)
        .get(before)
        .cloned()
        .unwrap_or((-1, "応答が無い".to_string()))
}

pub fn alive(pid: i64) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// Throwaway tmux server. The watchdog ends it, on drop and also when the table ends without going through drop.
pub struct Server {
    pub scratch: Scratch,
    pub bindir: PathBuf,
    pub sock: PathBuf,
    pub conf: PathBuf,
    pub env: Vec<(String, String)>,
    /// Lifeline of the watchdog. None means no watchdog (kill-server on drop only, the shape before the watchdog; only the failing
    /// example of `leftovers_after_kill` uses it).
    pub lifeline: Option<Lifeline>,
}

impl Server {
    /// None if there is no tmux. With `codex_shell`, default-command is also set to /bin/sh (without default-command,
    /// tmux starts default-shell as a login shell, reads ~/.profile and prepends the real directory to PATH; measured
    /// with tmux 3.4 and dash).
    pub fn new(label: &str) -> Option<Server> {
        if Command::new("tmux").arg("-V").output().is_err() {
            eprintln!("no tmux, so the pair that really runs restart ({label}) is not run");
            return None;
        }
        Some(Server::start(Scratch::new(label), true))
    }

    /// A server placed in `scratch`. If `watched`, the watchdog is attached before the server is started.
    pub fn start(scratch: Scratch, watched: bool) -> Server {
        let sock = scratch.path.join("sock");
        let lifeline = watched.then(|| watch(&sock, &scratch.path, Mocks::InPanesAndOutside));
        let bindir = scratch.path.join("bin");
        common::fake_bin(&bindir, "claude", MOCK_CLAUDE.trim_start_matches("#!/bin/sh\n"));
        common::fake_bin(&bindir, "codex", MOCK_CODEX.trim_start_matches("#!/bin/sh\n"));
        let conf = scratch.path.join("tmux.conf");
        fs::write(&conf, "set -g default-shell /bin/sh\nset -g default-command /bin/sh\n").unwrap();
        let env = vec![
            ("PATH".to_string(), format!("{}:/usr/bin:/bin", bindir.display())),
            ("HOME".to_string(), scratch.path.display().to_string()),
            ("SHELL".to_string(), "/bin/sh".to_string()),
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("HARNESS".to_string(), bin().display().to_string()),
            ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
            ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
            // Pin the display language of the harness launched inside the pane (the decision table compares Japanese
            // text. The missing pin on this path surfaced when the default became en (v2.0.0)).
            (common::LANG_ENV.to_string(), common::LANG_JA.to_string()),
        ];
        Server {
            scratch,
            bindir,
            sock,
            conf,
            env,
            lifeline,
        }
    }

    pub fn path(&self) -> &Path {
        &self.scratch.path
    }

    /// tmux aimed only at this server (the environment is rebuilt and the user's TMUX is not inherited).
    pub fn tmux(&self, args: &[&str]) -> Output {
        Command::new("tmux")
            .arg("-S")
            .arg(&self.sock)
            .arg("-f")
            .arg(&self.conf)
            .args(args)
            .env_clear()
            .envs(crate::common::profile_env())
            .envs(self.env.iter().map(|(key, value)| (key.as_str(), value.as_str())))
            .stdin(Stdio::null())
            .output()
            .expect("tmux")
    }

    /// Opens a new pane (session t first, a window afterwards) and types the line. Returns the pane id.
    pub fn pane(&self, name: &str, cwd: &Path, line: &str) -> String {
        let cwd = cwd.display().to_string();
        let first = !self.tmux(&["has-session", "-t", "t"]).status.success();
        let done = if first {
            self.tmux(&[
                "new-session",
                "-d",
                "-s",
                "t",
                "-n",
                name,
                "-c",
                &cwd,
                "-x",
                "200",
                "-y",
                "50",
            ])
        } else {
            self.tmux(&["new-window", "-t", "t", "-n", name, "-c", &cwd])
        };
        assert!(done.status.success(), "cannot open a pane: {}", text(&done.stderr));
        note_panes(&self.sock, &self.scratch.path);
        let pane = text(
            &self
                .tmux(&["display-message", "-p", "-t", &format!("t:{name}"), "#{pane_id}"])
                .stdout,
        )
        .trim()
        .to_string();
        if !line.is_empty() {
            self.send(&pane, line);
        }
        pane
    }

    /// Opens a new pane like `pane` (a window of the session t, or the first pane), with `command` as the pane's start command (a shell command string), and returns its id.
    pub fn pane_started_with(&self, name: &str, cwd: &Path, command: &str) -> String {
        let cwd = cwd.display().to_string();
        let first = !self.tmux(&["has-session", "-t", "t"]).status.success();
        let done = if first {
            self.tmux(&[
                "new-session",
                "-d",
                "-s",
                "t",
                "-n",
                name,
                "-c",
                &cwd,
                "-x",
                "200",
                "-y",
                "50",
                command,
            ])
        } else {
            self.tmux(&["new-window", "-t", "t", "-n", name, "-c", &cwd, command])
        };
        assert!(done.status.success(), "cannot open a pane: {}", text(&done.stderr));
        note_panes(&self.sock, &self.scratch.path);
        text(
            &self
                .tmux(&["display-message", "-p", "-t", &format!("t:{name}"), "#{pane_id}"])
                .stdout,
        )
        .trim()
        .to_string()
    }

    /// Opens a pane as the only window of a new session `session` (a session other than `t`) and types the line. Returns the pane id.
    pub fn pane_in_new_session(&self, session: &str, cwd: &Path, line: &str) -> String {
        let cwd = cwd.display().to_string();
        let done = self.tmux(&["new-session", "-d", "-s", session, "-c", &cwd, "-x", "200", "-y", "50"]);
        assert!(done.status.success(), "cannot open a session: {}", text(&done.stderr));
        note_panes(&self.sock, &self.scratch.path);
        let pane = text(
            &self
                .tmux(&["display-message", "-p", "-t", session, "#{pane_id}"])
                .stdout,
        )
        .trim()
        .to_string();
        self.send(&pane, line);
        pane
    }

    pub fn send(&self, pane: &str, line: &str) {
        assert!(self.tmux(&["send-keys", "-t", pane, "-l", line]).status.success());
        assert!(self.tmux(&["send-keys", "-t", pane, "Enter"]).status.success());
    }

    /// The restart record (JSON) attached to the pane. None if absent.
    pub fn record(&self, pane: &str) -> Option<serde_json::Value> {
        let done = self.tmux(&["show-options", "-p", "-t", pane, "-v", OPTION]);
        let body = text(&done.stdout);
        (done.status.success() && !body.trim().is_empty())
            .then(|| serde_json::from_str(body.trim()).ok())
            .flatten()
    }

    /// Whether `name` resolves to the mock in the pane's shell (checked before sending the line; if not, nothing is
    /// sent).
    pub fn resolves_to_mock(&self, pane: &str, name: &str) -> bool {
        let resolved = self.path().join(format!("resolved-{name}"));
        self.send(pane, &format!("command -v {name} > {}", resolved.display()));
        let deadline = Instant::now() + EVENT_LIMIT;
        while Instant::now() < deadline {
            if let Ok(found) = fs::read_to_string(&resolved)
                && !found.trim().is_empty()
            {
                return found.trim() == self.bindir.join(name).display().to_string();
            }
            sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Drop for Server {
    /// The watchdog stops the server and what is left of it, and removes the directory; this returns when it has. A
    /// server without a watchdog only stops the server.
    fn drop(&mut self) {
        if self.lifeline.take().is_none() {
            let _ = self.tmux(&["kill-server"]);
        }
    }
}

/// A git clone (the role prompts and, if given, the committed settings).
pub fn tree(path: &Path, roles: &[(&str, &str)], config: &str) {
    for (role, body) in roles {
        common::write(path, &format!(".agents/harness/prompts/{role}.md"), body);
    }
    if !config.is_empty() {
        common::write(path, ".config/agent-harness.toml", config);
    }
    common::git(path, &["init", "-q", "."]);
    common::git(path, &["add", "-f", "--", "."]);
    common::git(
        path,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    );
}

/// The line that starts the Organizer's mock.
pub const ORGANIZER: &str = "AGENT_ROLE=organizer CLAUDE_CODE_SESSION_ID=o-1 claude";

/// A repository whose role prompts carry its own directory name (a restarted pane shows which clone its prompt came
/// from).
pub fn named_tree(path: &Path, config: &str) {
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    let organizer = format!("organizer の役割プロンプト {name}\n");
    let worker = format!("worker の役割プロンプト {name}\n");
    tree(path, &[("organizer", &organizer), ("worker", &worker)], config);
}

/// The directory where the mock in the clone `path` writes its log.
pub fn here(path: &Path) -> PathBuf {
    path.join(".git/mock")
}

/// The argument that gives the role prompt of the clone to the mock claude.
pub fn role_line(role: &str) -> String {
    format!(" --append-system-prompt \"$(cat .agents/harness/prompts/{role}.md)\"")
}

/// Waits until the mock whose log is in `dir` has started.
pub fn wait_started(dir: &Path) {
    assert!(
        !starts(&wait_for(dir, "start", 1)).is_empty(),
        "the mock agent does not start: {}",
        dir.display()
    );
}

/// Launches restart from the mock whose log is in the clone `dir`, and waits for the answer.
pub fn ask_restart(dir: &Path, args: &str) -> (i32, String) {
    ask(&here(dir), args, "restart")
}

/// The Organizer's clone in a throwaway tmux server, and the clones made from it.
pub struct Fleet {
    pub server: Server,
    pub base: PathBuf,
    pub org: PathBuf,
}

impl Fleet {
    /// None if there is no tmux. `stamped` is whether the role prompts carry the directory name (`named_tree`).
    pub fn new(label: &str, org_name: &str, config: &str, stamped: bool) -> Option<Fleet> {
        let server = Server::new(label)?;
        let base = server.path().to_path_buf();
        let org = base.join(org_name);
        if stamped {
            named_tree(&org, config);
        } else {
            tree(
                &org,
                &[
                    ("organizer", "organizer の役割プロンプト\n"),
                    ("worker", "worker の役割プロンプト\n"),
                ],
                config,
            );
        }
        Some(Fleet { server, base, org })
    }

    /// A git clone of the Organizer's clone.
    pub fn clone_of(&self, name: &str) -> PathBuf {
        let path = self.base.join(name);
        common::git(
            &self.base,
            &[
                "clone",
                "-q",
                &self.org.display().to_string(),
                &path.display().to_string(),
            ],
        );
        path
    }

    /// Opens a pane in `cwd`, types `line`, and waits until the mock in it has started (it logs to `dir`). Returns
    /// the pane id.
    pub fn agent_logging_to(&self, name: &str, cwd: &Path, line: &str, dir: &Path) -> String {
        let pane = self.server.pane(name, cwd, line);
        wait_started(dir);
        pane
    }

    pub fn agent(&self, name: &str, cwd: &Path, line: &str) -> String {
        self.agent_logging_to(name, cwd, line, &here(cwd))
    }

    /// The Organizer's pane.
    pub fn organizer(&self, line: &str) -> String {
        self.agent("org", &self.org, line)
    }

    /// Launches restart from the Organizer's mock.
    pub fn ask_org(&self, args: &str) -> (i32, String) {
        ask_restart(&self.org, args)
    }
}

/// The Organizer's pane (conversation id o-1) and the pane of the Worker `tree#12` (conversation id w-1, and the flag
/// `--model 'a b#S'` in argv).
pub struct Pair {
    pub fleet: Fleet,
    pub worker: PathBuf,
    pub p_org: String,
    pub p_w: String,
}

impl std::ops::Deref for Pair {
    type Target = Fleet;

    fn deref(&self) -> &Fleet {
        &self.fleet
    }
}

/// The Organizer's pane and the pane of the Worker `c#12` (conversation id w-1, the flag `--model w-model` in argv), in
/// a clone with no settings file (no key = the default, true).
pub fn closed(label: &str) -> Option<Pair> {
    let fleet = Fleet::new(label, "c#1", "", false)?;
    let worker = fleet.clone_of("c#12");
    let p_org = fleet.organizer(&format!("{ORGANIZER}{}", role_line("organizer")));
    let p_w = fleet.agent(
        "w",
        &worker,
        &format!(
            "AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=w-1 claude --model w-model{}",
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

/// The key of the tasks log of the Organizer's clone `org`: its directory name (with what is not a letter, a digit or `-` replaced by `_`) and the first 8 hex digits of the sha256 of its real path.
pub fn log_key(org: &Path) -> String {
    use std::io::Write as _;
    let real = org.canonicalize().unwrap();
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(real.to_string_lossy().as_bytes())
        .unwrap();
    let hash = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    let name: String = org
        .file_name()
        .unwrap()
        .to_string_lossy()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    format!("{name}-{}", &hash[..8])
}

/// Writes the tasks log of Worker 2 (the clone `c#12`) for Issue 5: assigned, and then, for each name in `then`, that event (`accepted`, `reported`, `rejected`).
pub fn write_task_log(fleet: &Fleet, then: &[&str]) {
    let dir = fleet
        .base
        .join(".local/state/agents-harness/tasks")
        .join(log_key(&fleet.org));
    fs::create_dir_all(&dir).unwrap();
    let line = |event: &str, minute: u32, extra: serde_json::Value| {
        let mut value = serde_json::json!({
            "schema": 1, "event": event, "at": format!("2026-11-13T03:{minute:02}:00.000Z"),
            "repo": log_key(&fleet.org), "issue": "5", "clone": "c#12", "worker": 2,
            "by": {"role": "organizer", "clone": "c#1", "session": null},
        });
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        value.to_string()
    };
    let mut lines = vec![line("assigned", 0, serde_json::json!({}))];
    for (index, event) in then.iter().enumerate() {
        let extra = match *event {
            "reported" => serde_json::json!({"commit": "abc"}),
            "rejected" => serde_json::json!({"reason": "again"}),
            _ => serde_json::json!({}),
        };
        lines.push(line(event, 1 + index as u32, extra));
    }
    fs::write(dir.join("events.jsonl"), lines.join("\n") + "\n").unwrap();
}

/// The directories of Worker `c#12`'s `tmp/`, and a running conversation (the mock in `c#13`, id `bbbbbbbb-1111`) that owns one of them: `claude-aaaaaaaa-gone` (no running conversation has the id), `claude-aaaaaaaa-kept` (with a
/// tracked file), `claude-bbbbbbbb-alive` (a running one), one in the date form, and a person's.
pub fn make_tmp(fleet: &Fleet, worker: &Path) {
    let other = fleet.clone_of("c#13");
    fleet.agent(
        "alive",
        &other,
        "AGENT_ROLE=worker CLAUDE_CODE_SESSION_ID=bbbbbbbb-1111 claude",
    );
    for (name, file) in [
        ("claude-aaaaaaaa-gone", "scratch.txt"),
        ("claude-aaaaaaaa-kept", "keep.md"),
        ("claude-bbbbbbbb-alive", "x.txt"),
        ("2026-11-13-notes", "n.txt"),
        ("material", "m.txt"),
    ] {
        common::write(worker, &format!("tmp/{name}/{file}"), "x\n");
    }
    common::git(worker, &["add", "-f", "--", "tmp/claude-aaaaaaaa-kept/keep.md"]);
}

pub fn tmp_names(worker: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(worker.join("tmp")).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    });
    names.sort();
    names
}

pub const ALL_TMP: [&str; 5] = [
    "2026-11-13-notes",
    "claude-aaaaaaaa-gone",
    "claude-aaaaaaaa-kept",
    "claude-bbbbbbbb-alive",
    "material",
];
