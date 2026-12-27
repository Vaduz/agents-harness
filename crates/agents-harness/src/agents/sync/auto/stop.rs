//! The time limits, and launching the upgrading sync within them (the limit of the sync and of the commit, and stopping the
//! sync together with the processes under it).

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::Synced;
use crate::{data, pin, process};

/// Time to wait for the upgrading sync (seconds). If the remaining time to the deadline minus the grace (`run_limit`)
/// is shorter than this, it shrinks to that.
pub(super) const UPDATE_TIMEOUT: u64 = 300;
/// Time to wait (seconds) between SIGTERM and SIGKILL when stopping the upgrading sync and the commit. This amount is
/// subtracted from the deadline for both limits.
pub(super) const STOP_GRACE: u64 = 10;

/// The limit (seconds) for the upgrading sync and the commit (→
/// docs/decisions/sync.md#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する). The grace for stopping
/// (`grace`; production passes `STOP_GRACE`) is subtracted from the remaining time to the deadline. The limit and the grace together do not exceed
/// the deadline. Even if no time remains, 1 second is given.
pub(super) fn run_limit(deadline: Instant, now: Instant, grace: u64) -> u64 {
    deadline
        .saturating_duration_since(now)
        .as_secs()
        .saturating_sub(grace)
        .max(1)
}

/// Launch the upgrading `sync --to <latest>` as a separate process with the executable that is running now (so as not
/// to pollute the hook's stdout). PYTHONPATH is removed, and the clone is passed in CLAUDE_PROJECT_DIR. It is cut off
/// after `timeout` seconds.
pub(super) fn run_sync(root: &Path, latest: &str, timeout: u64) -> Synced {
    let exe = pin::exe::current_exe()
        .or_else(|| env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from(data::EXECUTABLE));
    run_command(sync_command(&exe, root, latest), &exe, timeout)
}

/// The command that launches the upgrading sync with `exe` (unit tests replace `exe`, and set up the child before `run_command`).
fn sync_command(exe: &Path, root: &Path, latest: &str) -> Command {
    let mut command = Command::new(exe);
    command
        .args(["sync", "--to", latest])
        .current_dir(root)
        .env_remove("PYTHONPATH")
        .env("CLAUDE_PROJECT_DIR", root);
    command
}

/// Run the upgrading sync `command` (the one `sync_command` made for `exe`) within `timeout` seconds.
///
/// It is launched in a new process group, and when it hits the limit, it is stopped together with the mise install
/// under it and the sync of the new version that it handed over to (`process::group::run_group`; →
/// docs/decisions/sync.md#自動のバージョンアップの打ち切りは子のプロセスグループごと停止する). Previously only the child was killed with SIGKILL, so the
/// handed-over sync kept running after the stop and could rewrite the clone. mise (2026.8.10) ends at once on both
/// SIGTERM and SIGKILL and leaves a mark of an install in progress, so the next `pin::mise::ensure_installed` installs again
/// (measured).
fn run_command(mut command: Command, exe: &Path, timeout: u64) -> Synced {
    match process::group::run_group(
        &mut command,
        Duration::from_secs(timeout),
        Duration::from_secs(STOP_GRACE),
        &mut |_| {},
    ) {
        process::group::Grouped::Done { code, output } => Synced::Exited(code.unwrap_or(-1), output),
        process::group::Grouped::Spawn(err) => Synced::Exited(1, crate::reasons::os_error(&err, exe)),
        process::group::Grouped::TimedOut { forced, output } => Synced::Stopped {
            limit: timeout,
            forced,
            output,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sync::auto::fixture::Repo;
    use crate::process;
    use crate::test_support::gone;

    /// Runs `exe` as the upgrading sync, with SIGTERM at its default action whatever this test run inherited (a test that expects
    /// "SIGTERM stops the sync" must not depend on how the test run was started; `process::test_exec::term_default`).
    fn synced_with(exe: &Path, root: &Path, timeout: u64) -> Synced {
        let mut command = sync_command(exe, root, "v0.0.2-probe");
        process::test_exec::term_default(&mut command);
        run_command(command, exe, timeout)
    }

    #[test]
    fn run_limit_follows_the_deadline() {
        let now = Instant::now();
        // Subtract the grace for stopping from the remaining time to the deadline.
        assert_eq!(
            run_limit(now + Duration::from_secs(540), now, STOP_GRACE),
            540 - STOP_GRACE
        );
        assert_eq!(
            run_limit(
                now + Duration::from_secs(300),
                now + Duration::from_secs(60),
                STOP_GRACE
            ),
            240 - STOP_GRACE
        );
        // Even if the remaining time is shorter than the grace, or the deadline has passed, 1 second is given.
        assert_eq!(run_limit(now + Duration::from_secs(5), now, STOP_GRACE), 1);
        assert_eq!(run_limit(now, now + Duration::from_secs(5), STOP_GRACE), 1);
    }

    #[test]
    fn slow_sync_is_stopped_with_its_children() {
        // Failing example: the upgrading sync is longer than the limit. The sh standing in for
        // sync launches a marked sleep as a grandchild (corresponding to the mise install and the handed-over sync).
        // Put an echo before and after so that sh does not replace itself with sleep by exec. If only the child were
        // stopped, the grandchild would remain.
        let repo = Repo::new();
        let sleeper = repo.marked_sleep("slow-sync");
        let script = repo.root.parent().unwrap().join("slow-sync.sh");
        process::test_exec::write_exec(
            &script,
            &format!(
                "#!/bin/sh\necho 入れている\n\"{}\" 600\necho 終わった\n",
                sleeper.display()
            ),
        );
        let started = Instant::now();
        match synced_with(&script, &repo.root, 1) {
            Synced::Stopped { limit, forced, output } => {
                assert_eq!(limit, 1);
                assert!(!forced, "sent SIGKILL to a sync that ends on SIGTERM");
                assert_eq!(
                    output, "入れている\n",
                    "does not return the output from before the stop"
                );
            }
            Synced::Exited(code, output) => panic!("does not stop a sync that exceeded the limit ({code}: {output})"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(1 + STOP_GRACE),
            "waited for the grace period although it ended on SIGTERM"
        );
        assert!(gone(&sleeper), "a process under the upgrading sync remains");
        // Passing example: if it ends within the limit, return the exit code and the output.
        process::test_exec::write_exec(&script, "#!/bin/sh\necho バージョンアップした\necho 誤り >&2\nexit 3\n");
        match synced_with(&script, &repo.root, 5) {
            Synced::Exited(code, output) => {
                assert_eq!(code, 3);
                assert!(
                    output.contains("バージョンアップした\n") && output.contains("誤り\n"),
                    "{output}"
                );
            }
            Synced::Stopped { .. } => panic!("stopped a sync that ended within the limit"),
        }
    }
}
