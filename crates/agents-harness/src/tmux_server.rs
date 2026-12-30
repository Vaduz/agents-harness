//! Which tmux server a session was started by, and whether the socket in its `TMUX` still reaches that server
//! (→ docs/decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる).
//!
//! `TMUX` is `<socket path>,<server pid>,<session index>`, written by the server that started the session. Two states break the session's view of tmux
//! without breaking the session: the socket reaches a different server (`Other`), and the socket reaches no server while the server that wrote it is
//! still running (`Lost`). `harness restart` stops on the first (`require_same_server` here); this module is what doctor (T16), the SessionStart notice and
//! `harness start` use to say so. Reading never changes anything: it connects to the socket, runs `tmux display-message`, and reads `/proc`.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use crate::msg;
use crate::own_agent::{sandbox_hint, with_hint};
use crate::pin;
use crate::process::tmux::{Tmux, here, is_number, probe};

/// The `comm` of a tmux server process on Linux (measured with tmux 3.4: the server renames itself, and its `cmdline` stays that of the client that forked it).
const SERVER_COMM: &str = "tmux: server";

/// The most sockets next to the one in `TMUX` that are asked for their server (each question may take the whole wait of a tmux call).
const MAX_PROBED: usize = 8;

/// What the socket in `TMUX` reaches now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// A server, with its pid.
    Pid(String),
    /// No server: the socket file is absent, or connecting is refused.
    Gone,
    /// Not known: tmux or the socket cannot be used from here (a sandbox, for example), so nothing is said.
    Unknown,
}

/// What is wrong, if anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Nothing to say: the same server, or not enough is known.
    Fine,
    /// The socket reaches another server.
    Other {
        socket: String,
        started: String,
        reached: String,
    },
    /// The socket reaches no server, and the server that started the session is still running.
    Lost { socket: String, started: String },
}

/// The socket path and the server pid in `TMUX` (`<socket path>,<server pid>,<session index>`; a comma in the path is not a separator). None if it does not have that form.
pub fn parse_tmux_env(tmux_env: &str) -> Option<(&str, &str)> {
    let mut parts = tmux_env.rsplitn(3, ',');
    let (_index, started, socket) = (parts.next()?, parts.next()?, parts.next()?);
    (!socket.is_empty() && is_number(started)).then_some((socket, started))
}

/// The standing of a session, from `TMUX`, what its socket reaches now, and whether the pid in `TMUX` is a running tmux server. Pure.
/// `Lost` needs all three: the socket is gone (not merely unreadable), and a tmux server with the pid in `TMUX` is running. A sandbox that hides `/proc`
/// or the socket therefore stays silent, as `require_same_server` does.
pub fn standing(tmux_env: &str, reach: &Reach, started_is_server: bool) -> Standing {
    let Some((socket, started)) = parse_tmux_env(tmux_env) else {
        return Standing::Fine;
    };
    match reach {
        Reach::Pid(reached) if reached != started => Standing::Other {
            socket: socket.to_string(),
            started: started.to_string(),
            reached: reached.clone(),
        },
        Reach::Gone if started_is_server => Standing::Lost {
            socket: socket.to_string(),
            started: started.to_string(),
        },
        _ => Standing::Fine,
    }
}

/// The pid of the tmux server that answers on `socket`. None if it cannot be asked.
fn server_pid(socket: &Path) -> Option<String> {
    // Not answering is left as not known (`Reach::Unknown`, a path that is not listed).
    probe().at_socket(socket).server_pid().ok().flatten()
}

/// What `socket` reaches now. A socket file that is absent, or refuses the connection, is `Gone`; any other failure to connect is `Unknown`.
pub fn reach(socket: &str) -> Reach {
    match UnixStream::connect(socket) {
        Ok(_) => server_pid(Path::new(socket)).map_or(Reach::Unknown, Reach::Pid),
        Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => Reach::Gone,
        Err(_) => Reach::Unknown,
    }
}

