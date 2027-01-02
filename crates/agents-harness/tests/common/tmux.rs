//! A disposable tmux server for the decision tables that need two servers, or a server whose socket is gone
//! (→ docs/decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる).
//!
//! A server lives in a temporary directory the test owns (`TMUX_TMPDIR` or an explicit `-S` socket there), so nothing of the machine's own servers is
//! touched. The drop ends the server by its pid with SIGTERM, so a server whose socket was moved or removed is ended too. Nothing is signalled that this
//! fixture did not start.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Whether the machine has tmux. Says that `what` is not run if it has not.
pub fn have_tmux(what: &str) -> bool {
    let there = Command::new("tmux").arg("-V").output().is_ok();
    crate::common::not_run::have(&[("tmux", there)], what)
}

pub struct Tmux {
    /// The socket the server was started on (it may have been moved or removed since).
    pub socket: PathBuf,
    pub pid: String,
}

fn tmux(tmpdir: &Path, socket: Option<&Path>, args: &[&str]) -> Option<std::process::Output> {
    let mut command = Command::new("tmux");
    command
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", tmpdir)
        .env("TMUX_TMPDIR", tmpdir)
        .env("SHELL", "/bin/sh")
        .stdin(Stdio::null());
    if let Some(socket) = socket {
        command.arg("-S").arg(socket);
    }
    command.args(["-f", "/dev/null"]).args(args).output().ok()
}

impl Tmux {
    /// A server on the socket `socket`, or on the default socket under `tmpdir` (`<tmpdir>/tmux-<uid>/default`) when None. None if there is no tmux.
    pub fn start(tmpdir: &Path, socket: Option<&Path>) -> Option<Tmux> {
        if !have_tmux("a pair with a throwaway tmux server") {
            return None;
        }
        let made = tmux(tmpdir, socket, &["new-session", "-d", "-s", "probe", "sleep 600"]);
        if !made.as_ref().is_some_and(|made| made.status.success()) {
            // None: tmux is on the PATH of this run and not on the one given to it here.
            if let Some(made) = made {
                eprintln!("{}", String::from_utf8_lossy(&made.stderr));
            }
            crate::common::not_run::case("a tmux server does not start", "a pair with a throwaway tmux server");
            return None;
        }
        let pid = tmux(tmpdir, socket, &["display-message", "-p", "#{pid}"])?;
        let pid = String::from_utf8_lossy(&pid.stdout).trim().to_string();
        let socket = if let Some(socket) = socket {
            socket.to_path_buf()
        } else {
            let named = tmux(tmpdir, None, &["display-message", "-p", "#{socket_path}"])?;
            PathBuf::from(String::from_utf8_lossy(&named.stdout).trim())
        };
        Some(Tmux { socket, pid })
    }
}

impl Drop for Tmux {
    fn drop(&mut self) {
        let _ = Command::new("kill").arg(&self.pid).output();
    }
}
