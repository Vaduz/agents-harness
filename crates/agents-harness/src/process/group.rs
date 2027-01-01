//! Running a command in a new process group and stopping the whole group at the limit, so what the child left running is stopped too.

use std::fmt::Write as _;
use std::process::Command;
use std::time::Duration;

use super::{
    DRAIN_WAIT, Done, Failure, Reader, SIGKILL, finish_both, keep_both, reader, settle, signal_group,
    spawn_grouped_piped, stop_group, text_of, wait_until,
};

/// The result of `run_group()`. The output is stdout and stderr mixed in the order they arrived.
pub enum Grouped {
    /// Finished within the limit.
    Done { code: Option<i32>, output: String },
    /// Cannot be started.
    Spawn(std::io::Error),
    /// Stopped because the limit was hit. `forced` is whether the started child did not finish within the grace period after SIGTERM and was stopped with SIGKILL.
    TimedOut { forced: bool, output: String },
}

/// Starts `command` in a new process group and cuts it off at `timeout`. Stdin is closed.
///
/// On cutting off, it calls `at_timeout` with the pid of the started child, then sends SIGTERM to the whole group, and when the child has ended
/// (seen without reaping it) or `grace` has passed, sends SIGKILL to the group, so what the child left is stopped too. The child is reaped last. If only the child is killed with SIGKILL, a git commit leaves `index.lock` and the processes of the pre-commit
/// hook and the checks under it (measured with git 2.43.0 → docs/decisions/sync.md#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する). With SIGTERM, git removes the lock and exits.
/// In the automatic upgrade `sync --to`, the mise install under it and the sync of the new version it passed back would be left (→ docs/decisions/sync.md#自動のバージョンアップの打ち切りは子のプロセスグループごと停止する).
pub fn run_group(
    command: &mut Command,
    timeout: Duration,
    grace: Duration,
    at_timeout: &mut dyn FnMut(u32),
) -> Grouped {
    use std::sync::{Arc, Mutex};
    let mut child = match spawn_grouped_piped(command) {
        Ok(child) => child,
        Err(err) => return Grouped::Spawn(err),
    };
    let pid = child.id();
    let output = Arc::new(Mutex::new(Vec::<u8>::new()));
    let keep = |pipe: std::os::fd::OwnedFd| {
        let kept = Arc::clone(&output);
        reader(pipe, move |bytes| {
            if let Ok(mut all) = kept.lock() {
                all.extend_from_slice(bytes);
            }
            true
        })
    };
    let readers: Vec<Reader> = [
        child.stdout.take().map(std::os::fd::OwnedFd::from),
        child.stderr.take().map(std::os::fd::OwnedFd::from),
    ]
    .into_iter()
    .flatten()
    .map(keep)
    .collect();
    let drained = |readers: Vec<Reader>| {
        settle(&readers.iter().collect::<Vec<_>>(), DRAIN_WAIT);
        let bytes = output.lock().map_or_default(|all| all.clone());
        String::from_utf8_lossy(&bytes).into_owned()
    };
    if let Some(status) = wait_until(&mut child, timeout) {
        return Grouped::Done {
            code: status.code(),
            output: drained(readers),
        };
    }
    at_timeout(pid);
    let forced = stop_group(pid, grace);
    let _ = child.wait();
    Grouped::TimedOut {
        forced,
        output: drained(readers),
    }
}

