//! The decision table of `harness start --web`: the window that runs ttyd (→ docs/decisions/restart.md#harness-start---web-は-ttyd-の-window-を足す).
//! Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! ttyd and mise are fakes (shell scripts that record how they were called; the fake ttyd listens on the port it is given, with `python3`). The tmux server is a throwaway one
//! (its socket is under the scratch directory through `TMUX_TMPDIR`), so the user's tmux servers and ports are never touched. A table that needs the machine's tmux, python3 or tmuxp says so and passes when one is absent.

use std::collections::BTreeSet;
use std::fs;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::{TcpListener, TcpStream};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use super::{LAUNCH, fake_tmuxp, fixture_with, run_env};
use crate::common::scene;
use crate::common::{Scratch, fake_bin, text, write};

/// The version and the tool the harness decided on, as `mise` receives them.
const SPEC: &str = "aqua:tsl0922/ttyd@1.7.7";

/// A free port on the loopback address that the kernel does not give by itself, claimed so that no other test process, and no other test of this process, is given the same number.
///
/// In the case where the fake ttyd never listens, nothing holds the port for the whole wait. A number from `ip_local_port_range` can then be given to anything that binds port 0 or connects out, and `start --web` sees a listener
/// that is not its own, so the number is drawn from outside that range (`outside_kernel_range`). Test processes that run at the same time (several `check --harness`) can still draw the same number, so it is claimed with an
/// exclusive advisory lock on the file `agents-harness-start-web-ports/<port>` under the temp directory. The lock is held until the test process ends (the kernel releases it then, so a crashed process leaves no claim),
/// and a number whose lock another open handle holds is drawn again, as is one that something listens on.
/// The files stay after the run (empty, at most one per number); a file that another process may hold is never deleted. They are outside every test's scratch directory, so the tables that compare the scratch tree are not affected.
fn free_port() -> u16 {
    // The claims, kept open for the life of the process: closing a file would release its lock.
    static CLAIMS: Mutex<Vec<fs::File>> = Mutex::new(Vec::new());
    let dir = std::env::temp_dir().join("agents-harness-start-web-ports");
    fs::create_dir_all(&dir).unwrap();
    let range = fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range").ok();
    let numbers = outside_kernel_range(range.as_deref());
    let count = u64::from(numbers.end() - numbers.start()) + 1;
    let mut claims = CLAIMS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    new_port(
        // `RandomState` is seeded at random, which is enough to spread the draws.
        || numbers.start() + (RandomState::new().build_hasher().finish() % count) as u16,
        |port| {
            if TcpListener::bind(("127.0.0.1", port)).is_err() {
                return false;
            }
            claim(&dir, port).map(|file| claims.push(file)).is_some()
        },
    )
}

/// The numbers to draw from, given the text of `ip_local_port_range` (None where there is no such file; then the range is taken to begin at 32768): from 10000 to below the range, or above it when the range begins too low.
fn outside_kernel_range(text: Option<&str>) -> RangeInclusive<u16> {
    let mut ends = text
        .unwrap_or("32768 65535")
        .split_whitespace()
        .map(|end| end.parse::<u16>().unwrap());
    let (low, high) = (ends.next().unwrap(), ends.next().unwrap());
    if low > 11000 {
        10000..=low - 1
    } else {
        high + 1..=u16::MAX
    }
}

#[test]
fn the_ports_of_the_tables_are_outside_the_range_the_kernel_draws_from() {
    assert_eq!(outside_kernel_range(Some("43255\t47350\n")), 10000..=43254);
    assert_eq!(outside_kernel_range(None), 10000..=32767);
    assert_eq!(outside_kernel_range(Some("1024 60999")), 61000..=65535);
}

/// Takes the exclusive lock on the file of `port` under `dir`; `None` when another open handle holds it.
fn claim(dir: &Path, port: u16) -> Option<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(port.to_string()))
        .unwrap();
    file.try_lock().ok().map(|()| file)
}

/// Draws with `draw` until `take` accepts the number, and returns it.
fn new_port(mut draw: impl FnMut() -> u16, mut take: impl FnMut(u16) -> bool) -> u16 {
    loop {
        let port = draw();
        if take(port) {
            return port;
        }
    }
}

