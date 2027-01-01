//! The one wrapper that starts tmux: which server it talks to, how long it waits, and how a failure is told apart and worded. Every caller that runs a tmux subcommand uses it
//! (→ docs/decisions/architecture.md#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本).
//!
//! The wait limit is given by the caller for its use (`Tmux::new(seconds)`), because a reader that polls every second and a command that lists panes for a person do not need the same wait. The
//! child's standard input is closed, as in every runner of `process`. Starting a tmux client that takes the terminal (`attach-session`) is not a use of this wrapper: it replaces the process.

use std::path::{Path, PathBuf};

use super::timed::run;
use super::{Done, Failure};
use crate::msg;

/// How long a built sequence (`restart::record::tmux_args`) may take to be handed to the server. The sequence is run with `run-shell -b`, which returns once the server has queued it, so
/// the wait is for the server to accept it and not for the sequence to finish. The CLI restart and the dashboard restart both use this, so a failure is treated the same in both.
pub const SEQUENCE_SECONDS: u64 = 10;

/// Why a tmux subcommand did not give its output.
#[derive(Debug)]
pub enum Error {
    /// tmux cannot be started (not installed, no permission).
    Spawn(std::io::Error),
    /// tmux did not answer within `seconds` and was cut off. `sequence` is whether a built sequence was being handed over: the server may have taken it
    /// before the cut, and then it runs on, so this is not the same as the sequence having failed.
    Timeout { seconds: u64, sequence: bool },
    /// tmux ended with a code other than 0 (None: ended by a signal). `output` is its standard output and standard error, with the surrounding whitespace removed.
    Refused {
        subcommand: String,
        code: Option<i32>,
        output: String,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Error::Spawn(err) => msg!("tmux.spawn", "tmux を起動できない: {err}", err = err),
            Error::Timeout {
                seconds,
                sequence: false,
            } => msg!(
                "tmux.timeout",
                "tmux が応答しない（{seconds} 秒で中止した）",
                seconds = seconds
            ),
            Error::Timeout {
                seconds,
                sequence: true,
            } => msg!(
                "tmux.timeout_sequence",
                "tmux が応答しない（{seconds} 秒で中止した）。tmux に渡したコマンドは、tmux の側で実行が続いている場合がある。再起動したかは harness restart --status で確認する",
                seconds = seconds
            ),
            Error::Refused {
                subcommand,
                code,
                output,
            } => msg!(
                "tmux.refused",
                "tmux {subcommand} が失敗した（{code}）: {output}",
                subcommand = subcommand,
                code = code.map_or_else(|| msg!("tmux.signaled", "シグナルで終わった"), |code| code.to_string()),
                output = output
            ),
        };
        out.write_str(&text)
    }
}

/// Nothing was learned: not that what was asked for is there, and not that it is not. Only `Tmux::ask` gives it, and every query passes it on, so a caller that is told a pane, a session or a server is
/// absent cannot have been told so by a tmux that was slow or could not be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unanswered {
    /// Cut off after this many seconds.
    Late { seconds: u64 },
    /// tmux could not be started (although it is installed), or said something that does not tell that the thing is absent.
    Failed { reason: String },
}

impl std::fmt::Display for Unanswered {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unanswered::Late { seconds } => Error::Timeout {
                seconds: *seconds,
                sequence: false,
            }
            .fmt(out),
            Unanswered::Failed { reason } => out.write_str(reason),
        }
    }
}

/// The reason of a command that stopped before it did anything, as one that needs the answer does.
impl From<Unanswered> for String {
    fn from(unanswered: Unanswered) -> String {
        msg!(
            "tmux.nothing_done",
            "{unanswered}。何もしていない。もう一度実行できる",
            unanswered = unanswered
        )
    }
}

/// Whether the words of a refusal say that the thing asked for, or the whole server, is not there (the forms of tmux 3.4). Any other refusal proves nothing.
fn says_absent(output: &str) -> bool {
    let gone = [
        "can't find ",
        "no such ",
        "invalid option",
        "no server running on ",
        "no sessions",
        "no current ",
    ];
    gone.iter().any(|start| output.starts_with(start))
        || output.starts_with("error connecting to ")
            && (output.ends_with("(No such file or directory)") || output.ends_with("(Connection refused)"))
}

