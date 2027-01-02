//! Decision table for `tmp-owners`. Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! A temporary HOME holds `~/.claude/sessions/<pid>.json` and conversation logs, and working directories are laid out
//! under `tmp/` in cwd. The live form uses a script named `claude` launched by this decision table (its start time is
//! written to `procStart`; the liveness is the reader of `harness sessions`, which needs the `ps` command to be claude);
//! the dead forms are a name with no record, a reused pid (a record with a different start time), and a pid that is now
//! something other than claude (a record whose start time matches but whose process is a `sleep`).

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, UNIX_EPOCH};

use common::live_claude::{Sleeper, spawn_retrying, start_ticks};
use common::{Scratch, bin, text, write};

const NOTE: &str = "\n※ 生きているセッションのディレクトリは、変更も削除もしない（idle は入力待ちで、生きている）。\n";

fn run(scratch: &Scratch, cwd: &Path) -> Output {
    run_with(scratch, cwd, &[])
}

/// The same with more variables in the environment (the environment is emptied first, so only these and `HOME` reach the executable).
fn run_with(scratch: &Scratch, cwd: &Path, vars: &[(&str, &Path)]) -> Output {
    Command::new(bin())
        .arg("tmp-owners")
        .current_dir(cwd)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &scratch.path)
        .envs(vars.iter().copied())
        .output()
        .expect("tmp-owners")
}

/// Sets the last modification time of a file or directory to `seconds` (seconds since the epoch).
fn touch(path: &Path, seconds: u64) {
    let file = fs::File::open(path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds)).unwrap();
}

/// `%Y-%m-%d %H:%M` in the machine's local time (let date write it).
fn local_minute(seconds: u64) -> String {
    let done = Command::new("date")
        .args([&format!("-d@{seconds}"), "+%Y-%m-%d %H:%M"])
        .output()
        .unwrap();
    text(&done.stdout).trim().to_string()
}

#[test]
fn missing_and_empty_tmp() {
    let scratch = Scratch::new("tmp-owners-empty");
    let cwd = scratch.path.join("work");
    fs::create_dir_all(&cwd).unwrap();
    let done = run(&scratch, &cwd);
    assert_eq!(
        (done.status.code(), text(&done.stdout)),
        (Some(0), "tmp/ がありません\n".to_string())
    );
    // A tmp/ with only a file is a form with no working directory.
    write(&cwd, "tmp/.gitkeep", "");
    let done = run(&scratch, &cwd);
    assert_eq!(text(&done.stdout), "tmp/ に作業ディレクトリはありません\n");
}

