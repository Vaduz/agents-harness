//! Decision table for `harness tmp-clean`: the command of its own that clears the working directories of a Worker whose task is over (the same decision `harness restart --closed` takes, typed from the Organizer's clone). The tools
//! are in `support`.

use super::support::{ALL_TMP, Fleet, closed, make_tmp, tmp_names, write_task_log};
use crate::common::{bin, text};
use std::process::Command;

/// `harness tmp-clean` typed in the Organizer's clone, in the environment of the throwaway server (the sessions are the mocks in its panes).
fn tmp_clean(fleet: &Fleet, args: &[&str]) -> (i32, String) {
    let mut command = Command::new(bin());
    command
        .arg("tmp-clean")
        .args(args)
        .current_dir(&fleet.org)
        .env_clear()
        .envs(crate::common::profile_env())
        .envs(
            fleet
                .server
                .env
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str())),
        );
    let done = command.output().unwrap();
    (
        done.status.code().unwrap_or(-1),
        text(&done.stdout) + &text(&done.stderr),
    )
}

// The same decision as a command of its own, with no restart: pointed at Worker 2 from the Organizer's clone. `--check` says what would go; without it the directory that no running conversation owns goes and the rest stay.
// A Worker that is not there, and a task that is not over, are said and nothing is deleted.
#[test]
fn tmp_clean_clears_the_directories_of_a_worker_whose_task_is_over_as_a_command_of_its_own() {
    let Some(closed) = closed("restart-tmp-clean") else {
        return;
    };
    let worker = closed.worker.clone();
    make_tmp(&closed, &worker);
    let every = || ALL_TMP.iter().map(ToString::to_string).collect::<Vec<_>>();
    // Failing: the task is being worked, a Worker that does not exist.
    write_task_log(&closed, &[]);
    let (code, out) = tmp_clean(&closed, &["--worker", "2"]);
    assert!(code == 0 && out.contains("担当が作業中"), "{out}");
    let (code, out) = tmp_clean(&closed, &["--worker", "9"]);
    assert!(code == 1 && out.contains("Worker 9 の clone が"), "{out}");
    assert_eq!(tmp_names(&worker), every());
    // Passing: the task is over. `--check` deletes nothing; the command deletes the one.
    write_task_log(&closed, &["reported", "accepted"]);
    let (code, out) = tmp_clean(&closed, &["--worker", "2", "--check"]);
    assert!(
        code == 0 && out.contains("--check なので消さない") && out.contains("claude-aaaaaaaa-gone"),
        "{out}"
    );
    assert_eq!(tmp_names(&worker), every());
    let (code, out) = tmp_clean(&closed, &["--worker", "2"]);
    assert!(
        code == 0 && out.contains("作業用のディレクトリを消した（1 個）: claude-aaaaaaaa-gone"),
        "{out}"
    );
    assert_eq!(
        tmp_names(&worker),
        [
            "2026-11-13-notes",
            "claude-aaaaaaaa-kept",
            "claude-bbbbbbbb-alive",
            "material"
        ]
    );
}