impl From<Error> for String {
    fn from(err: Error) -> String {
        err.to_string()
    }
}

/// A tmux server and how long to wait for it. The server is selected by the arguments before the subcommand (`-L <name>` or `-S <path>`); with none, it is the server `TMUX` names, or the
/// default socket.
#[derive(Clone, Debug)]
pub struct Tmux {
    program: PathBuf,
    server: Vec<String>,
    seconds: u64,
    sequence_seconds: u64,
}

impl Tmux {
    /// The server `TMUX` names (or the default one), with a wait limit of `seconds` for each subcommand.
    pub fn new(seconds: u64) -> Tmux {
        Tmux {
            program: PathBuf::from("tmux"),
            server: Vec::new(),
            seconds,
            sequence_seconds: SEQUENCE_SECONDS,
        }
    }

    /// The same, selecting the server by `args` (the `-L` / `-S` arguments of the launcher's passthrough).
    #[must_use]
    pub fn with_server_args(mut self, args: Vec<String>) -> Tmux {
        self.server = args;
        self
    }

    /// The same, selecting the server at the socket path `socket` (`-S`).
    #[must_use]
    pub fn at_socket(self, socket: &Path) -> Tmux {
        self.with_server_args(vec!["-S".to_string(), socket.display().to_string()])
    }

    /// The `-L` / `-S` arguments that select the server, for a command that runs `tmux` itself.
    pub fn server_args(&self) -> &[String] {
        &self.server
    }