#[test]
fn owners_by_session_records() {
    let scratch = Scratch::new("tmp-owners");
    let cwd = scratch.path.join("work");
    let bin_dir = scratch.path.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let fake = common::fake_bin(&bin_dir, "claude", "while :; do sleep 1; done");
    let live = Sleeper(spawn_retrying(&fake));
    let pid = live.0.id();
    // A process that is not claude, whose start time the record gets right: the reader must still call it dead.
    let other = Sleeper(Command::new("sleep").arg("60").spawn().unwrap());
    // A second live session, so that the reading stays whole after the first one ends.
    let keeper = Sleeper(spawn_retrying(&fake));
    let keeper_pid = keeper.0.id();
    let keeper_ticks = start_ticks(keeper_pid);
    let other_pid = other.0.id();
    let other_ticks = start_ticks(other_pid);
    let ticks = start_ticks(pid);
    // The command looks at every process of the machine with `ps`, which on a loaded machine can take longer than the product waits for it; it then takes every recorded pid for alive, and the row of the process that is not
    // claude reads wrong. The `ps` of this table reads only the two processes it judges (`-q`; `-p` reads every process and filters afterwards), in the format the command asks for.
    let real = ["/usr/bin/ps", "/bin/ps"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        .expect("ps");
    common::fake_bin(
        &bin_dir,
        "ps",
        &format!("[ \"$1\" = -A ] && shift\nexec {real} -q {pid},{other_pid},{keeper_pid} \"$@\""),
    );
    let path = format!("{}:/usr/bin:/bin", bin_dir.display());
    let sessions = ".claude/sessions";
    // Live (idle). The conversation log's last modification time is shown in the last-updated column.
    write(
        &scratch.path,
        &format!("{sessions}/{pid}.json"),
        &format!(r#"{{"pid": {pid}, "sessionId": "bbbbbbbb-0000-live", "status": "idle", "procStart": "{ticks}"}}"#),
    );
    let log = scratch.path.join(".claude/projects/-p/bbbbbbbb-0000-live.jsonl");
    write(&scratch.path, ".claude/projects/-p/bbbbbbbb-0000-live.jsonl", "{}\n");
    touch(&log, 1_800_000_000);
    // A reused pid (a record with a different start time) is dead.
    write(
        &scratch.path,
        &format!("{sessions}/1.json"),
        &format!(r#"{{"pid": {pid}, "sessionId": "cccccccc-0000-reused", "status": "busy", "procStart": "1"}}"#),
    );
    // If there are 2 records with the same prefix, take the live one (it is not overwritten by a dead record read
    // earlier in the order). If status is absent, it is "?".
    write(
        &scratch.path,
        &format!("{sessions}/2.json"),
        r#"{"pid": 999999999, "sessionId": "dddddddd-0000-dead", "status": "busy", "procStart": "5"}"#,
    );
    write(
        &scratch.path,
        &format!("{sessions}/3.json"),
        &format!(r#"{{"pid": "{pid}", "sessionId": "dddddddd-0000-live", "procStart": {ticks}}}"#),
    );
    write(
        &scratch.path,
        &format!("{sessions}/{other_pid}.json"),
        &format!(
            r#"{{"pid": {other_pid}, "sessionId": "eeeeeeee-0000-other", "status": "busy", "procStart": "{other_ticks}"}}"#
        ),
    );
    write(
        &scratch.path,
        &format!("{sessions}/{keeper_pid}.json"),
        &format!(r#"{{"pid": {keeper_pid}, "sessionId": "99999999-0000-keeper", "procStart": "{keeper_ticks}"}}"#),
    );
    // Records that cannot be read and records without a sessionId are skipped.
    write(&scratch.path, &format!("{sessions}/4.json"), "{not json");
    write(&scratch.path, &format!("{sessions}/5.json"), r#"{"pid": 1}"#);
    for name in [
        "claude-aaaaaaaa-nobody",
        "claude-bbbbbbbb-live",
        "claude-cccccccc-reused",
        "claude-dddddddd-twice",
        "claude-eeeeeeee-notclaude",
        "素材",
    ] {
        fs::create_dir_all(cwd.join("tmp").join(name)).unwrap();
    }
    touch(&cwd.join("tmp/素材"), 1_700_000_000);
    write(&cwd, "tmp/file.txt", "ディレクトリでないものは並べない\n");

    let vars = [("PATH", Path::new(&path))];
    let done = run_with(&scratch, &cwd, &vars);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let rows: [(&str, String, String, String); 6] = [
        (
            "claude-aaaaaaaa-nobody",
            "終了している".to_string(),
            "不明".to_string(),
            "aaaaaaaa (記録なし)".to_string(),
        ),
        (
            "claude-bbbbbbbb-live",
            "生きている (idle)".to_string(),
            local_minute(1_800_000_000),
            format!("bbbbbbbb-0000-live / pid {pid} / live"),
        ),
        (
            "claude-cccccccc-reused",
            "終了している".to_string(),
            "不明".to_string(),
            format!("cccccccc-0000-reused / pid {pid} / reused"),
        ),
        (
            "claude-dddddddd-twice",
            "生きている (?)".to_string(),
            "不明".to_string(),
            format!("dddddddd-0000-live / pid {pid} / twice"),
        ),
        (
            "claude-eeeeeeee-notclaude",
            "終了している".to_string(),
            "不明".to_string(),
            format!("eeeeeeee-0000-other / pid {other_pid} / notclaude"),
        ),
        (
            "素材",
            "—".to_string(),
            local_minute(1_700_000_000),
            "—（人が置いたもの）".to_string(),
        ),
    ];
    let width = rows.iter().map(|row| row.0.chars().count()).max().unwrap();
    let mut want = String::new();
    for (name, state, seen, owner) in &rows {
        let _ = writeln!(want, "{name:<width$}  {state:<16} 最終更新 {seen}  {owner}");
    }
    want.push_str(NOTE);
    assert_eq!(text(&done.stdout), want);
    // Failing example: once the process ends, the same record is shown as dead.
    drop(live);
    let done = run_with(&scratch, &cwd, &vars);
    let out = text(&done.stdout);
    let line = out
        .lines()
        .find(|line| line.starts_with("claude-bbbbbbbb-live"))
        .unwrap();
    assert!(line.contains("終了している"), "{line}");
}

#[test]
fn the_claude_home_that_claude_config_dir_names_is_the_one_read() {
    // The live session is recorded in the replaced home (`<scratch>/cfg`); a record that names another conversation with the same prefix lies under `<HOME>/.claude`. Passing example: with `CLAUDE_CONFIG_DIR` the
    // replaced home is read and the session is alive. Failing example (before the one rule): the `.claude` under `HOME` was read and the owner was the other conversation. With the variable empty or unset, `HOME/.claude` is read.
    let scratch = Scratch::new("tmp-owners-replaced");
    let cwd = scratch.path.join("work");
    let bin_dir = scratch.path.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let fake = common::fake_bin(&bin_dir, "claude", "while :; do sleep 1; done");
    let live = Sleeper(spawn_retrying(&fake));
    let pid = live.0.id();
    let ticks = start_ticks(pid);
    write(
        &scratch.path,
        &format!("cfg/sessions/{pid}.json"),
        &format!(
            r#"{{"pid": {pid}, "sessionId": "bbbbbbbb-0000-replaced", "status": "idle", "procStart": "{ticks}"}}"#
        ),
    );
    // A live session under `<HOME>/.claude` too, so that the reading of it is whole wherever the tests run.
    let keeper = Sleeper(spawn_retrying(&fake));
    let keeper_pid = keeper.0.id();
    let keeper_ticks = start_ticks(keeper_pid);
    write(
        &scratch.path,
        &format!(".claude/sessions/{keeper_pid}.json"),
        &format!(r#"{{"pid": {keeper_pid}, "sessionId": "99999999-0000-keeper", "procStart": "{keeper_ticks}"}}"#),
    );
    write(
        &scratch.path,
        ".claude/sessions/1.json",
        r#"{"pid": 999999999, "sessionId": "bbbbbbbb-0000-decoy", "status": "busy", "procStart": "5"}"#,
    );
    fs::create_dir_all(cwd.join("tmp/claude-bbbbbbbb-x")).unwrap();
    let cfg = scratch.path.join("cfg");
    let owner = |vars: &[(&str, &Path)]| {
        let done = run_with(&scratch, &cwd, vars);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        text(&done.stdout)
            .lines()
            .find(|line| line.starts_with("claude-bbbbbbbb-x"))
            .unwrap()
            .to_string()
    };
    let replaced = owner(&[("CLAUDE_CONFIG_DIR", &cfg)]);
    assert!(
        replaced.contains("生きている (idle)") && replaced.contains("bbbbbbbb-0000-replaced"),
        "{replaced}"
    );
    for vars in [vec![], vec![("CLAUDE_CONFIG_DIR", Path::new(""))]] {
        let default = owner(&vars);
        assert!(
            default.contains("終了している") && default.contains("bbbbbbbb-0000-decoy"),
            "{default}"
        );
    }
}

/// A directory that holds a `ps` which shows only `pid`, so that what else runs on the machine does not decide.
fn ps_of(scratch: &Scratch, pid: u32) -> String {
    let bin_dir = scratch.path.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let real = ["/usr/bin/ps", "/bin/ps"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        .expect("ps");
    common::fake_bin(
        &bin_dir,
        "ps",
        &format!("[ \"$1\" = -A ] && shift\nexec {real} -q {pid} \"$@\""),
    );
    format!("{}:/usr/bin:/bin", bin_dir.display())
}

/// `tmp-owners` in a shell whose parent has ended, so that no agent is above it, however the tests were started.
fn run_outside_an_agent(scratch: &Scratch, cwd: &Path, path: &str) -> String {
    let (out, done) = (scratch.path.join("out"), scratch.path.join("done"));
    let _ = fs::remove_file(&done);
    let script = "( sleep 0.2; \"$0\" tmp-owners > \"$1\" 2>&1; : > \"$2\" ) > /dev/null 2>&1 &";
    let started = Command::new("sh")
        .args(["-c", script])
        .arg(bin())
        .args([&out, &done])
        .current_dir(cwd)
        .env_clear()
        .envs(crate::common::profile_env())
        .env(common::LANG_ENV, common::LANG_JA)
        .env("PATH", path)
        .env("HOME", &scratch.path)
        .status()
        .unwrap();
    assert!(started.success());
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while !done.exists() {
        assert!(std::time::Instant::now() < until, "tmp-owners did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    fs::read_to_string(out).unwrap()
}

#[test]
fn an_empty_home_calls_nothing_dead_while_a_claude_runs_and_everything_dead_when_none_does() {
    use std::os::unix::process::CommandExt;
    let scratch = Scratch::new("tmp-owners-unread");
    let cwd = scratch.path.join("work");
    fs::create_dir_all(cwd.join("tmp/claude-aaaaaaaa-nobody")).unwrap();
    // A process that goes by the name `claude`, under another `HOME`: the running session of a command typed with a wrong `HOME`.
    let claude = Sleeper(
        Command::new("sleep")
            .arg0("claude")
            .arg("60")
            .env_clear()
            .envs(crate::common::profile_env())
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", scratch.path.join("another"))
            .spawn()
            .unwrap(),
    );
    let other = Sleeper(Command::new("sleep").arg("60").spawn().unwrap());
    let line = |pid: u32| {
        let path = ps_of(&scratch, pid);
        run_outside_an_agent(&scratch, &cwd, &path)
    };
    // Failing: the `claude` runs, so nothing is called dead and one line names it.
    let out = line(claude.0.id());
    assert!(!out.contains("終了している"), "{out}");
    assert!(out.contains("不明"), "{out}");
    assert!(
        out.contains(&format!(
            "別の HOME の claude か codex が動いていて、この HOME には動いているセッションの記録が無い（pid {}",
            claude.0.id()
        )),
        "{out}"
    );
    // Passing: a plain shell and no agent runs, so the reading is whole.
    let out = line(other.0.id());
    assert!(out.contains("終了している"), "{out}");
    assert!(!out.contains("セッションの記録を読めない"), "{out}");
}

#[test]
fn a_sessions_directory_that_cannot_be_listed_is_said_and_nothing_is_called_dead() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("tmp-owners-denied");
    let cwd = scratch.path.join("work");
    fs::create_dir_all(cwd.join("tmp/claude-aaaaaaaa-nobody")).unwrap();
    let records = scratch.path.join(".claude/sessions");
    fs::create_dir_all(&records).unwrap();
    fs::set_permissions(&records, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&records).is_ok() {
        common::not_run::case(common::not_run::READS_ANY_MODE, "a directory that cannot be listed");
        return;
    }
    let out = text(&run(&scratch, &cwd).stdout);
    fs::set_permissions(&records, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!out.contains("終了している"), "{out}");
    assert!(out.contains(&format!("{} を一覧できない", records.display())), "{out}");
}
