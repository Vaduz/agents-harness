//! The watchdog of a test that starts a throwaway tmux server. It is the one place that ends such a server: it stops the server and what was left running in its panes, and removes the directory. It does so when the test closes the
//! lifeline, and also when the test ends without going through its own cleanup (killed, or aborted by a timeout). The integration tests load this file too (`tests/common/watchdog.rs`), so it needs nothing of either tree, and it
//! holds no `#[test]`, which would then run in each of their executables.

#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{ChildStdin, ChildStdout, Command, Stdio};

/// Which mocks the watchdog stops besides the server and the processes of its panes. A table that launches a mock outside a pane chooses `InPanesAndOutside`, which also stops the processes that have the directory in argv. A table
/// that has no such mock chooses `InPanes`, so that no needless stop is added to it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mocks {
    InPanes,
    InPanesAndOutside,
}

/// The file in the directory that lists the panes the server had at some time (`note_panes`), one `#{pane_pid}` a line.
const NOTED_PANES: &str = "noted-panes";

/// Watchdog sh. Its standard input is a lifeline pipe, and only the decision-table process holds the write end (std
/// creates pipes close-on-exec, so it reaches neither tmux nor the mocks). When the lifeline closes (closed by drop, or
/// the process ends by kill or abort), cat receives EOF and the cleanup process cleans up. The outer sh puts the cleanup
/// process in the background and ends immediately, so the cleanup process is no longer a descendant of the decision-table
/// process and is not caught by an abort that stops all descendants. The directory path is passed through the
/// environment, not argv (if it were in argv, pkill would stop the cleanup process). The cleanup process keeps the
/// standard output it was given until it ends, which is how `Lifeline` waits for it.
///
/// kill-server alone is not enough: it only closes the terminals, and a process that does not end on the SIGHUP of that
/// (measured: a bash mock that never came out of its handler and used one core for hours) stays. So the cleanup process
/// takes the sessions of the panes before it stops the server (a pane's process leads a session, which holds everything
/// started in the pane, also the jobs that an interactive shell puts in process groups of their own), waits for them to
/// end, and then sends SIGTERM and SIGKILL to what is left. A session with nothing left costs one `pgrep`.
///
/// No signal reaches a stranger: a process is signalled only when it is in one of those sessions and its environment
/// names the tmux server of this very directory (`TMUX=<socket>,…`, which tmux gives to everything it starts in a pane).
/// The session alone would not do, since the number of a noted pane can be given to a new process once its session is
/// empty, and no other table or real agent has the socket of this directory in its environment. A pid cannot pass to
/// another process between that look and the kill that follows at once: Linux hands out pids in order, so it would
/// have to go through all of them in between.
const SCRIPT: &str = r#"exec 3<&0
( trap '' HUP INT
  cat <&3 > /dev/null
  sessions=$( { tmux -S "$WATCH_SOCK" list-panes -a -F '#{pane_pid}'; cat "$WATCH_DIR/$WATCH_NOTED"; } | grep -x '[1-9][0-9]*' | tr '\n' ',' )
  sessions=${sessions%,}
  tmux -S "$WATCH_SOCK" kill-server
  if [ -n "$sessions" ]; then
    ours() {
      for pid in $(pgrep -s "$sessions"); do
        grep -qzF "TMUX=$WATCH_SOCK," "/proc/$pid/environ" && echo "$pid"
      done
    }
    ended() {
      tries=0
      while found=$(ours); [ -n "$found" ]; do
        [ "$tries" -lt 50 ] || return 1
        tries=$((tries + 1))
        sleep 0.02
      done
    }
    ended || { kill -TERM $found; ended || { kill -KILL $found; ended; }; }
  fi
__OUTSIDE__  rm -rf "$WATCH_DIR" ) < /dev/null 2> /dev/null &
"#;

fn script(mocks: Mocks) -> String {
    let outside = match mocks {
        Mocks::InPanes => "",
        Mocks::InPanesAndOutside => "  pkill -KILL -f \"$WATCH_DIR\"\n",
    };
    SCRIPT.replace("__OUTSIDE__", outside)
}

/// The hold of a decision table on its watchdog. Dropping it makes the watchdog clean up and returns when that is done, so
/// that nothing of the server is running any more.
pub struct Lifeline {
    /// The write end of the watchdog's standard input.
    write: Option<ChildStdin>,
    /// The read end of the cleanup process's standard output, which reaches its end when the cleanup process has ended.
    done: ChildStdout,
}

impl Drop for Lifeline {
    fn drop(&mut self) {
        drop(self.write.take());
        let _ = self.done.read_to_end(&mut Vec::new());
    }
}

/// Starts the watchdog and returns the lifeline. `sock` is the socket of the tmux server, and `dir` is the directory
/// removed at the end. The watchdog also gets its own process group (so it does not receive signals sent to the decision
/// table's process group, such as a terminal Ctrl-C).
pub fn watch(sock: &Path, dir: &Path, mocks: Mocks) -> Lifeline {
    let mut outer = Command::new("/bin/sh")
        .args(["-c", &script(mocks)])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("WATCH_SOCK", sock)
        .env("WATCH_DIR", dir)
        .env("WATCH_NOTED", NOTED_PANES)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .expect("cannot start the watchdog");
    let write = outer.stdin.take().expect("standard input of the watchdog");
    let done = outer.stdout.take().expect("standard output of the watchdog");
    assert!(
        outer.wait().expect("watchdog").success(),
        "cannot move the watchdog to the background"
    );
    Lifeline {
        write: Some(write),
        done,
    }
}

/// Notes in `dir` the panes the server on `sock` has now, so that the watchdog also ends what is left of one that is
/// closed before the table ends (the server no longer lists it then). Call it after opening panes.
pub fn note_panes(sock: &Path, dir: &Path) {
    let listed = Command::new("tmux")
        .arg("-S")
        .arg(sock)
        .args(["list-panes", "-a", "-F", "#{pane_pid}"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .output()
        .expect("tmux");
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(NOTED_PANES))
        .and_then(|mut file| file.write_all(&listed.stdout))
        .expect("cannot note the panes");
}