    /// The same, with the limit of a sequence replaced (a unit test cannot wait `SEQUENCE_SECONDS`).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_sequence_seconds(mut self, seconds: u64) -> Tmux {
        self.sequence_seconds = seconds;
        self
    }

    /// The same, started as `program` (a unit test places a program that stands in for tmux).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_program(mut self, program: &Path) -> Tmux {
        self.program = program.to_path_buf();
        self
    }

    /// Runs `args` after the server arguments and gives what tmux printed, whatever its code was. Err only when tmux was not started or was cut off.
    fn exec(&self, args: &[&str], seconds: u64, sequence: bool) -> Result<Done, Error> {
        let mut all: Vec<&str> = self.server.iter().map(String::as_str).collect();
        all.extend_from_slice(args);
        run(&self.program, &all, Path::new("."), seconds).map_err(|failure| match failure {
            Failure::Spawn(err) => Error::Spawn(err),
            Failure::Timeout => Error::Timeout { seconds, sequence },
        })
    }

    fn refused(args: &[&str], done: &Done) -> Error {
        Error::Refused {
            subcommand: args.first().copied().unwrap_or("").to_string(),
            code: done.code,
            output: format!("{}{}", done.stdout, done.stderr).trim().to_string(),
        }
    }

    /// The standard output of the subcommand `args` (leading and trailing whitespace removed).
    pub fn out(&self, args: &[&str]) -> Result<String, Error> {
        let done = self.exec(args, self.seconds, false)?;
        if done.success() {
            Ok(done.stdout.trim().to_string())
        } else {
            Err(Tmux::refused(args, &done))
        }
    }

    /// Hands a built sequence (`command[0]` is `tmux`, as `restart::record::tmux_args` builds it) to the server and waits at most `SEQUENCE_SECONDS` for the server to take it.
    pub fn send(&self, command: &[String]) -> Result<(), Error> {
        let args: Vec<&str> = command.iter().skip(1).map(String::as_str).collect();
        let done = self.exec(&args, self.sequence_seconds, true)?;
        if done.success() {
            Ok(())
        } else {
            Err(Tmux::refused(&args, &done))
        }
    }

    /// What tmux says to `args`, for a question about whether something is there: None when it said that it is not (or tmux is not installed), Err when it did not say.
    pub fn ask(&self, args: &[&str]) -> Result<Option<String>, Unanswered> {
        match self.out(args) {
            Ok(text) => Ok(Some(text)),
            Err(Error::Timeout { seconds, .. }) => Err(Unanswered::Late { seconds }),
            Err(Error::Spawn(err)) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(Error::Refused { output, .. }) if says_absent(&output) => Ok(None),
            Err(err) => Err(Unanswered::Failed {
                reason: err.to_string(),
            }),
        }
    }

    /// Whether the session named exactly `name` exists.
    pub fn has_session(&self, name: &str) -> Result<bool, Unanswered> {
        Ok(self.ask(&["has-session", "-t", &format!("={name}")])?.is_some())
    }

    /// The pid of the shell of the pane `pane`. None if unreadable.
    pub fn pane_pid(&self, pane: &str) -> Result<Option<i64>, Unanswered> {
        let text = self.ask(&["display-message", "-p", "-t", pane, "#{pane_pid}"])?;
        Ok(text.filter(|text| is_number(text)).and_then(|text| text.parse().ok()))
    }

    /// The width of the pane `pane` in columns. None if unreadable.
    pub fn pane_width(&self, pane: &str) -> Result<Option<u32>, Unanswered> {
        let text = self.ask(&["display-message", "-p", "-t", pane, "#{pane_width}"])?;
        Ok(text.filter(|text| is_number(text)).and_then(|text| text.parse().ok()))
    }

    /// The command the pane `pane` was started with (`#{pane_start_command}`, which a `respawn-pane` without a command runs again). None if unreadable or empty: a pane opened without a command has none.
    pub fn pane_start_command(&self, pane: &str) -> Result<Option<String>, Unanswered> {
        self.query(pane, "#{pane_start_command}")
    }

    /// The output of `tmux display-message -p -t <target> <format>`. None if unreadable or empty.
    pub fn query(&self, target: &str, format: &str) -> Result<Option<String>, Unanswered> {
        let text = self.ask(&["display-message", "-p", "-t", target, format])?;
        Ok(text.filter(|text| !text.is_empty()))
    }

    /// The pane's `<session name>:<window id>.<pane id>` (the same form as the `tmux` field of ~/.claude/sessions). None if that pane does not exist.
    /// display-message ends with 0 even when the `-t` pane does not exist and outputs `:.` with the fields empty, so it is judged by whether the trailing pane id is
    /// the same as the one pointed at (measured on tmux 3.4).
    pub fn pane_ref(&self, pane: &str) -> Result<Option<String>, Unanswered> {
        let found = self.query(pane, "#{session_name}:#{window_id}.#{pane_id}")?;
        Ok(found.filter(|found| found.ends_with(&format!(".{pane}"))))
    }

    /// The pid of the tmux server this one reaches, as digits. None if unreadable.
    pub fn server_pid(&self) -> Result<Option<String>, Unanswered> {
        let text = self.ask(&["display-message", "-p", "#{pid}"])?;
        Ok(text.filter(|text| is_number(text)))
    }
}

/// Whether `text` is a pid or a number as digits only (not empty, no sign, no space).
pub fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

// How long a question to tmux waits, one name for each use. tmux is a local process and answers at once on an idle machine; on an overloaded one a command said that a pane was not there while it was,
// which is what a query cut off at 2 seconds gives (→ docs/decisions/architecture.md#tmux-が答えないことは無いことと分ける). Measured on 2026-12-27 (tmux 3.4), one query to a private server every half
// second while three clones ran `check --harness` at once and the load average rose to 135: 742 queries, median 0.009 s, 99th percentile 0.41 s, maximum 0.88 s. The load of the run that first
// failed was higher (250), and nothing was timed in it.

/// A command that a person or an agent runs once, and a hook that runs beside the session (`async`): it has nothing else to do, so it waits.
pub const COMMAND_SECONDS: u64 = 10;

/// A hook or a check that only informs: it holds up the start of a session, and "not known" is a fine thing for it to say.
pub const PROBE_SECONDS: u64 = 2;

/// The dashboard, which asks again and again and must not stop its screen.
pub const WATCH_SECONDS: u64 = 2;

/// The tmux that `TMUX` names (or the default one), for a command's queries about panes.
pub fn here() -> Tmux {
    Tmux::new(COMMAND_SECONDS)
}

/// The same server, asked by a hook or a check that only informs.
pub fn probe() -> Tmux {
    Tmux::new(PROBE_SECONDS)
}

