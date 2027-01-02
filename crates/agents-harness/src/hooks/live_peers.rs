//! How many Claude Code sessions answer on their messaging socket, for the notice at the start of a session (→
//! docs/decisions/hooks.md#xdg_runtime_dir-が無いときのセッションの数はclaude-の記録のソケットに接続して数える).
//!
//! It only connects and closes: nothing is sent to a session. A directory or a record that cannot be read counts
//! nothing and says nothing.

use std::collections::BTreeSet;
use std::env;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use crate::host_homes;
use crate::watch::io::sessions::claude::{live_flags, read_session_records};

/// The number of sessions that answer, this one included.
pub fn count() -> usize {
    let runtime = env::var("XDG_RUNTIME_DIR").ok().filter(|dir| !dir.is_empty());
    count_in(
        runtime.as_deref().map(Path::new),
        host_homes::from_env().claude.as_deref(),
    )
}

/// With the runtime directory of `XDG_RUNTIME_DIR`, the sockets are the ones in its `cc-socks`. Without it, Claude
/// Code puts them in a directory that depends on other variables and on the platform, so they are the ones the session
/// records of the Claude home name.
fn count_in(runtime: Option<&Path>, claude_home: Option<&Path>) -> usize {
    let sockets = match (runtime, claude_home) {
        (Some(runtime), _) => listed(&runtime.join("cc-socks")),
        (None, Some(home)) => recorded(&home.join("sessions")),
        (None, None) => BTreeSet::new(),
    };
    sockets.iter().filter(|path| UnixStream::connect(path).is_ok()).count()
}

/// The `*.sock` files of a directory.
fn listed(dir: &Path) -> BTreeSet<PathBuf> {
    let Ok(entries) = dir.read_dir() else {
        return BTreeSet::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        // As with Python's glob (`*.sock`), names that start with a dot are not counted.
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| !name.to_string_lossy().starts_with('.'))
                && path.extension().is_some_and(|ext| ext == "sock")
        })
        .collect()
}

/// The sockets of the records whose process is still the one that wrote them. A record of an ended session stays, and
/// what answers later at its path is not that session. No `ps` is run at a start, so the command of the process is not
/// asked for (`live_flags` with a `ps` that failed).
fn recorded(dir: &Path) -> BTreeSet<PathBuf> {
    let records = read_session_records(dir);
    let live = live_flags(&records, &[], true);
    records
        .into_iter()
        .zip(live)
        .filter(|(_, live)| *live)
        .filter_map(|(record, _)| record.messaging_socket)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;
    use crate::watch::io::processes::proc_start_ticks;
    use std::fs;
    use std::os::unix::net::UnixListener;

    /// A pid no process has: above the largest `pid_max` of Linux.
    const ENDED: u32 = 999_999_999;

    /// A record of `pid` that names `socket`, with `procStart` as given.
    fn record(pid: u32, socket: &Path, proc_start: Option<&str>) -> String {
        serde_json::json!({
            "pid": pid,
            "sessionId": "sid",
            "procStart": proc_start,
            "messagingSocketPath": socket.to_str(),
        })
        .to_string()
    }

    #[test]
    fn without_a_runtime_directory_the_sockets_of_the_live_records_are_counted() {
        let scratch = TempDir::new("live-peers-").unwrap();
        let home = scratch.path.join("claude");
        let sockets = scratch.path.join("s");
        fs::create_dir_all(&sockets).unwrap();
        let (one, two, unanswered) = (sockets.join("1.sock"), sockets.join("2.sock"), sockets.join("3.sock"));
        let _one = UnixListener::bind(&one).unwrap();
        let _two = UnixListener::bind(&two).unwrap();
        // A socket file that nothing listens on, as an ended session leaves it.
        drop(UnixListener::bind(&unanswered).unwrap());
        let me = std::process::id();
        let started = proc_start_ticks(me);

        let cases: Vec<(&str, Vec<String>, usize)> = vec![
            ("no record", vec![], 0),
            (
                "two live sessions",
                vec![record(me, &one, started.as_deref()), record(me, &two, None)],
                2,
            ),
            (
                "a socket that does not answer",
                vec![record(me, &one, None), record(me, &unanswered, None)],
                1,
            ),
            (
                "a socket that is not there",
                vec![record(me, &sockets.join("none.sock"), None)],
                0,
            ),
            (
                "two records of one socket",
                vec![record(me, &one, None), record(me, &one, None)],
                1,
            ),
            (
                "the socket of an ended session that something else answers",
                vec![record(ENDED, &one, None)],
                0,
            ),
            (
                "a record that is not a session, and one without a socket",
                vec![
                    "{".to_string(),
                    serde_json::json!({"pid": me}).to_string(),
                    serde_json::json!({"pid": me, "sessionId": "sid"}).to_string(),
                ],
                0,
            ),
        ];
        for (name, records, want) in cases {
            let dir = home.join("sessions");
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            for (index, text) in records.iter().enumerate() {
                fs::write(dir.join(format!("{index}.json")), text).unwrap();
            }
            assert_eq!(count_in(None, Some(&home)), want, "{name}");
        }

        // A pid that another process has taken over. Only where the start time of a process can be read.
        if started.is_some() {
            let dir = home.join("sessions");
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("1.json"), record(me, &one, Some("1"))).unwrap();
            assert_eq!(count_in(None, Some(&home)), 0, "a reused pid");
        }

        // No home, and a home without records.
        assert_eq!(count_in(None, None), 0);
        assert_eq!(count_in(None, Some(&scratch.path.join("absent"))), 0);
    }

    #[test]
    fn with_a_runtime_directory_the_sockets_in_it_are_counted_and_the_records_are_not_read() {
        let scratch = TempDir::new("live-runtime-").unwrap();
        let runtime = scratch.path.join("r");
        let dir = runtime.join("cc-socks");
        let home = scratch.path.join("claude");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(home.join("sessions")).unwrap();
        let _one = UnixListener::bind(dir.join("1.sock")).unwrap();
        let _two = UnixListener::bind(dir.join("2.sock")).unwrap();
        // Not counted: a hidden name, another extension, a file that is no socket.
        let _hidden = UnixListener::bind(dir.join(".3.sock")).unwrap();
        let _other = UnixListener::bind(dir.join("4.other")).unwrap();
        fs::write(dir.join("5.sock"), "").unwrap();
        let outside = scratch.path.join("6.sock");
        let _outside = UnixListener::bind(&outside).unwrap();
        fs::write(home.join("sessions/6.json"), record(std::process::id(), &outside, None)).unwrap();

        assert_eq!(count_in(Some(&runtime), Some(&home)), 2);
        assert_eq!(count_in(Some(&scratch.path.join("absent")), Some(&home)), 0);
    }
}
