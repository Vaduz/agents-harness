//! `harness start --web`: the window that runs ttyd (a tool that opens a terminal in a browser) and attaches to the session.
//!
//! ttyd listens only on the loopback address, accepts input, and refuses a WebSocket from another origin. The credentials and the URL arguments are not used
//! (→ docs/decisions/restart.md#harness-start---web-は-ttyd-の-window-を足す). The tool is not declared in `.config/mise/conf.d/harness-tools.toml`: this
//! module looks at whether the version the harness decided on is installed, and installs it with mise only when `--web` is given. Only the install location of mise is written.
//!
//! The pieces that need no I/O (`window_argv`, `port_from`, `listen_problem`) are kept apart from the ones that start mise and tmux, so that the decision table runs without them.

use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::config::{self, defaults};
use crate::msg;
use crate::pin::exe::is_executable;
use crate::pin::mise::{INSTALL_TIMEOUT, last_line, mise_help, run_mise};
use crate::process::tmux::{Tmux, Unanswered};

/// The tool name that mise installs (the aqua registry entry of tsl0922/ttyd).
pub const TOOL: &str = "aqua:tsl0922/ttyd";
/// The version the harness decided on (the latest Release of tsl0922/ttyd at the time of the decision, 2026-11-03).
pub const VERSION: &str = "1.7.7";
/// The name of the window that runs ttyd.
pub const WINDOW: &str = "web";
/// The address ttyd listens on. `-i lo` is not used: it binds the address of the interface `lo` as the machine names it, not `127.0.0.1` (measured with ttyd 1.7.7 in WSL2:
/// `ss -ltnp` showed 10.255.255.254).
pub const HOST: &str = "127.0.0.1";

/// How the mise tool is written, with the version.
pub fn spec() -> String {
    format!("{TOOL}@{VERSION}")
}

/// The URL that the browser opens.
pub fn url(port: u16) -> String {
    format!("http://{HOST}:{port}/")
}

/// The port from the integer of the settings. Err is the reason: a port is 1 to 65535.
pub fn port_from(number: i64) -> Result<u16, String> {
    match u16::try_from(number) {
        Ok(port) if port >= 1 => Ok(port),
        _ => Err(msg!(
            "start.web_port_invalid",
            "[launch] の web_port（{port}）は 1 から 65535 の整数にする",
            port = number
        )),
    }
}

/// Reads `[launch] web_port`. A value of the wrong type and an unreadable config are not read as the default but returned as the reason.
pub fn read_port() -> Result<u16, String> {
    let values = config::section::values_strict("launch", &defaults::defaults("launch")).map_err(|why| {
        msg!(
            "start.web_port_unreadable",
            "設定を読めないので、[launch] の web_port が分からない（{why}）",
            why = why
        )
    })?;
    port_from(config::typed::int(&values, "WEB_PORT"))
}

/// The command of the window, as separate arguments (tmux runs them without a shell, so nothing is quoted). `ttyd` is the program (the full path of the installed one),
/// `socket` is the `-L` / `-S` of the launcher (the inner tmux must name the same server), and `session` is the session name.
///
/// - `env -u TMUX -u TMUX_PANE`: the window runs in the pane of the tmux, so `TMUX` is set, and the inner `tmux attach-session` refuses it as a nested one.
/// - `-i 127.0.0.1`: only this machine. `-W`: the browser may write to the terminal. `-O`: a WebSocket from another origin is refused.
/// - `-f ignore-size`: the attached client does not decide the size of a window, so a phone does not change the display on the PC.
/// - Neither `-c` (credentials) nor `-a` (URL arguments) is passed: a credential on the command line shows in `ps`, and `-a` passes URL text to the command.
///
/// Err is the reason an argument cannot be passed: tmux reads an argument that ends with `;` as the separator of commands.
pub fn window_argv(ttyd: &str, port: u16, socket: &[String], session: &str) -> Result<Vec<String>, String> {
    let mut argv: Vec<String> = ["env", "-u", "TMUX", "-u", "TMUX_PANE", ttyd, "-i", HOST, "-p"]
        .iter()
        .map(|part| (*part).to_string())
        .collect();
    argv.push(port.to_string());
    argv.extend(["-W", "-O", "tmux"].iter().map(|part| (*part).to_string()));
    argv.extend(socket.iter().cloned());
    argv.extend(
        ["attach-session", "-f", "ignore-size", "-t"]
            .iter()
            .map(|part| (*part).to_string()),
    );
    argv.push(format!("={session}"));
    match argv.iter().find(|part| part.ends_with(';')) {
        Some(part) => Err(msg!(
            "start.web_semicolon",
            "ttyd のウィンドウのコマンドに、`;` で終わる引数（{part}）は渡せない（tmux がコマンドの区切りと解釈する）",
            part = part
        )),
        None => Ok(argv),
    }
}