/// Whether `pid` is a running tmux server (by its `comm` in `/proc`; false where `/proc` cannot be read).
pub fn is_server(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|comm| comm.trim_end() == SERVER_COMM)
}

/// The standing of this process's session: `TMUX` against what its socket reaches now. `Fine` outside a tmux pane.
pub fn current() -> Standing {
    let tmux_env = std::env::var("TMUX").unwrap_or_default();
    let Some((socket, started)) = parse_tmux_env(&tmux_env) else {
        return Standing::Fine;
    };
    standing(&tmux_env, &reach(socket), is_server(started))
}

/// The sockets next to `socket` (in the same directory) that reach the server `started`. Only looked up for a standing that is not `Fine`, since each
/// question may wait for tmux.
pub fn reaching_paths(socket: &str, started: &str) -> Vec<PathBuf> {
    let Some(dir) = Path::new(socket).parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut sockets: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            entry
                .file_type()
                .is_ok_and(|kind| std::os::unix::fs::FileTypeExt::is_socket(&kind))
        })
        .map(|entry| entry.path())
        .filter(|path| path != Path::new(socket))
        .collect();
    sockets.sort();
    sockets
        .into_iter()
        .take(MAX_PROBED)
        .filter(|path| server_pid(path).as_deref() == Some(started))
        .collect()
}

/// The sentence that says what is wrong, with where to look. None for `Fine`. `found` is `reaching_paths` for the same standing, and `role` is `AGENT_ROLE`
/// (a Worker is told to ask the Organizer; see `ask_organizer`).
pub fn sentence(standing: &Standing, found: &[PathBuf], role: &str) -> Option<String> {
    let (head, socket, started) = match standing {
        Standing::Fine => return None,
        Standing::Other {
            socket,
            started,
            reached,
        } => (
            msg!(
                "restart.server.elsewhere",
                "TMUX のソケット（{socket}）の先の tmux サーバ（pid {reached}）は、このセッションを起動したサーバ（pid {started}）と違う。harness restart は止まり、harness sessions はこのセッションのペインを見つけられない",
                socket = socket,
                reached = reached,
                started = started
            ),
            socket,
            started,
        ),
        Standing::Lost { socket, started } => (
            msg!(
                "restart.server.lost",
                "TMUX のソケット（{socket}）は、どのサーバにも届かない（ファイルが無いか、接続を断られる）。このセッションを起動したサーバ（pid {started}）はまだ動いている。harness restart は止まり、harness sessions はこのセッションのペインを見つけられない",
                socket = socket,
                started = started
            ),
            socket,
            started,
        ),
    };
    let tail = if found.is_empty() {
        let dir = Path::new(socket)
            .parent()
            .map_or(String::new(), |dir| dir.display().to_string());
        msg!(
            "restart.server.no_path",
            "pid {started} のサーバへ届く別のソケットは、{dir} の中に見つからなかった。ソケットのファイルが消えたままなら、そのサーバを動かしたユーザに、ソケットを作り直してもらう",
            started = started,
            dir = dir
        )
    } else {
        let paths: Vec<String> = found.iter().map(|path| path.display().to_string()).collect();
        msg!(
            "restart.server.path",
            "pid {started} のサーバには {paths} で接続できる。tmux のコマンドは、そのパスを -S で指定して実行する",
            started = started,
            paths = paths.join(" / ")
        )
    };
    Some(match ask_organizer(role) {
        Some(ask) => format!("{head}。{tail}。{ask}"),
        None => format!("{head}。{tail}"),
    })
}

/// The sentence that sends the reader to the Organizer, for a Worker only (`role` is `AGENT_ROLE`). An Organizer, and a session with no role, has no Organizer to ask.
pub fn ask_organizer(role: &str) -> Option<String> {
    (role == crate::role::WORKER).then(|| msg!("restart.server.ask_organizer", "必要なら Organizer に頼む"))
}

/// The role variable (`role::ENV`) of this process (empty if absent).
pub fn current_role() -> String {
    std::env::var_os(crate::role::ENV).map_or(String::new(), |value| value.to_string_lossy().to_string())
}