/// `run()` for a prepared `Command` (the caller sets the program, arguments, directory, and environment), with the output **capped**: the first `max_bytes` of stdout
/// and of stderr are kept and the rest is read and thrown away, with a line saying so added to stderr. The child runs in a new process group, which is stopped
/// as a whole when `timeout` passes. Stdin is closed. This is the runner of `watch`'s git, whose output (a diff of a long-unpulled branch) can be large and
/// whose environment must be scrubbed, which `run_with_env()` (additions only) cannot do.
pub fn run_capped(command: &mut Command, timeout: Duration, max_bytes: usize) -> Result<Done, Failure> {
    let mut child = spawn_grouped_piped(command).map_err(Failure::Spawn)?;
    let pid = child.id();
    let readers = keep_both(&mut child, max_bytes);
    let Some(status) = wait_until(&mut child, timeout) else {
        signal_group(pid, SIGKILL);
        let _ = child.wait();
        return Err(Failure::Timeout);
    };
    let [out, err] = finish_both(readers);
    let (cut, stdout, mut stderr) = (out.cut || err.cut, text_of(out.bytes), text_of(err.bytes));
    if cut {
        let _ = write!(stderr, "\n(output over {max_bytes} bytes was cut)");
    }
    Ok(Done {
        code: status.code(),
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::test_exec::{self, scratch_with_sleeper, term_default};
    use crate::test_support::{alive, appears, gone};
    use std::env;
    use std::fs;
    use std::thread;
    use std::time::Instant;

    #[test]
    fn run_group_stops_the_whole_group() {
        // When stopping a child, do not leave the processes under the child either.
        let base = env::temp_dir().join(format!("agents-harness-group-{}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        let sleeper = base.join("group-sleeper");
        test_exec::copy_sleep(&sleeper);
        let run = |script: &str, timeout: u64, grace: u64, seen: &mut u32| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            term_default(&mut command);
            run_group(
                &mut command,
                Duration::from_secs(timeout),
                Duration::from_secs(grace),
                &mut |pid| *seen = pid,
            )
        };
        // Passing example: if it finishes within the limit, it returns the exit code and output (stdout and stderr) and does not stop it.
        let mut seen = 0;
        match run("echo 出力; echo 誤り >&2; exit 3", 5, 1, &mut seen) {
            Grouped::Done { code, output } => {
                assert_eq!(code, Some(3));
                assert!(output.contains("出力\n") && output.contains("誤り\n"), "{output}");
            }
            _ => panic!("stopped although it ended within the limit"),
        }
        assert_eq!(seen, 0);
        // The two failing examples below each wait for a limit of 1 second and share nothing but the directory (each has a copy of
        // sleep of its own, so that whether a grandchild is left is looked up by its own name), so they run at the same time.
        let ignoring = base.join("group-sleeper-ignoring");
        test_exec::copy_sleep(&ignoring);
        let (terminated, forced) = thread::scope(|scope| {
            let terminated = scope.spawn(|| {
                // Failing example: a child and grandchild that exceed the limit are stopped by SIGTERM to the group (SIGKILL is not sent).
                let mut seen = 0;
                let script = format!("echo 始めた; \"{}\" 600", sleeper.display());
                let started = Instant::now();
                let done = run(&script, 1, 600, &mut seen);
                (done, started.elapsed(), seen)
            });
            let forced = scope.spawn(|| {
                // Failing example: a child and grandchild that ignore SIGTERM are stopped by SIGKILL to the group after the grace period.
                let mut seen = 0;
                let script = format!("trap '' TERM; \"{}\" 600", ignoring.display());
                run(&script, 1, 1, &mut seen)
            });
            (terminated.join().unwrap(), forced.join().unwrap())
        });
        let (done, elapsed, seen) = terminated;
        match done {
            Grouped::TimedOut { forced, output } => {
                assert!(!forced, "sent SIGKILL to a child that ends on SIGTERM");
                assert_eq!(output, "始めた\n", "does not return the output up to the stop");
            }
            _ => panic!("does not stop a child over the limit"),
        }
        assert!(
            elapsed < crate::test_support::EVENT_LIMIT,
            "waited for the grace period although it ended on SIGTERM"
        );
        assert_ne!(seen, 0, "does not pass the child pid before terminating it");
        assert!(gone(&sleeper), "a grandchild remained");
        match forced {
            Grouped::TimedOut { forced, .. } => assert!(forced, "does not report that it was stopped with SIGKILL"),
            _ => panic!("does not stop a child over the limit"),
        }
        assert!(gone(&ignoring), "a grandchild that ignores SIGTERM remained");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn run_group_stops_what_the_ended_child_left_in_its_group_and_a_reaped_child_is_not_signalled() {
        let (_base, sleeper) = scratch_with_sleeper("group-leftover");
        let run = |script: &str, timeout: u64, grace: u64| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            term_default(&mut command);
            run_group(
                &mut command,
                Duration::from_secs(timeout),
                Duration::from_secs(grace),
                &mut |_| {},
            )
        };
        // Failing example: the child ends on SIGTERM and leaves a grandchild that ignores SIGTERM. The end is seen while the zombie still holds the pid, so the
        // grandchild is stopped by SIGKILL at once (not after the grace period), and SIGKILL is not reported for the child.
        let script = format!(
            "trap '' TERM; \"{}\" 600 >/dev/null 2>&1 & trap 'exit 0' TERM; wait",
            sleeper.display()
        );
        let started = Instant::now();
        match run(&script, 1, 600) {
            Grouped::TimedOut { forced, .. } => {
                assert!(!forced, "SIGKILL was reported for a child that ended on SIGTERM");
            }
            _ => panic!("the child over the limit was not stopped"),
        }
        assert!(
            started.elapsed() < crate::test_support::EVENT_LIMIT,
            "the grace period was waited for after the child ended"
        );
        let gone = Instant::now() + crate::test_support::EVENT_LIMIT;
        while alive(&sleeper) && Instant::now() < gone {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(&sleeper), "the grandchild left in the group stayed");
        // Passing example: a child that ended within the limit was reaped, so nothing is sent to its group (the number may be someone else's) and the
        // grandchild left in the group keeps running. It is stopped here by hand with the pid the child printed.
        let script = format!("echo $$; \"{}\" 600 >/dev/null 2>&1 & exit 0", sleeper.display());
        let pid = match run(&script, 5, 1) {
            Grouped::Done { code, output } => {
                assert_eq!(code, Some(0));
                output.trim().parse::<i32>().expect("the child's pid")
            }
            _ => panic!("the child that ended within the limit was stopped"),
        };
        assert!(appears(&sleeper), "run_group signalled the group of a reaped pid");
        // SAFETY: kill sends one signal to the group this test started.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
        let gone = Instant::now() + crate::test_support::EVENT_LIMIT;
        while alive(&sleeper) && Instant::now() < gone {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(&sleeper), "the grandchild was not stopped by hand");
    }

    #[test]
    fn run_capped_keeps_the_head_of_the_output_says_it_cut_and_stops_a_slow_child() {
        // Passing example: a small output comes back whole with its exit code. Failing examples: an output over the cap is cut with a note, and a child over the limit is a timeout.
        let mut small = Command::new("sh");
        small.args(["-c", "printf abc; printf def >&2; exit 3"]);
        let done = run_capped(&mut small, crate::test_support::EVENT_LIMIT, 1024)
            .ok()
            .expect("small");
        assert_eq!(
            (done.code, done.stdout.as_str(), done.stderr.as_str()),
            (Some(3), "abc", "def")
        );
        let mut big = Command::new("sh");
        big.args(["-c", "head -c 100000 /dev/zero | tr '\\0' x"]);
        let done = run_capped(&mut big, crate::test_support::EVENT_LIMIT, 1000)
            .ok()
            .expect("big");
        assert_eq!(done.stdout.len(), 1000);
        assert!(
            done.stderr.contains("output over 1000 bytes was cut"),
            "{:?}",
            done.stderr
        );
        let mut slow = Command::new("sh");
        slow.args(["-c", "sleep 600"]);
        let began = Instant::now();
        assert!(matches!(
            run_capped(&mut slow, Duration::from_millis(200), 1024),
            Err(Failure::Timeout)
        ));
        assert!(began.elapsed() < crate::test_support::EVENT_LIMIT);
    }

    /// `run_capped()` returns within `DRAIN_WAIT` of the end of a child that ended within the limit even when something it started holds the output pipe, with the exit code and the output read until
    /// then. (Passing example: an output with no holder is read whole, in `run_capped_keeps_the_head_of_the_output_says_it_cut_and_stops_a_slow_child`.)
    #[test]
    fn run_capped_is_not_held_by_a_grandchild_that_holds_the_pipe() {
        let (_base, sleeper) = scratch_with_sleeper("capped-holder");
        let mut holder = Command::new("sh");
        holder.args(["-c", &format!("echo out; \"{}\" 600 & exit 3", sleeper.display())]);
        term_default(&mut holder);
        let started = Instant::now();
        // The limit of the run is past EVENT_LIMIT too: a call that waited for it would fail the check below.
        let done = run_capped(&mut holder, Duration::from_secs(600), 1024)
            .ok()
            .expect("the child ended within the limit");
        assert!(
            started.elapsed() < crate::test_support::EVENT_LIMIT,
            "the caller waited for the holder of the pipe"
        );
        assert_eq!((done.code, done.stdout.as_str()), (Some(3), "out\n"));
        let _ = Command::new("pkill").arg("-KILL").arg("-f").arg(&sleeper).status();
        assert!(gone(&sleeper));
    }
}