/// The tmux session name in a pane ref (`<session name>:<window id>.<pane id>`).
pub fn tmux_session(pane_ref: &str) -> &str {
    pane_ref.split_once(':').map_or(pane_ref, |(session, _)| session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use std::fs;
    use std::process::{Command, Stdio};

    #[test]
    fn tmux_session_is_the_part_before_the_colon() {
        assert_eq!(tmux_session("main:@1.%3"), "main");
        assert_eq!(tmux_session("no-colon"), "no-colon");
    }

    #[test]
    fn a_pid_text_is_only_digits() {
        assert!(is_number("4242"));
        for text in ["", "42a", "-1", " 7", "4 2"] {
            assert!(!is_number(text), "{text:?}");
        }
    }

    /// A throwaway tmux server on its own socket, killed on drop. Every call names the socket with `-S`, so a test that runs inside a user's tmux (with `TMUX` set) never
    /// reaches the user's server.
    struct Server {
        dir: TempDir,
    }

    impl Server {
        /// None when there is no tmux.
        fn start() -> Option<Server> {
            let there = Command::new("tmux").arg("-V").output().is_ok();
            if !crate::not_run::have(&[("tmux", there)], "the pair with a throwaway tmux server") {
                return None;
            }
            Some(Server {
                dir: TempDir::new("tmux-wrapper").expect("a directory"),
            })
        }

        fn socket(&self) -> PathBuf {
            self.dir.path.join("sock")
        }

        fn handle(&self) -> Tmux {
            Tmux::new(5).at_socket(&self.socket())
        }

        /// Runs tmux against this server directly (not through the wrapper), to see what the wrapper did.
        fn raw(&self, args: &[&str]) -> String {
            let done = Command::new("tmux")
                .arg("-S")
                .arg(self.socket())
                .args(args)
                .stdin(Stdio::null())
                .output()
                .expect("tmux");
            String::from_utf8_lossy(&done.stdout).trim().to_string()
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = Command::new("tmux")
                .arg("-S")
                .arg(self.socket())
                .arg("kill-server")
                .stdin(Stdio::null())
                .output();
        }
    }

    /// An executable that stands in for tmux and writes its arguments, one per line, to `log` before it runs `then`.
    fn stand_in(dir: &Path, then: &str) -> (PathBuf, PathBuf) {
        let program = dir.join("fake-tmux");
        let log = dir.join("argv");
        crate::process::test_exec::write_exec(
            &program,
            &format!(
                "#!/bin/sh\nfor arg in \"$@\"; do printf '%s\\n' \"$arg\" >> '{}'; done\n{then}\n",
                log.display()
            ),
        );
        (program, log)
    }

    #[test]
    fn a_subcommand_that_succeeds_gives_its_output_on_the_server_named_by_the_socket() {
        let Some(server) = Server::start() else {
            return;
        };
        let tmux = server.handle();
        tmux.out(&["new-session", "-d", "-s", "wrapped", "-x", "80", "-y", "24", "sleep 30"])
            .expect("a session");
        // Passing example: it reached the server at the socket, and the output has no surrounding whitespace.
        assert_eq!(server.raw(&["list-sessions", "-F", "#{session_name}"]), "wrapped");
        assert_eq!(
            tmux.out(&["list-sessions", "-F", "#{session_name}"]).unwrap(),
            "wrapped"
        );
        assert_eq!(tmux.has_session("wrapped"), Ok(true));
        assert_eq!(tmux.has_session("wrap"), Ok(false), "a name is matched exactly");
        let pane = tmux
            .out(&["display-message", "-p", "-t", "wrapped", "#{pane_id}"])
            .unwrap();
        assert!(matches!(tmux.pane_pid(&pane), Ok(Some(pid)) if pid > 0));
        assert_eq!(tmux.pane_width(&pane), Ok(Some(80)));
        assert!(matches!(tmux.server_pid(), Ok(Some(pid)) if is_number(&pid)));
        // Failing example: another server (another socket) has no such session.
        let other = Server::start().expect("tmux");
        assert_eq!(other.handle().has_session("wrapped"), Ok(false));
        assert_eq!(other.handle().pane_pid(&pane), Ok(None));
        assert_eq!(other.handle().pane_width(&pane), Ok(None));
    }

    #[test]
    fn the_server_arguments_come_before_the_subcommand_and_nothing_is_added_for_the_default_server() {
        let dir = TempDir::new("tmux-wrapper-argv").expect("a directory");
        let (program, log) = stand_in(&dir.path, "exit 0");
        let read = |tmux: &Tmux| {
            let _ = fs::remove_file(&log);
            tmux.out(&["list-sessions"]).expect("the stand-in succeeds");
            fs::read_to_string(&log).unwrap()
        };
        // (the wrapper, the arguments the program received)
        assert_eq!(read(&Tmux::new(5).with_program(&program)), "list-sessions\n");
        assert_eq!(
            read(&Tmux::new(5).with_program(&program).at_socket(Path::new("/tmp/s.sock"))),
            "-S\n/tmp/s.sock\nlist-sessions\n"
        );
        assert_eq!(
            read(
                &Tmux::new(5)
                    .with_program(&program)
                    .with_server_args(vec!["-L".to_string(), "label".to_string()])
            ),
            "-L\nlabel\nlist-sessions\n"
        );
    }

    #[test]
    fn a_label_server_is_reached_by_dash_l() {
        if Command::new("tmux").arg("-V").output().is_err() {
            crate::not_run::tool("tmux", "the pair with a label server");
            return;
        }
        let label = format!("agents-harness-test-{}", std::process::id());
        let tmux = Tmux::new(5).with_server_args(vec!["-L".to_string(), label.clone()]);
        let raw = |args: &[&str]| {
            let done = Command::new("tmux")
                .args(["-L", &label])
                .args(args)
                .stdin(Stdio::null())
                .output()
                .expect("tmux");
            String::from_utf8_lossy(&done.stdout).trim().to_string()
        };
        let result = tmux.out(&["new-session", "-d", "-s", "labeled", "sleep 30"]);
        let seen = raw(&["list-sessions", "-F", "#{session_name}"]);
        let _ = raw(&["kill-server"]);
        result.expect("a session");
        assert_eq!(seen, "labeled");
    }

    #[test]
    fn the_four_ways_a_run_ends_are_told_apart_and_worded() {
        let dir = TempDir::new("tmux-wrapper-failures").expect("a directory");
        let started = std::time::Instant::now();
        // Exit code other than 0: the code and what the program wrote are kept, and the wording names the subcommand.
        let (refusing, _) = stand_in(&dir.path, "echo out; echo err >&2; exit 3");
        match Tmux::new(5).with_program(&refusing).out(&["kill-pane", "-t", "%1"]) {
            Err(Error::Refused {
                subcommand,
                code,
                output,
            }) => assert_eq!(
                (subcommand.as_str(), code, output.as_str()),
                ("kill-pane", Some(3), "out\nerr")
            ),
            other => panic!("{other:?}"),
        }
        // Ended by a signal: the code is None and the wording says so.
        let (signaled, _) = stand_in(&dir.path, "kill -TERM $$");
        let err = Tmux::new(5).with_program(&signaled).out(&["list-panes"]).unwrap_err();
        assert!(matches!(err, Error::Refused { code: None, .. }), "{err:?}");
        assert!(
            err.to_string().contains(&msg!("tmux.signaled", "シグナルで終わった")),
            "{err}"
        );
        // Cannot be started: every reader of the wrapper sees "not there" and not a panic.
        let missing = Tmux::new(5).with_program(&dir.path.join("no-such-tmux"));
        assert!(matches!(missing.out(&["list-panes"]), Err(Error::Spawn(_))));
        assert_eq!(missing.has_session("x"), Ok(false));
        assert_eq!((missing.pane_pid("%1"), missing.server_pid()), (Ok(None), Ok(None)));
        assert!(matches!(missing.send(&["tmux".to_string()]), Err(Error::Spawn(_))));
        // Does not answer: cut off at the limit of the call, and the wording gives the limit. A built sequence is cut off at its own limit and says the sequence may still run.
        let (silent, _) = stand_in(&dir.path, "exec sleep 600");
        let silent_tmux = Tmux::new(1).with_program(&silent).with_sequence_seconds(2);
        let err = silent_tmux.out(&["list-panes"]).unwrap_err();
        assert!(
            matches!(
                err,
                Error::Timeout {
                    seconds: 1,
                    sequence: false
                }
            ),
            "{err:?}"
        );
        let plain = err.to_string();
        assert!(plain.contains('1') && !plain.contains("--status"), "{plain}");
        // A question that is cut off is neither yes nor no.
        let late = Unanswered::Late { seconds: 1 };
        assert_eq!(silent_tmux.has_session("x"), Err(late.clone()));
        assert_eq!(silent_tmux.pane_pid("%1"), Err(late.clone()));
        assert_eq!(late.to_string(), plain);
        let command = ["tmux", "run-shell", "-b"].map(ToString::to_string);
        let err = silent_tmux.send(&command).unwrap_err();
        assert!(
            matches!(
                err,
                Error::Timeout {
                    seconds: 2,
                    sequence: true
                }
            ),
            "{err:?}"
        );
        let sequence = err.to_string();
        assert!(
            sequence.contains('2') && sequence.contains("harness restart --status"),
            "{sequence}"
        );
        assert!(
            started.elapsed() < crate::test_support::EVENT_LIMIT,
            "the cut-off did not stop the wait"
        );
    }

    #[test]
    fn a_built_sequence_is_handed_to_the_server_without_its_program_name_and_a_refusal_names_its_first_word() {
        let dir = TempDir::new("tmux-wrapper-send").expect("a directory");
        let (program, log) = stand_in(&dir.path, "exit 0");
        let command: Vec<String> = ["tmux", "run-shell", "-b", "-t", "%1", "set-option -p x y"]
            .iter()
            .map(ToString::to_string)
            .collect();
        Tmux::new(5).with_program(&program).send(&command).expect("accepted");
        assert_eq!(
            fs::read_to_string(&log).unwrap(),
            "run-shell\n-b\n-t\n%1\nset-option -p x y\n"
        );
        // Failing example: a refusal is worded with the subcommand and the code.
        let (refusing, _) = stand_in(&dir.path, "echo no server >&2; exit 1");
        let err = Tmux::new(5).with_program(&refusing).send(&command).unwrap_err();
        assert!(matches!(err, Error::Refused { code: Some(1), .. }), "{err:?}");
        let text = err.to_string();
        assert!(
            text.contains("run-shell") && (text.contains("(1)") || text.contains("（1）")),
            "{text}"
        );
        assert!(text.contains("no server"), "{text}");
    }

    #[test]
    fn only_words_that_say_the_thing_is_not_there_are_read_as_absent() {
        let dir = TempDir::new("tmux-wrapper-absent").expect("a directory");
        // (what the stand-in refuses with, whether that says "not there")
        let rows = [
            ("can't find session: x", true),
            ("can't find pane: %999", true),
            ("can't find window: x", true),
            ("no such pane: %999", true),
            ("invalid option: @none", true),
            ("no server running on /tmp/s", true),
            ("error connecting to /tmp/s (No such file or directory)", true),
            ("error connecting to /tmp/s (Connection refused)", true),
            ("error connecting to /tmp/s (Permission denied)", false),
            ("error connecting to /tmp/s (Operation not permitted)", false),
            ("server exited unexpectedly", false),
            ("lost server", false),
            ("", false),
        ];
        for (words, absent) in rows {
            let (program, _) = stand_in(&dir.path, &format!("echo \"{words}\" >&2; exit 1"));
            let got = Tmux::new(5).with_program(&program).has_session("x");
            match got {
                Ok(there) => assert!(absent && !there, "{words:?}: {there}"),
                Err(Unanswered::Failed { reason }) => assert!(!absent && reason.contains(words), "{words:?}: {reason}"),
                Err(late) => panic!("{words:?}: {late:?}"),
            }
        }
        // A tmux that is there and cannot be started (here, not executable) says nothing either.
        let unrunnable = dir.path.join("not-executable");
        fs::write(&unrunnable, "").expect("a file");
        let got = Tmux::new(5).with_program(&unrunnable).has_session("x");
        assert!(matches!(got, Err(Unanswered::Failed { .. })), "{got:?}");
    }
}