/// The sentence for this process's session: `current()` and its hint together. None where there is nothing to say.
pub fn notice() -> Option<String> {
    let standing = current();
    let found = match &standing {
        Standing::Fine => return None,
        Standing::Other { socket, started, .. } | Standing::Lost { socket, started } => reaching_paths(socket, started),
    };
    sentence(&standing, &found, &current_role())
}

/// The path a tmux client uses when nothing names a socket: `<TMUX_TMPDIR, or /tmp>/tmux-<uid>/default`.
pub fn default_socket() -> PathBuf {
    let base = std::env::var_os("TMUX_TMPDIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    // SAFETY: getuid takes no arguments and cannot fail.
    let uid = unsafe { libc::getuid() };
    base.join(format!("tmux-{uid}")).join("default")
}

/// `socket path` of each socket in the text of `/proc/net/unix`, by inode. A line is `Num RefCount Protocol Flags Type St Inode Path`; a line without a path has none.
/// The path stays the one the socket was bound to after its file is renamed or removed (measured on Linux 6.6 with tmux 3.4).
pub fn bound_paths(net_unix: &str) -> BTreeMap<u64, String> {
    net_unix
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let inode = fields.get(6)?.parse().ok()?;
            Some((inode, (*fields.get(7)?).to_string()))
        })
        .collect()
}

/// The pids of the running tmux servers whose sockets were bound to `path`, given the processes' socket inodes (pid → inodes) and `bound_paths`. Pure.
pub fn servers_bound_to(path: &str, sockets: &BTreeMap<u32, Vec<u64>>, bound: &BTreeMap<u64, String>) -> Vec<u32> {
    sockets
        .iter()
        .filter(|(_, inodes)| {
            inodes
                .iter()
                .any(|inode| bound.get(inode).is_some_and(|bound| bound == path))
        })
        .map(|(pid, _)| *pid)
        .collect()
}

/// The socket inodes (`socket:[<inode>]` in `/proc/<pid>/fd`) of each running tmux server of this user. A process whose fds cannot be read is left out.
fn server_sockets() -> BTreeMap<u32, Vec<u64>> {
    let mut found = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return found;
    };
    for pid in entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
    {
        if !is_server(&pid.to_string()) {
            continue;
        }
        let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        let inodes: Vec<u64> = fds
            .flatten()
            .filter_map(|fd| std::fs::read_link(fd.path()).ok())
            .filter_map(|target| {
                let text = target.to_string_lossy().to_string();
                text.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok()
            })
            .collect();
        found.insert(pid, inodes);
    }
    found
}

/// The servers `harness start` would leave behind: the default socket reaches no server, yet a tmux server of this user is running that was bound to it.
/// `tmuxp load` starts a new server on that path, and the old one can no longer be reached by default. Empty if the default socket reaches a server, or if
/// nothing can be read.
pub fn left_behind() -> (PathBuf, Vec<u32>) {
    let path = default_socket();
    if reach(&path.to_string_lossy()) != Reach::Gone {
        return (path, Vec::new());
    }
    let net_unix = std::fs::read_to_string("/proc/net/unix").unwrap_or_default();
    let pids = servers_bound_to(&path.to_string_lossy(), &server_sockets(), &bound_paths(&net_unix));
    (path, pids)
}

/// The sentence `harness start` prints before it starts a server, for the result of `left_behind`. None if there is no server left behind.
pub fn left_behind_sentence(path: &Path, pids: &[u32]) -> Option<String> {
    if pids.is_empty() {
        return None;
    }
    let list: Vec<String> = pids.iter().map(ToString::to_string).collect();
    Some(msg!(
        "restart.server.left_behind",
        "既定のソケット（{path}）はどのサーバにも届かないが、そのパスに bind した tmux サーバ（pid {pids}）が動いている。このまま起動すると、tmux は同じパスに新しいサーバを作り、pid {pids} のサーバには既定では届かなくなる。起動は止めずに続ける",
        path = path.display(),
        pids = list.join(" / ")
    ))
}