#[test]
fn a_port_that_another_process_claimed_is_drawn_again() {
    let scratch = Scratch::new("web-port-claim");
    let dir = scratch.path.join("claims");
    fs::create_dir_all(&dir).unwrap();
    // The other process: it holds the claim of 5 (a second open handle holds the lock, as a handle of another process would).
    let other = claim(&dir, 5).unwrap();
    // Failing example: the draw gives 5, but 5 is claimed; the next number, 7, is taken.
    let mut draws = [5, 5, 7].into_iter();
    let mut mine = Vec::new();
    let port = new_port(
        || draws.next().unwrap(),
        |port| claim(&dir, port).map(|file| mine.push(file)).is_some(),
    );
    assert_eq!(port, 7);
    // Passing example: a number nobody claimed is returned as it is, and then it is claimed for the one who took it.
    assert_eq!(
        new_port(|| 9, |port| claim(&dir, port).map(|file| mine.push(file)).is_some()),
        9
    );
    assert!(claim(&dir, 9).is_none());
    // The release at the end of the handle is not checked here: another test of this process may be forking at this moment, and the child holds a copy of the handle until it execs.
    drop(other);
}

#[test]
fn ports_drawn_at_the_same_time_are_all_different() {
    let ports: Vec<u16> = (0..16)
        .map(|_| std::thread::spawn(free_port))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    let distinct: BTreeSet<u16> = ports.iter().copied().collect();
    assert_eq!(distinct.len(), ports.len(), "{ports:?}");
}

/// The directory of the first executable named `name` on this process's PATH.
fn tool_dir(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find(|dir| dir.join(name).is_file())
}

/// Whether the machine has tmux and python3 (the fake ttyd listens with python3). The line says what was not run.
fn have_tools(label: &str) -> bool {
    crate::common::not_run::have(
        &[
            ("tmux", tool_dir("tmux").is_some()),
            ("python3", tool_dir("python3").is_some()),
        ],
        &format!("the real run of start --web ({label})"),
    )
}

/// What the fakes share: the scratch directory, the clone, the directory of the fakes, and the port.
// This `Scene` takes only the base of the environment from `common::scene` (`isolated`) and not `SceneCore`: its tmux server is on the default socket under `TMUX_TMPDIR` (no `-S`), it has no watchdog and no
// origin, its PATH is the fakes' directory only, and its commands do not carry `SHELL`, `MOCK_DIR`, `GIT_CONFIG_*` or the language variable; taking the core would change the environment these tables run in.
struct Scene {
    scratch: Scratch,
    root: PathBuf,
    path: String,
    port: u16,
    /// Where mise puts ttyd once it is installed (the fake mise answers `where` with it).
    place: PathBuf,
}