/// The reason ttyd cannot listen on the port, if it cannot. `error` is what binding the loopback address gave. A port that another process uses is `AddrInUse`, and the process is never touched.
pub fn listen_problem(port: u16, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::AddrInUse {
        msg!(
            "start.web_port_in_use",
            "ポート {port} を別のプロセスが使っているので、ttyd を起動しない（そのプロセスは変更しない）。[launch] の web_port を変えるか、そのプロセスを終了させてから実行し直す",
            port = port
        )
    } else {
        msg!(
            "start.web_port_unusable",
            "ポート {port} で待ち受けられないので、ttyd を起動しない: {err}",
            port = port,
            err = error
        )
    }
}

/// Whether the loopback port is free: binds it and drops it at once.
pub fn port_problem(port: u16) -> Option<String> {
    TcpListener::bind((HOST, port))
        .err()
        .map(|error| listen_problem(port, &error))
}

/// The state of ttyd on this machine.
#[derive(Debug, PartialEq, Eq)]
pub enum Ttyd {
    /// The decided version is installed: the full path of the executable.
    Ready(PathBuf),
    /// It is not installed, and mise can install it.
    Missing,
    /// It is not installed, and mise is absent.
    NoMise,
}

/// Looks at whether the decided version is installed (`mise where`, which only reads). The executable is directly under the location, and its name is `ttyd` (measured with mise 2026.10.17:
/// the asset `ttyd.x86_64` is renamed).
pub fn locate(root: &Path) -> Ttyd {
    if crate::pin::mise::find_mise().is_none() {
        return Ttyd::NoMise;
    }
    let Some(done) = run_mise(root, &["where", &spec()], 60) else {
        return Ttyd::NoMise;
    };
    let place = done.stdout.lines().map(str::trim).rfind(|line| !line.is_empty());
    match place {
        Some(place) if done.success() && is_executable(&Path::new(place).join("ttyd")) => {
            Ttyd::Ready(Path::new(place).join("ttyd"))
        }
        _ => Ttyd::Missing,
    }
}

/// The executable of ttyd, installing the decided version with mise if it is not there. Err is the reason to stop: mise is absent (with how to install it), or the install failed.
pub fn ensure(root: &Path) -> Result<PathBuf, String> {
    match locate(root) {
        Ttyd::Ready(path) => return Ok(path),
        Ttyd::NoMise => {
            return Err(msg!(
                "start.web_no_mise",
                "ttyd が無く、インストールに使う mise も無いので、--web は使えない（{help}）",
                help = mise_help()
            ));
        }
        Ttyd::Missing => {}
    }
    eprintln!(
        "{}",
        msg!(
            "start.web_installing",
            "ttyd {version} を mise でインストールする（mise install {spec}。mise.toml は書かない）",
            version = VERSION,
            spec = spec()
        )
    );
    let done = run_mise(root, &["install", &spec()], INSTALL_TIMEOUT).ok_or_else(|| {
        msg!(
            "start.web_install_unavailable",
            "mise を起動できない（{help}）",
            help = mise_help()
        )
    })?;
    if !done.success() {
        return Err(msg!(
            "start.web_install_failed",
            "mise で ttyd {version} をインストールできない: {why}",
            version = VERSION,
            why = last_line(&done)
        ));
    }
    match locate(root) {
        Ttyd::Ready(path) => Ok(path),
        _ => Err(msg!(
            "start.web_install_missing",
            "mise install は終了したが、ttyd の実行ファイルが無い（mise where {spec} で確認する）",
            spec = spec()
        )),
    }
}