/// The reason to stop if the tmux server that `tmux_env` (the value of `TMUX`: `<socket path>,<server pid>,<session index>`) says started this session
/// is not the one `reached` (the pid of the server the socket in `tmux_env` reaches now) names. A `TMUX_PANE` pane id means a pane of the server that started this session, so
/// when the socket reaches another server, the same id is a pane of that other server. Passes when either side cannot be read; the pane itself is
/// looked at by `check_in_pane`.
pub fn check_server(tmux_env: &str, reached: Option<&str>, role: &str) -> Result<(), String> {
    let (Some((socket, started)), Some(reached)) = (parse_tmux_env(tmux_env), reached) else {
        return Ok(());
    };
    if started == reached {
        return Ok(());
    }
    let reason = msg!(
        "restart.other_server",
        "TMUX のソケット（{socket}）の先の tmux サーバ（pid {reached}）は、このセッションを起動したサーバ（pid {started}）と違う。同じ id のペインでも別のエージェントなので、何もせずに止める。TMUX をこのセッションを起動したサーバのソケットに直してから実行する",
        socket = socket,
        reached = reached,
        started = started
    );
    Err(match ask_organizer(role) {
        Some(ask) => format!("{reason}。{ask}"),
        None => reason,
    })
}

/// `check_server` for this process: `TMUX` against the server its socket reaches now.
pub fn require_same_server() -> Result<(), String> {
    require_same_server_on(&here())
}

/// `require_same_server`, asking `tmux`. A tmux that does not answer stops too: it says nothing about which server is there.
pub fn require_same_server_on(tmux: &Tmux) -> Result<(), String> {
    let tmux_env = std::env::var_os("TMUX").map_or(String::new(), |value| value.to_string_lossy().to_string());
    if parse_tmux_env(&tmux_env).is_none() {
        return Ok(());
    }
    // The first question a command asks tmux: inside Codex's sandbox it is the one that is refused, so the advice goes here.
    let reached = tmux
        .server_pid()
        .map_err(|unanswered| with_hint(unanswered.into(), sandbox_hint()))?;
    check_server(&tmux_env, reached.as_deref(), &current_role())
}