impl Scene {
    /// A clone whose `[launch]` carries `web_port`, with a fake mise and a fake tmuxp in front of PATH. The fake ttyd is installed when `installed` is true;
    /// otherwise the fake mise puts it in place on `install`.
    fn new(label: &str, installed: bool) -> Scene {
        let scratch = Scratch::new(label);
        let port = free_port();
        let root = fixture_with(&scratch, Some(true), &format!("{LAUNCH}web_port = {port}\n"));
        let (_, _) = fake_tmuxp(&scratch);
        let dir = scratch.path.join("fakebin");
        let place = scratch.path.join("mise-installs/ttyd");
        let source = scratch.path.join("ttyd-source");
        let called = scratch.path.join("ttyd-called");
        let envs = scratch.path.join("ttyd-env");
        // The fake ttyd records its arguments and the `TMUX` variables it was given, and listens on the port after `-p`.
        write(
            &scratch.path,
            "ttyd-source",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nenv | grep -E '^(TMUX|TMUX_PANE)=' >> '{}'\nport=\nwhile [ $# -gt 0 ]; do [ \"$1\" = -p ] && port=$2; shift; done\nexec python3 -c 'import socket,sys,time\ns=socket.socket()\ns.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind((\"127.0.0.1\",int(sys.argv[1])))\ns.listen(5)\ntime.sleep(120)' \"$port\"\n",
                called.display(),
                envs.display()
            ),
        );
        let log = scratch.path.join("mise-log");
        fake_bin(
            &dir,
            "mise",
            &format!(
                "printf '%s\\n' \"$*\" >> '{log}'\ncase \"$1\" in\n  where) if [ -x '{place}/ttyd' ]; then echo '{place}'; exit 0; fi; echo 'mise ERROR {SPEC} not installed' >&2; exit 1;;\n  install) mkdir -p '{place}'; cp '{source}' '{place}/ttyd'; chmod +x '{place}/ttyd'; exit 0;;\nesac\nexit 3",
                log = log.display(),
                place = place.display(),
                source = source.display(),
            ),
        );
        let scene = Scene {
            path: format!("{}:/usr/bin:/bin", dir.display()),
            scratch,
            root,
            port,
            place,
        };
        if installed {
            fs::create_dir_all(&scene.place).unwrap();
            fs::copy(source, scene.place.join("ttyd")).unwrap();
            let status = Command::new("chmod")
                .arg("+x")
                .arg(scene.place.join("ttyd"))
                .status()
                .unwrap();
            assert!(status.success());
        }
        scene
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.scratch.path.join(name)).unwrap_or_default()
    }

    /// `harness start <args>` in the clone, with the scene's PATH.
    fn start(&self, args: &[&str]) -> std::process::Output {
        run_env(&self.scratch, &self.root, args, &self.path, &[])
    }

    /// The throwaway tmux server (the default socket under the scratch directory).
    fn tmux(&self, args: &[&str]) -> String {
        let done = scene::isolated("tmux", &self.root, &self.path, &self.scratch.path)
            .args(args)
            .output()
            .expect("tmux");
        text(&done.stdout)
    }

    /// The names of the windows of the session `repo` (empty if there is no session).
    fn windows(&self) -> Vec<String> {
        self.tmux(&["list-windows", "-t", "=repo", "-F", "#{window_name}"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn session(&self) {
        self.tmux(&["new-session", "-d", "-s", "repo", "-x", "80", "-y", "24", "sleep 120"]);
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.tmux(&["kill-server"]);
    }
}

/// Every file under `dir` with its size, for the check that `--check` wrote nothing.
fn tree(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        // The fake mise writes the log of how it was called; that is the record the table reads, not something the launcher wrote.
        if path.file_name().is_some_and(|name| name == "mise-log") {
            continue;
        }
        if path.is_dir() {
            out.extend(tree(&path));
        } else {
            out.push((path.clone(), fs::metadata(&path).map_or(0, |meta| meta.len())));
        }
    }
    out.sort();
    out
}

#[test]
fn check_lists_the_window_and_the_ttyd_state_and_writes_nothing() {
    let scene = Scene::new("web-check", true);
    let before = tree(&scene.scratch.path);
    let done = scene.start(&["--web", "--check"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    let ttyd = scene.place.join("ttyd");
    // The window, the ttyd that would be used, the port, and the command line (loopback, input allowed, origin checked, `ignore-size`).
    for want in [
        "  --web: ttyd のウィンドウ".to_string(),
        "    ウィンドウ web: 追加する（ttyd が repo に attach する。ブラウザで開く: ".to_string()
            + &format!("http://127.0.0.1:{}/）", scene.port),
        format!("    ttyd: インストール済み（{}）", ttyd.display()),
        format!("    ポート {}: 空いている", scene.port),
        format!(
            "{} -i 127.0.0.1 -p {} -W -O tmux attach-session -f ignore-size -t =repo",
            ttyd.display(),
            scene.port
        ),
    ] {
        assert!(out.contains(&want), "{want}\n{out}");
    }
    // `--check` writes nothing and starts nothing: the tree is the same, mise only read, and the fake ttyd was never called.
    assert_eq!(tree(&scene.scratch.path), before);
    let log = scene.read("mise-log");
    assert!(
        log.contains(&format!("where {SPEC}")) && !log.contains("install"),
        "{log}"
    );
    assert_eq!(scene.read("ttyd-called"), "");
    // Passing example: without `--web`, the output has no part for it.
    let plain = scene.start(&["--check"]);
    assert!(!text(&plain.stdout).contains("--web"), "{}", text(&plain.stdout));
}

#[test]
fn check_says_it_would_install_ttyd_but_installs_nothing() {
    let scene = Scene::new("web-check-install", false);
    let done = scene.start(&["--web", "--check"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert!(
        out.contains(&format!(
            "    ttyd: 未インストール。起動のときに mise でインストールする（mise install {SPEC}"
        )),
        "{out}"
    );
    let log = scene.read("mise-log");
    assert!(!log.contains("install"), "--check called mise install: {log}");
    assert!(!scene.place.exists(), "--check installed ttyd");
}

#[test]
fn without_mise_and_ttyd_it_stops_and_says_how_to_install_mise() {
    // Failing example: neither ttyd nor mise. Skipped on a machine that has mise at one of the fixed places the launcher also looks at.
    if ["/usr/local/bin/mise", "/usr/bin/mise"]
        .iter()
        .any(|place| Path::new(place).exists())
    {
        crate::common::not_run::case("mise is in a fixed location", "the table for a missing mise");
        return;
    }
    let scene = Scene::new("web-no-mise", false);
    let bare = crate::common::bare_path(&scene.scratch.path);
    let check = run_env(&scene.scratch, &scene.root, &["--web", "--check"], &bare, &[]);
    assert_eq!(check.status.code(), Some(1));
    assert!(text(&check.stdout).contains("インストールに使う mise も無いので、--web は使えない"));
    // The launch itself needs tmux and tmuxp on PATH (checked before --web is prepared): stand-ins that say no session exists.
    let stand_ins = scene.scratch.path.join("standins");
    fake_bin(
        &stand_ins,
        "tmux",
        "echo 'no server running on /nonexistent' >&2; exit 1",
    );
    fake_bin(&stand_ins, "tmuxp", "exit 0");
    let launch_path = format!("{bare}:{}", stand_ins.display());
    let done = run_env(&scene.scratch, &scene.root, &["--web"], &launch_path, &[]);
    assert_eq!(done.status.code(), Some(1));
    let err = text(&done.stderr);
    assert!(
        err.contains("インストールに使う mise も無いので、--web は使えない（入れ方: "),
        "{err}"
    );
}

#[test]
fn a_port_outside_one_to_65535_stops_only_with_web_and_a_wrong_type_always() {
    // (label, the line of `[launch]`, the reason, whether a start without `--web` stops too). A value of the wrong type stops every start, because the whole section is read as it is
    // (the same as a wrong type of `min_workers`); a number out of range is read only by `--web`.
    let rows: &[(&str, &str, &str, bool)] = &[
        (
            "failing example: 0",
            "web_port = 0\n",
            "[launch] の web_port（0）は 1 から 65535 の整数にする",
            false,
        ),
        (
            "failing example: 65536",
            "web_port = 65536\n",
            "[launch] の web_port（65536）",
            false,
        ),
        (
            "failing example: negative",
            "web_port = -1\n",
            "[launch] の web_port（-1）",
            false,
        ),
        (
            "failing example: not an integer",
            "web_port = \"x\"\n",
            "launch.web_port の型が違う",
            true,
        ),
    ];
    for (index, (label, line, reason, always)) in rows.iter().enumerate() {
        let scratch = Scratch::new(&format!("web-port-{index}"));
        let root = fixture_with(&scratch, Some(true), &format!("{LAUNCH}{line}"));
        let with = run_env(&scratch, &root, &["--web", "--check"], "/usr/bin:/bin", &[]);
        assert_eq!(with.status.code(), Some(1), "{label}: {}", text(&with.stdout));
        assert!(text(&with.stderr).contains(reason), "{label}: {}", text(&with.stderr));
        // Passing example: a number out of range does not matter to a start without `--web`, which does not read the key as a port.
        let without = run_env(&scratch, &root, &["--check"], "/usr/bin:/bin", &[]);
        assert_eq!(
            without.status.code(),
            Some(i32::from(*always)),
            "{label}: {}",
            text(&without.stderr)
        );
    }
}

#[test]
fn a_port_that_another_process_uses_stops_before_anything_is_added() {
    if !have_tools("port") {
        return;
    }
    let scene = Scene::new("web-port-used", true);
    scene.session();
    let holder = TcpListener::bind(("127.0.0.1", scene.port)).unwrap();
    // Failing example: another process holds the port. The launcher says why and ends with 1, without adding a window or starting ttyd.
    let done = scene.start(&["--web"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    let err = text(&done.stderr);
    assert!(
        err.contains(&format!(
            "ポート {} を別のプロセスが使っているので、ttyd を起動しない",
            scene.port
        )),
        "{err}"
    );
    assert!(!scene.windows().contains(&"web".to_string()));
    assert_eq!(scene.read("ttyd-called"), "");
    // The process that holds the port is not touched: it still accepts a connection.
    assert!(TcpStream::connect(("127.0.0.1", scene.port)).is_ok());
    // `--check` says the same, and ends with 1 as well.
    let check = scene.start(&["--web", "--check"]);
    assert_eq!(check.status.code(), Some(1));
    assert!(text(&check.stdout).contains("別のプロセスが使っているので、ttyd を起動しない"));
    drop(holder);
}

#[test]
fn it_adds_the_window_to_an_existing_session_once() {
    if !have_tools("add") {
        return;
    }
    let scene = Scene::new("web-add", true);
    scene.session();
    assert!(!scene.windows().contains(&"web".to_string()));
    let done = scene.start(&["--web"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert!(
        out.contains(&format!(
            "ttyd のウィンドウ web を追加した。ブラウザで開く: http://127.0.0.1:{}/",
            scene.port
        )),
        "{out}"
    );
    assert!(scene.windows().contains(&"web".to_string()), "{:?}", scene.windows());
    // ttyd got the loopback address, the writable and origin-check options, the size option of the attach, and the session. The credentials and the URL arguments are not passed.
    let called = scene.read("ttyd-called");
    assert_eq!(
        called.trim_end(),
        format!(
            "-i 127.0.0.1 -p {} -W -O tmux attach-session -f ignore-size -t =repo",
            scene.port
        )
    );
    for banned in [" -c ", " -a ", "--credential", "--url-arg"] {
        assert!(!called.contains(banned), "{called}");
    }
    // The window runs in a pane of tmux, but `TMUX` is unset for ttyd (a nested attach is refused otherwise). The fake ttyd saw neither `TMUX` nor `TMUX_PANE`.
    assert_eq!(scene.read("ttyd-env"), "");
    // Passing example: with the window already there, a second start adds nothing and does not start ttyd again (the port is ttyd's own, so it is not tried).
    let again = scene.start(&["--web"]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again.stderr));
    assert!(
        text(&again.stdout).contains("ttyd のウィンドウ web はすでにあるので、追加しない"),
        "{}",
        text(&again.stdout)
    );
    assert_eq!(scene.windows().iter().filter(|name| *name == "web").count(), 1);
    assert_eq!(scene.read("ttyd-called").lines().count(), 1);
}

#[test]
fn it_installs_the_decided_version_with_mise_and_writes_no_mise_setting() {
    if !have_tools("install") {
        return;
    }
    let scene = Scene::new("web-install", false);
    scene.session();
    let done = scene.start(&["--web"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    // The decided version was installed once (`where` came first, and `install` followed). Nothing wrote a mise setting file in the clone or in HOME.
    let log = scene.read("mise-log");
    assert_eq!(
        log.lines().filter(|line| *line == format!("install {SPEC}")).count(),
        1,
        "{log}"
    );
    assert!(log.starts_with(&format!("where {SPEC}\n")), "{log}");
    assert!(scene.windows().contains(&"web".to_string()));
    for written in [".config/mise.toml", ".config/mise", "mise.toml", ".mise.toml"] {
        assert!(!scene.root.join(written).exists(), "{written}");
    }
    assert!(!scene.scratch.path.join(".config/mise").exists());
    // Failing example: an install that fails stops with its reason, and no window is added.
    let scene = Scene::new("web-install-fails", false);
    scene.session();
    fake_bin(
        &scene.scratch.path.join("fakebin"),
        "mise",
        "case \"$1\" in install) echo 'mise ERROR no network' >&2; exit 1;; esac\nexit 1",
    );
    let failed = scene.start(&["--web"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        text(&failed.stderr).contains("mise で ttyd 1.7.7 をインストールできない: mise ERROR no network"),
        "{}",
        text(&failed.stderr)
    );
    assert!(!scene.windows().contains(&"web".to_string()));
}

#[test]
fn a_new_session_is_built_detached_and_the_window_is_added_before_attaching() {
    if !have_tools("new session") {
        return;
    }
    let Some(tmuxp) = tool_dir("tmuxp") else {
        crate::common::not_run::tool("tmuxp", "the real run of start --web (new session)");
        return;
    };
    let mut scene = Scene::new("web-new", true);
    scene.path = format!("{}:{}", scene.path, tmuxp.display());
    // The real tmuxp builds the session from a layout that names the existing Worker clone (the old form), which used to be loaded by replacing the process.
    write(
        &scene.root,
        ".config/tmuxp.yaml",
        "session_name: ${AGENT_REPO_NAME}\nstart_directory: ${AGENT_REPO_ROOT}\nwindows:\n  - window_name: organizer\n    panes:\n      - shell_command: sleep 120\n  - window_name: workers\n    panes:\n      - start_directory: ${AGENT_REPO_ROOT}2\n        shell_command: sleep 120\n",
    );
    // The fake tmuxp in front of PATH is removed so that the real one is used.
    fs::remove_file(scene.scratch.path.join("fakebin/tmuxp")).unwrap();
    let done = scene.start(&["--web", "-d"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert_eq!(scene.windows(), ["organizer", "workers", "web"], "{out}");
    assert!(out.contains("-d なので attach しない"), "{out}");
    assert_eq!(scene.read("ttyd-called").lines().count(), 1);
}

#[test]
fn a_layout_without_a_session_name_cannot_use_web() {
    // Failing example: with no session name there is no session for ttyd to attach to, so `--web` stops (and `--check` says so with 1).
    // Passing example: the same layout without `--web` is read as before.
    let scene = Scene::new("web-no-session-name", true);
    write(
        &scene.root,
        ".config/tmuxp.yaml",
        "start_directory: ${AGENT_REPO_ROOT}\nwindows:\n  - window_name: organizer\n    panes:\n      - shell_command: sleep 120\n  - window_name: workers\n    panes:\n      - start_directory: ${AGENT_REPO_ROOT}2\n        shell_command: sleep 120\n",
    );
    let reason = "配置に session_name が無いので、--web は使えない";
    let check = scene.start(&["--web", "--check"]);
    assert_eq!(check.status.code(), Some(1));
    assert!(text(&check.stdout).contains(reason), "{}", text(&check.stdout));
    let done = scene.start(&["--web"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains(reason), "{}", text(&done.stderr));
    assert_eq!(scene.read("ttyd-called"), "");
    let plain = scene.start(&["--check"]);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain.stderr));
}

#[test]
fn check_reads_the_session_and_says_the_window_is_there() {
    if !have_tools("check with a session") {
        return;
    }
    let scene = Scene::new("web-check-present", true);
    scene.session();
    // Failing example: a session without the window says it will add one. Passing example: with the window, `--check` says it is not added, and exits with 0.
    let without = text(&scene.start(&["--web", "--check"]).stdout);
    assert!(
        without.contains("セッション repo: ある") && without.contains("ウィンドウ web: 追加する"),
        "{without}"
    );
    scene.tmux(&["new-window", "-d", "-t", "=repo:", "-n", "web", "sleep 120"]);
    let done = scene.start(&["--web", "--check"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}");
    assert!(
        out.contains("ウィンドウ web: あるので追加しない。ブラウザで開く: "),
        "{out}"
    );
    assert!(!out.contains("ウィンドウ web: 追加する"), "{out}");
}

#[test]
fn check_stops_for_an_argument_tmux_would_read_as_a_separator() {
    // Failing example: a session name that ends with `;` cannot be passed in the command of the window. Passing example: the same layout with a plain name is listed.
    let scene = Scene::new("web-semicolon", true);
    let layout = |name: &str| {
        format!(
            "session_name: {name}\nstart_directory: ${{AGENT_REPO_ROOT}}\nwindows:\n  - window_name: workers\n    panes:\n      - start_directory: ${{AGENT_REPO_ROOT}}2\n        shell_command: sleep 120\n"
        )
    };
    write(&scene.root, ".config/tmuxp.yaml", &layout("\"a;\""));
    let done = scene.start(&["--web", "--check"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    assert!(
        text(&done.stdout).contains("`;` で終わる引数"),
        "{}",
        text(&done.stdout)
    );
    write(&scene.root, ".config/tmuxp.yaml", &layout("plain"));
    let done = scene.start(&["--web", "--check"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    assert!(text(&done.stdout).contains("-t =plain"), "{}", text(&done.stdout));
}

#[test]
fn a_ttyd_that_ends_at_once_or_never_listens_is_reported() {
    if !have_tools("ttyd that fails") {
        return;
    }
    // Failing example 1: ttyd ends right after it starts (the window is gone), so the launcher says so and ends with 1.
    let scene = Scene::new("web-ttyd-ends", true);
    scene.session();
    fake_bin(&scene.place, "ttyd", "exit 1");
    let done = scene.start(&["--web"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(
        text(&done.stderr).contains("ttyd が起動の直後に終了した"),
        "{}",
        text(&done.stderr)
    );
    assert!(!scene.windows().contains(&"web".to_string()));
    // Failing example 2: ttyd stays but never listens, so after the wait the launcher says nothing listens.
    fake_bin(&scene.place, "ttyd", "exec sleep 120");
    let done = scene.start(&["--web"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains("たってもポート"), "{}", text(&done.stderr));
}
