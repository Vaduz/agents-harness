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

/// `harness tmp-clean --worker 2` with more variables in the environment.
fn tmp_clean_with(fleet: &Fleet, args: &[&str], vars: &[(&str, &std::path::Path)]) -> (i32, String) {
    let mut command = Command::new(bin());
    command
        .args(["tmp-clean", "--worker", "2"])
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
        )
        .envs(vars.iter().copied());
    let done = command.output().unwrap();
    (
        done.status.code().unwrap_or(-1),
        text(&done.stdout) + &text(&done.stderr),
    )
}

// A running `claude` with no record, outside the cleared clone: it may own any of the directories, so nothing is deleted, although the other sessions are read. The mock sessions are shell scripts that `ps` does not show as `claude`,
// so this one is a process that goes by that name.
#[test]
fn tmp_clean_deletes_nothing_while_a_running_claude_outside_the_clone_has_no_record() {
    let Some(closed) = closed("restart-tmp-clean-unrecorded") else {
        return;
    };
    let worker = closed.worker.clone();
    make_tmp(&closed, &worker);
    write_task_log(&closed, &["reported", "accepted"]);
    let other = closed.clone_of("c#14");
    closed
        .server
        .pane("unrecorded", &other, "exec bash -c 'exec -a claude sleep 300'");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    // `--check` until `ps` shows the process; then the command itself.
    loop {
        let (_, out) = tmp_clean_with(&closed, &["--check"], &[]);
        if out.contains("動いている claude の記録を読めない") {
            break;
        }
        assert!(std::time::Instant::now() < until, "{out}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (code, out) = tmp_clean_with(&closed, &[], &[]);
    assert!(
        code == 1 && out.contains("動いている claude の記録を読めない") && out.contains(&other.display().to_string()),
        "{out}"
    );
    assert_eq!(tmp_names(&worker), ALL_TMP);
}

// The records are not where the command looks (`CLAUDE_CONFIG_DIR` names an empty directory) and no running session is read, although the command runs inside an agent session (the variable says so): nothing is deleted. The mock
// sessions are shell scripts that `ps` does not show as `claude`, so this is all that can tell that something runs.
#[test]
fn tmp_clean_deletes_nothing_when_no_running_session_is_read_from_inside_one() {
    let Some(closed) = closed("restart-tmp-clean-unread") else {
        return;
    };
    let worker = closed.worker.clone();
    make_tmp(&closed, &worker);
    write_task_log(&closed, &["reported", "accepted"]);
    let empty = closed.base.join("no-claude-home");
    std::fs::create_dir_all(&empty).unwrap();
    let vars = [
        ("CLAUDE_CONFIG_DIR", empty.as_path()),
        ("CLAUDE_CODE_SESSION_ID", std::path::Path::new("own-session")),
    ];
    let (code, out) = tmp_clean_with(&closed, &[], &vars);
    assert!(
        code == 1 && out.contains("エージェントのセッションの中で実行しているのに"),
        "{out}"
    );
    assert_eq!(tmp_names(&worker), ALL_TMP);
}