/// The reason to stop if there is no `tmux` to hand the sequence to.
pub fn require_tmux() -> Result<(), String> {
    if pin::exe::which("tmux").is_none() {
        return Err(msg!("restart.no_tmux", "tmux が無い"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NET_UNIX: &str = "Num       RefCount Protocol Flags    Type St Inode Path\n\
0000000000000000: 00000002 00000000 00010000 0001 01 16233206 /tmp/x/tmux-1000/m2\n\
0000000000000000: 00000003 00000000 00000000 0001 03 16000001\n\
0000000000000000: 00000002 00000000 00010000 0001 01 16211823 /tmp/x/tmux-1000/default\n";

    #[test]
    fn the_tmux_env_is_split_from_the_right() {
        let rows: &[(&str, Option<(&str, &str)>)] = &[
            (
                "/tmp/tmux-1000/default,7046,0",
                Some(("/tmp/tmux-1000/default", "7046")),
            ),
            ("/tmp/a,b/default,7046,0", Some(("/tmp/a,b/default", "7046"))),
            ("", None),
            ("/nonexistent", None),
            ("/tmp/x,notapid,0", None),
        ];
        for (text, want) in rows {
            assert_eq!(parse_tmux_env(text), *want, "{text:?}");
        }
    }

    #[test]
    fn standing_names_a_different_server_and_a_lost_one_only_with_every_fact() {
        let env = "/tmp/tmux-1000/default,7046,0";
        let pid = |text: &str| Reach::Pid(text.to_string());
        // (reach, the pid in TMUX is a running tmux server, is Fine)
        let rows: &[(Reach, bool, bool)] = &[
            (pid("1100"), true, false),
            (pid("1100"), false, false),
            (pid("7046"), true, true),
            (Reach::Gone, true, false),
            // The socket is gone but the server that wrote it is not running, or cannot be seen.
            (Reach::Gone, false, true),
            (Reach::Unknown, true, true),
            (Reach::Unknown, false, true),
        ];
        for (reach, running, fine) in rows {
            let got = standing(env, reach, *running);
            assert_eq!(got == Standing::Fine, *fine, "{reach:?} {running}: {got:?}");
        }
        assert_eq!(
            standing(env, &pid("1100"), true),
            Standing::Other {
                socket: "/tmp/tmux-1000/default".into(),
                started: "7046".into(),
                reached: "1100".into()
            }
        );
        assert_eq!(
            standing(env, &Reach::Gone, true),
            Standing::Lost {
                socket: "/tmp/tmux-1000/default".into(),
                started: "7046".into()
            }
        );
        for env in ["", "/nonexistent", "/tmp/x,notapid,0"] {
            assert_eq!(standing(env, &pid("1100"), true), Standing::Fine, "{env:?}");
        }
    }

    #[test]
    fn the_sentence_names_both_pids_and_where_to_look() {
        let other = standing("/tmp/tmux-1000/default,7046,0", &Reach::Pid("1100".into()), true);
        let text = sentence(&other, &[PathBuf::from("/tmp/tmux-1000/agents-harness")], "").unwrap();
        for want in [
            "/tmp/tmux-1000/default",
            "1100",
            "7046",
            "/tmp/tmux-1000/agents-harness",
        ] {
            assert!(text.contains(want), "{want}: {text}");
        }
        let text = sentence(&other, &[], "").unwrap();
        assert!(text.contains("/tmp/tmux-1000"), "{text}");
        assert!(!text.contains("USR1") && !text.contains("Organizer"), "{text}");
        let lost = standing("/tmp/tmux-1000/default,7046,0", &Reach::Gone, true);
        let text = sentence(&lost, &[], "").unwrap();
        assert!(
            text.contains("7046") && text.contains("/tmp/tmux-1000/default"),
            "{text}"
        );
        assert_eq!(sentence(&Standing::Fine, &[], "worker"), None);
    }

    #[test]
    fn bound_paths_reads_the_inode_and_path_of_each_named_socket() {
        let bound = bound_paths(NET_UNIX);
        assert_eq!(bound.len(), 2);
        assert_eq!(
            bound.get(&16_211_823).map(String::as_str),
            Some("/tmp/x/tmux-1000/default")
        );
        assert_eq!(bound.get(&16_000_001), None);
    }

    #[test]
    fn servers_bound_to_a_path_are_those_with_a_socket_bound_there() {
        let bound = bound_paths(NET_UNIX);
        let sockets: BTreeMap<u32, Vec<u64>> = [(1100, vec![16_211_823, 5]), (7046, vec![16_233_206]), (9, Vec::new())]
            .into_iter()
            .collect();
        assert_eq!(
            servers_bound_to("/tmp/x/tmux-1000/default", &sockets, &bound),
            vec![1100]
        );
        assert_eq!(
            servers_bound_to("/tmp/x/tmux-1000/none", &sockets, &bound),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn nothing_is_said_when_no_server_is_left_behind() {
        assert_eq!(left_behind_sentence(Path::new("/tmp/tmux-1000/default"), &[]), None);
        let text = left_behind_sentence(Path::new("/tmp/tmux-1000/default"), &[1100, 7046]).unwrap();
        assert!(
            text.contains("/tmp/tmux-1000/default") && text.contains("1100 / 7046"),
            "{text}"
        );
    }

    /// Makes a socket file that nothing listens on: bound but never listening, and closed at once. `UnixListener::bind` also listens, so a copy of its
    /// descriptor that another test's forked child holds until its exec would keep the socket accepting connections.
    fn bind_without_listening(path: &str) {
        let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        address.sun_family = libc::AF_UNIX as libc::sa_family_t;
        for (slot, byte) in address.sun_path.iter_mut().zip(path.bytes()) {
            *slot = byte as libc::c_char;
        }
        // SAFETY: the descriptor is created and closed here, and `address` is a zeroed sockaddr_un whose path fits (the path is short and the last byte stays NUL).
        unsafe {
            // macOS has no `SOCK_CLOEXEC`, so there the flag is set right after.
            #[cfg(target_os = "linux")]
            let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            #[cfg(not(target_os = "linux"))]
            let fd = {
                let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0);
                assert!(fd >= 0);
                assert_eq!(libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC), 0);
                fd
            };
            assert!(fd >= 0);
            let size = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
            assert_eq!(libc::bind(fd, (&raw const address).cast(), size), 0);
            libc::close(fd);
        }
    }

    #[test]
    fn a_missing_socket_and_a_dead_one_reach_no_server_and_a_path_that_cannot_be_used_is_unknown() {
        let dir = crate::tempdir::TempDir::new("server-reach").unwrap();
        let path = |name: &str| dir.path.join(name).display().to_string();
        // Failing examples: no file; a socket file whose listener is gone; a file that is not a socket.
        let dead = path("dead");
        bind_without_listening(&dead);
        std::fs::write(path("plain"), "").unwrap();
        for name in ["none", "dead", "plain"] {
            assert_eq!(reach(&path(name)), Reach::Gone, "{name}");
        }
        // A path that is too long for a socket cannot be used from here, so nothing is said.
        assert_eq!(reach(&format!("/{}", "x".repeat(300))), Reach::Unknown);
    }

    #[test]
    fn only_a_worker_is_sent_to_the_organizer() {
        let lost = standing("/tmp/tmux-1000/default,7046,0", &Reach::Gone, true);
        let found = [PathBuf::from("/tmp/tmux-1000/agents-harness")];
        // Failing example: a Worker is told to ask the Organizer, with a path found and without.
        for paths in [&found[..], &[]] {
            let text = sentence(&lost, paths, "worker").unwrap();
            assert!(text.ends_with("。必要なら Organizer に頼む"), "{text}");
        }
        // Passing examples: an Organizer and a session with no role (or another value) have no one to ask.
        for role in ["organizer", "", "Worker"] {
            let text = sentence(&lost, &found, role).unwrap();
            assert!(!text.contains("Organizer"), "{role}: {text}");
        }
        assert_eq!(ask_organizer("organizer"), None);
        assert!(ask_organizer("worker").is_some());
    }

    #[test]
    fn check_server_stops_only_for_a_server_other_than_the_one_that_started_the_session() {
        // (TMUX, the server pid the socket reaches, stops)
        let rows: &[(&str, Option<&str>, bool)] = &[
            ("/tmp/tmux-1000/default,7046,0", Some("1100"), true),
            ("/tmp/tmux-1000/default,7046,0", Some("7046"), false),
            // A comma (`,`) in the socket path is not a field separator.
            ("/tmp/a,b/default,7046,0", Some("1100"), true),
            ("/tmp/a,b/default,7046,0", Some("7046"), false),
            // Either side unreadable passes.
            ("/tmp/tmux-1000/default,7046,0", None, false),
            ("/nonexistent", Some("1100"), false),
            ("", Some("1100"), false),
            ("/tmp/x,notapid,0", Some("1100"), false),
        ];
        for (tmux_env, reached, stops) in rows {
            let got = check_server(tmux_env, *reached, "");
            assert_eq!(got.is_err(), *stops, "{tmux_env:?} {reached:?}: {got:?}");
        }
        let text = check_server("/tmp/tmux-1000/default,7046,0", Some("1100"), "").unwrap_err();
        assert!(!text.contains("Organizer"), "{text}");
        let worker = check_server("/tmp/tmux-1000/default,7046,0", Some("1100"), "worker").unwrap_err();
        assert!(worker.ends_with("。必要なら Organizer に頼む"), "{worker}");
        assert!(
            text.contains("/tmp/tmux-1000/default") && text.contains("1100") && text.contains("7046"),
            "{text}"
        );
    }
}