/// Whether the session `session` has the window `WINDOW`.
pub fn window_exists(tmux: &Tmux, session: &str) -> Result<bool, Unanswered> {
    let names = tmux.ask(&["list-windows", "-t", &format!("={session}"), "-F", "#{window_name}"])?;
    Ok(names.is_some_and(|names| names.lines().any(|name| name == WINDOW)))
}

/// What `--web` has to do for the session, decided before tmuxp runs so that a failure leaves no half-built session.
#[derive(Debug, PartialEq, Eq)]
pub enum Task {
    /// The session has the window already: nothing is added.
    Present,
    /// Add the window with this ttyd executable.
    Add(PathBuf),
}

/// Prepares `--web` before anything is built: if the session already has the window there is nothing to do (the port is ttyd's own, so it is not tried); otherwise
/// ttyd is made ready (installed if missing) and the port is tried. Err is the reason to stop.
pub fn prepare(root: &Path, tmux: &Tmux, session: &str, port: u16, session_exists: bool) -> Result<Task, String> {
    // The clones are prepared by now, so the reason does not say that nothing was done.
    if session_exists && window_exists(tmux, session).map_err(|unanswered| unanswered.to_string())? {
        println!(
            "{}",
            msg!(
                "start.web_present",
                "ttyd のウィンドウ {window} はすでにあるので、追加しない。ブラウザで開く: {url}",
                window = WINDOW,
                url = url(port)
            )
        );
        return Ok(Task::Present);
    }
    if let Some(problem) = port_problem(port) {
        return Err(problem);
    }
    ensure(root).map(Task::Add)
}

/// How long to wait for ttyd to listen.
const LISTEN_WAIT: Duration = Duration::from_secs(5);

/// Adds the window `WINDOW` to the session and waits until ttyd listens. Err is the reason: tmux refused the window, or ttyd ended at once (the window is gone).
/// The window is made with `-d`, so the window the person looks at does not change.
pub fn open(tmux: &Tmux, root: &Path, session: &str, port: u16, ttyd: &Path) -> Result<(), String> {
    let argv = window_argv(&ttyd.to_string_lossy(), port, tmux.server_args(), session)?;
    let target = format!("={session}:");
    let directory = root.to_string_lossy().to_string();
    let mut args: Vec<&str> = vec!["new-window", "-d", "-t", &target, "-n", WINDOW, "-c", &directory, "--"];
    args.extend(argv.iter().map(String::as_str));
    tmux.out(&args)?;
    let started = Instant::now();
    while started.elapsed() < LISTEN_WAIT {
        if TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(200),
        )
        .is_ok()
        {
            println!(
                "{}",
                msg!(
                    "start.web_opened",
                    "ttyd のウィンドウ {window} を追加した。ブラウザで開く: {url}",
                    window = WINDOW,
                    url = url(port)
                )
            );
            return Ok(());
        }
        // Not known is not "gone": the wait goes on.
        if matches!(window_exists(tmux, session), Ok(false)) {
            return Err(msg!(
                "start.web_ended",
                "ttyd が起動の直後に終了した（ウィンドウ {window} が無い）。ポート {port} と ttyd のバージョンを確認する",
                window = WINDOW,
                port = port
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(msg!(
        "start.web_no_listen",
        "ttyd のウィンドウを追加したが、{seconds} 秒たってもポート {port} で待ち受けない。ウィンドウの表示を確認する",
        seconds = LISTEN_WAIT.as_secs(),
        port = port
    ))
}

#[cfg(test)]
mod tests {
    //! The decision table of the window command, the port, and the stop reasons.
    use super::*;
    use crate::test_support::strings;

    fn argv(socket: &[&str]) -> Vec<String> {
        window_argv("/x/ttyd", 7700, &strings(socket), "repo").unwrap()
    }

    #[test]
    fn the_window_command_listens_on_loopback_and_checks_the_origin() {
        let got = argv(&[]);
        let line = got.join(" ");
        assert_eq!(
            line,
            "env -u TMUX -u TMUX_PANE /x/ttyd -i 127.0.0.1 -p 7700 -W -O tmux attach-session -f ignore-size -t =repo"
        );
    }

    #[test]
    fn the_window_command_never_carries_a_credential_or_a_url_argument() {
        // Failing examples: -c / --credential / -a / --url-arg / -H would put a secret in `ps` or pass URL text on. Passing example: the options that are meant to be there.
        let got = argv(&["-L", "probe"]);
        for banned in ["-c", "--credential", "-a", "--url-arg", "-H", "--auth-header", "lo"] {
            assert!(!got.iter().any(|part| part == banned), "{banned} in {got:?}");
        }
        for wanted in ["-W", "-O", "ignore-size", "127.0.0.1", "=repo"] {
            assert!(got.iter().any(|part| part == wanted), "{wanted} not in {got:?}");
        }
    }

    #[test]
    fn the_inner_tmux_names_the_same_server_as_the_launcher() {
        // Passing example: the socket arguments sit between `tmux` and the subcommand. Failing example: without them, the inner tmux would attach to the default server.
        let with = argv(&["-L", "probe"]).join(" ");
        assert!(with.contains("tmux -L probe attach-session"), "{with}");
        let without = argv(&[]).join(" ");
        assert!(without.contains("tmux attach-session"), "{without}");
    }

    #[test]
    fn the_unset_of_tmux_comes_before_ttyd() {
        // The unset is what lets the inner `tmux attach-session` run in a pane (TMUX is set there, and tmux refuses a nested attach).
        let got = argv(&[]);
        let unset = got.iter().position(|part| part == "TMUX").unwrap();
        let ttyd = got.iter().position(|part| part == "/x/ttyd").unwrap();
        assert!(unset < ttyd, "{got:?}");
        assert_eq!(&got[..2], ["env", "-u"]);
    }

    #[test]
    fn an_argument_that_ends_with_a_semicolon_is_refused() {
        let rows: &[(&str, &str, bool)] = &[
            (
                "failing example: a session name ending in `;` cannot be passed",
                "repo;",
                false,
            ),
            (
                "passing example: a `;` in the middle is not read as a separator",
                "re;po",
                true,
            ),
            ("passing example: an ordinary name", "repo", true),
        ];
        for (label, session, ok) in rows {
            let got = window_argv("/x/ttyd", 7700, &[], session);
            assert_eq!(got.is_ok(), *ok, "{label}: {got:?}");
        }
    }

    #[test]
    fn the_port_is_one_to_65535() {
        let rows: &[(&str, i64, Option<u16>)] = &[
            ("failing example: 0", 0, None),
            ("failing example: negative", -1, None),
            ("failing example: 65536", 65536, None),
            ("passing example: the default", 7681, Some(7681)),
            ("passing example: 1", 1, Some(1)),
            ("passing example: 65535", 65535, Some(65535)),
        ];
        for (label, number, want) in rows {
            assert_eq!(port_from(*number).ok(), *want, "{label}");
        }
    }

    #[test]
    fn a_port_that_another_process_uses_stops_with_a_reason_and_a_free_one_does_not() {
        // Failing example: a listener is on the port. Passing example: a port nobody holds is free. The tests of this crate run side by side and every one of them binds
        // ports, so the port a listener just gave up can be taken by another test at once (measured: the assertion that the same port is free failed in a full run). The free case therefore
        // tries several fresh ports and needs one that answers free, which holds unless the machine has no free port.
        let holder = TcpListener::bind((HOST, 0)).unwrap();
        let port = holder.local_addr().unwrap().port();
        let problem = port_problem(port).expect("the port is held");
        assert!(problem.contains(&port.to_string()), "{problem}");
        let free = (0..20).any(|_| {
            let fresh = TcpListener::bind((HOST, 0)).unwrap().local_addr().unwrap().port();
            port_problem(fresh).is_none()
        });
        assert!(free, "no port answered free in 20 tries");
        // The holder lives until here, so the first half did not depend on the port being free afterwards.
        drop(holder);
    }

    #[test]
    fn the_stop_reason_tells_a_used_port_from_an_unusable_one() {
        let used = std::io::Error::from(std::io::ErrorKind::AddrInUse);
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(listen_problem(80, &used).contains("別のプロセス"));
        assert!(!listen_problem(80, &denied).contains("別のプロセス"));
    }

    #[test]
    fn the_tool_is_written_with_the_decided_version() {
        assert_eq!(spec(), "aqua:tsl0922/ttyd@1.7.7");
        assert_eq!(url(7700), "http://127.0.0.1:7700/");
    }
}
