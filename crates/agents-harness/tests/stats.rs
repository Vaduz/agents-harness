//! The decision table of `harness stats`: the four totals made from a hand-written events log and tasks log, what it says of the time it cannot know, the page it writes, and the refusals.
//! Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The logs are written under a `XDG_STATE_HOME` of the scratch directory and `HOME` is the scratch directory, so nothing of the machine's is read or written. The span is given as dates (`--since`, `--until`), so the
//! answers do not depend on the clock, and the time zone is fixed to UTC for the same reason.

mod common;

use std::fs;
use std::path::Path;

use common::{Scratch, run_isolated, text, write};

const DAY: &str = "2026-11-02";

fn at(time: &str) -> String {
    format!("{DAY}T{time}:00.000Z")
}

#[allow(clippy::too_many_arguments)]
fn session(
    under: &Path,
    time: &str,
    pid: u32,
    agent: &str,
    id: &str,
    from: Option<&str>,
    to: Option<&str>,
    cause: &str,
) -> String {
    serde_json::json!({
        "schema": 1, "event": "session", "at": at(time), "agent": agent, "session": format!("{agent}-{id}"),
        "pid": pid, "clone": format!("repo{pid}"), "cwd": under.join(format!("repo{pid}")).display().to_string(), "role": null,
        "from": from, "to": to, "cause": cause,
    })
    .to_string()
}

fn lifecycle(time: &str, kind: &str) -> String {
    serde_json::json!({"schema": 1, "event": "watch", "at": at(time), "kind": kind}).to_string()
}

fn quota(time: &str, percent: f64, resets: &str) -> String {
    serde_json::json!({"schema": 1, "event": "quota", "at": at(time), "backend": "claude", "window": "5h",
        "used_percent": percent, "resets_at": at(resets)})
    .to_string()
}

fn task(event: &str, time: &str, issue: &str, extra: serde_json::Value) -> String {
    let mut line = serde_json::json!({
        "schema": 1, "event": event, "at": at(time), "repo": "repo-1", "issue": issue, "clone": "repo2", "worker": 2,
        "by": {"role": "organizer", "clone": "repo", "session": null},
    });
    for (key, value) in extra.as_object().cloned().unwrap_or_default() {
        line[key] = value;
    }
    line.to_string()
}

struct World {
    scratch: Scratch,
}

impl World {
    /// A log that begins at 03:00 of the day (the first three hours are before it), with a Claude session (waiting 30 minutes), a Codex session, a quota window of two cycles, and the tasks of repo2.
    fn new() -> World {
        let scratch = Scratch::new("stats");
        let events = [
            lifecycle("03:00", "started"),
            session(
                &scratch.path,
                "03:00",
                2,
                "claude",
                "aaaa",
                None,
                Some("idle"),
                "baseline",
            ),
            session(
                &scratch.path,
                "03:00",
                3,
                "codex",
                "bbbb",
                None,
                Some("busy"),
                "baseline",
            ),
            session(
                &scratch.path,
                "04:00",
                2,
                "claude",
                "aaaa",
                Some("idle"),
                Some("waiting"),
                "change",
            ),
            session(
                &scratch.path,
                "04:30",
                2,
                "claude",
                "aaaa",
                Some("waiting"),
                Some("busy"),
                "change",
            ),
            quota("03:30", 10.0, "08:00"),
            quota("05:00", 40.0, "08:00"),
            quota("09:00", 5.0, "13:00"),
            lifecycle("12:00", "stopped"),
            "not a line".to_string(),
        ]
        .join("\n");
        write(
            &scratch.path,
            "state/agents-harness/events/2026-11.jsonl",
            &format!("{events}\n"),
        );
        let tasks = [
            task("assigned", "03:30", "alpha", serde_json::json!({})),
            task("reported", "05:30", "alpha", serde_json::json!({"commit": "abc"})),
            task("accepted", "06:30", "alpha", serde_json::json!({})),
        ]
        .join("\n");
        write(
            &scratch.path,
            "state/agents-harness/tasks/repo-1/events.jsonl",
            &format!("{tasks}\n"),
        );
        write(
            &scratch.path,
            "state/agents-harness/tasks/repo-1/root",
            &format!("{}/repo\n", scratch.path.display()),
        );
        // The conversation record of the Claude session: one reply of 7 output tokens at 04:00.
        write(
            &scratch.path,
            "home/.claude/projects/-w-repo2/aaaa.jsonl",
            &format!(
                "{}\n",
                serde_json::json!({"type": "assistant", "timestamp": at("04:00"), "message": {"id": "m1", "usage": {
                    "input_tokens": 1, "output_tokens": 7, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0}}})
            ),
        );
        World { scratch }
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        self.run_in("ja", args)
    }

    fn run_in(&self, language: &str, args: &[&str]) -> (Option<i32>, String, String) {
        let state = self.scratch.path.join("state");
        let home = self.scratch.path.join("home");
        let done = run_isolated(
            &self.scratch.path,
            args,
            &[
                ("HOME", home.display().to_string()),
                ("XDG_STATE_HOME", state.display().to_string()),
                ("TZ", "UTC".to_string()),
                ("AGENTS_HARNESS_LANG", language.to_string()),
            ],
        );
        (done.status.code(), text(&done.stdout), text(&done.stderr))
    }

    /// The text of the terminal and the page of one run over the day `day`.
    fn text_and_page(&self, language: &str, day: &str) -> (String, String) {
        let path = self.scratch.path.join(format!("{language}-{day}.html"));
        let (code, out, err) = self.run_in(
            language,
            &[
                "stats",
                "--all",
                "--since",
                day,
                "--until",
                day,
                "--html",
                &path.display().to_string(),
            ],
        );
        assert_eq!(code, Some(0), "{err}");
        (out, read_page(&path))
    }

    /// The same world with no change of state in the log: the sessions are there and nobody waited.
    fn without_waits() -> World {
        let world = World::new();
        let log = world.scratch.path.join("state/agents-harness/events/2026-11.jsonl");
        let all = fs::read_to_string(&log).unwrap();
        let kept: Vec<&str> = all.lines().filter(|line| !line.contains("\"change\"")).collect();
        fs::write(&log, kept.join("\n") + "\n").unwrap();
        world
    }

    fn stats(&self, extra: &[&str]) -> (Option<i32>, String, String) {
        let mut args = vec!["stats", "--all", "--since", DAY, "--until", DAY];
        args.extend_from_slice(extra);
        self.run(&args)
    }
}

#[test]
fn the_four_totals_are_made_from_the_logs() {
    let world = World::new();
    let (code, out, err) = world.stats(&[]);
    assert_eq!(code, Some(0), "{err}");
    for title in ["Issue ごとの所要", "セッションの 1 日", "ユーザ待ち", "クォータの推移"] {
        assert!(out.contains(title), "{title}\n{out}");
    }
    // Issue: 03:30 → 06:30 is 3h00m, the report to the acceptance is 1h00m, and the tokens are those of the sessions of repo2 (claude-aaaa is the session of repo2, and its record has 7 output tokens).
    assert!(
        out.contains("#alpha") && out.contains("3h00m") && out.contains("1h00m"),
        "{out}"
    );
    let row = out.lines().find(|line| line.contains("#alpha")).unwrap();
    let cells: Vec<&str> = row.split_whitespace().collect();
    assert_eq!(&cells[cells.len() - 4..], ["1", "7", "0", "0"], "{row}");
    // Waiting: 04:00–04:30.
    assert!(out.contains("合計: 30m（1 回）"), "{out}");
    // Quota: two cycles, the first 10 → 40.
    assert!(out.contains("10 → 40（40）") && out.contains("5 → 5（5）"), "{out}");
}

#[test]
fn what_cannot_be_known_is_said_and_is_never_a_zero() {
    let world = World::new();
    let (_, out, _) = world.stats(&[]);
    // The log began at 03:00: the three hours before it are no record. The writer stopped at 12:00, so the 12 hours after are not observed.
    assert!(out.contains("記録の始まり: 2026-11-02 03:00"), "{out}");
    assert!(
        out.contains("記録が無い 3h00m") && out.contains("観測していない 12h00m"),
        "{out}"
    );
    // Waiting is the Claude session's alone; the Codex session's cannot be seen.
    assert!(out.contains("Codex の待ちは観測できない"), "{out}");
    assert!(out.contains("subagent を含まない"), "{out}");
    // The line that is not a line of the log is counted, not lost.
    assert!(out.contains("読めなかった行: 1"), "{out}");
}

#[test]
fn a_day_wholly_before_the_log_is_all_no_record_and_not_idle() {
    let world = World::new();
    let (code, out, _) = world.run(&["stats", "--all", "--since", "2026-11-01", "--until", "2026-11-01"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("記録が無い 1d00h"), "{out}");
    assert!(out.contains("この期間に観測したセッションは無い"), "{out}");
}

#[test]
fn a_period_with_no_session_says_so_in_both_outputs_and_draws_no_table_of_them() {
    let world = World::new();
    // Failing example: the day of the log has sessions, so both outputs have the table and neither says there is none.
    let (out, page) = world.text_and_page("ja", DAY);
    assert!(
        out.contains("claude-aaaa") && !out.contains("観測したセッションは無い"),
        "{out}"
    );
    assert!(
        page.contains("<th>日</th>") && page.contains("class=\"legend\"") && !page.contains("観測したセッションは無い")
    );
    // Passing example: the day before the log began.
    let (out, page) = world.text_and_page("ja", "2026-11-01");
    for output in [&out, &page] {
        assert!(output.contains("この期間に観測したセッションは無い"), "{output}");
        // What was not counted is still said.
        assert!(output.contains("記録が無い 1d00h"), "{output}");
    }
    assert!(!out.contains("busy   idle"), "{out}");
    assert!(
        !page.contains("<th>日</th>") && !page.contains("class=\"legend\""),
        "{page}"
    );
}

#[test]
fn with_no_wait_neither_output_has_the_table_of_waits() {
    // Failing example: the Claude session waited, so both outputs have the table.
    let (out, page) = World::new().text_and_page("ja", DAY);
    assert!(out.contains("始まった時刻"), "{out}");
    assert!(page.contains("<th>始まった時刻</th>"));
    // Passing example: nobody waited. The total is still said.
    let (out, page) = World::without_waits().text_and_page("ja", DAY);
    assert!(!out.contains("始まった時刻"), "{out}");
    assert!(!page.contains("<th>始まった時刻</th>"), "{page}");
    for output in [&out, &page] {
        assert!(output.contains("合計: 0s（0 回）"), "{output}");
        assert!(output.contains("claude-aaaa"), "{output}");
    }
}

#[test]
fn the_highest_percentage_of_a_quota_cycle_is_written_in_the_display_language_in_both_outputs() {
    let world = World::new();
    for (language, cell, other) in [
        ("ja", "10 → 40（40）", "10 → 40 (40)"),
        ("en", "10 → 40 (40)", "10 → 40（40）"),
    ] {
        let (out, page) = world.text_and_page(language, DAY);
        for output in [&out, &page] {
            assert!(output.contains(cell) && !output.contains(other), "{language}: {output}");
        }
    }
}

#[test]
fn only_the_totals_asked_for_are_shown() {
    let world = World::new();
    let (_, out, _) = world.stats(&["--only", "waiting"]);
    assert!(
        out.contains("ユーザ待ち") && !out.contains("Issue ごとの所要") && !out.contains("クォータの推移"),
        "{out}"
    );
}

fn read_page(path: &Path) -> String {
    fs::read_to_string(path).expect("the page is not written")
}

#[test]
fn the_page_is_written_where_asked_and_reads_nothing_from_outside() {
    let world = World::new();
    let page_path = world.scratch.path.join("out.html");
    let (code, out, err) = world.stats(&["--html", &page_path.display().to_string()]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("HTML を書いた"), "{out}");
    let page = read_page(&page_path).to_lowercase();
    for forbidden in [
        "<script", "<link", "@import", "url(", "http://", "https://", "<img", "<iframe", "src=", "href=",
    ] {
        assert!(!page.contains(forbidden), "{forbidden}");
    }
    assert!(page.contains("<svg") && page.contains("<polyline"));
    assert!(page.contains("記録の始まり"));
}

#[test]
fn a_page_that_cannot_be_written_is_refused_with_1_and_the_table_is_still_shown() {
    let world = World::new();
    let missing = world.scratch.path.join("no-such-dir/out.html");
    let (code, out, err) = world.stats(&["--html", &missing.display().to_string()]);
    assert_eq!(code, Some(1));
    assert!(err.contains("書けない"), "{err}");
    assert!(out.contains("Issue ごとの所要"), "{out}");
}

#[test]
fn an_error_in_the_arguments_is_2_and_names_it() {
    let world = World::new();
    for (args, word) in [
        (&["stats", "--wat"][..], "--wat"),
        (&["stats", "--days", "0"], "--days"),
        (&["stats", "--until", "2026-11-01"], "--until"),
        (&["stats", "--only", "tokens"], "tokens"),
        (&["stats", "--since", "yesterday"], "yesterday"),
    ] {
        let (code, _, err) = world.run(args);
        assert_eq!(code, Some(2), "{args:?}");
        assert!(err.contains(word), "{args:?}: {err}");
    }
}

/// A git clone named `name` under the scratch directory (no origin).
fn clone(world: &World, name: &str) -> std::path::PathBuf {
    let dir = world.scratch.path.join(name);
    fs::create_dir_all(&dir).unwrap();
    let done = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .env_clear()
        .envs(crate::common::profile_env())
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .output()
        .expect("git");
    assert!(done.status.success());
    dir
}

#[test]
fn without_all_it_is_about_the_repository_of_the_clone_it_is_typed_in_and_not_the_machine() {
    let world = World::new();
    // The sessions of the log are in repo2, repo3 and (in the Codex session) repo3: the Organizer's clone is `repo`, Worker 2 is `repo2`, and `repo3` is a clone of another repository (its name is not `repo` and a number).
    let organizer = clone(&world, "repo");
    clone(&world, "repo2");
    let other = world.scratch.path.join("repo3");
    fs::create_dir_all(&other).unwrap();
    let state = world.scratch.path.join("state");
    let home = world.scratch.path.join("home");
    let run = |cwd: &Path, args: &[&str]| {
        let done = run_isolated(
            cwd,
            args,
            &[
                ("HOME", home.display().to_string()),
                ("XDG_STATE_HOME", state.display().to_string()),
                ("TZ", "UTC".to_string()),
                ("PATH", std::env::var("PATH").unwrap_or_default()),
            ],
        );
        (done.status.code(), text(&done.stdout), text(&done.stderr))
    };
    // Passing example: from the Organizer's clone, repo2 is in and the sessions of the machine's other clone are not.
    let (code, out, err) = run(&organizer, &["stats", "--since", DAY, "--until", DAY]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("このリポジトリ") && out.contains("claude-aaaa"), "{out}");
    assert!(
        !out.contains("codex-bbbb"),
        "the session of the other repository is in the report\n{out}"
    );
    // The same from the Worker's clone, which names the same repository.
    let (_, from_worker, _) = run(
        &world.scratch.path.join("repo2"),
        &["stats", "--since", DAY, "--until", DAY],
    );
    assert_eq!(out.replace('\r', ""), from_worker.replace('\r', ""));
    // With --all the other one is in.
    let (_, everything, _) = run(&organizer, &["stats", "--all", "--since", DAY, "--until", DAY]);
    assert!(everything.contains("codex-bbbb"), "{everything}");
}

#[test]
fn a_directory_that_is_no_clone_has_no_repository_and_says_to_use_all() {
    let world = World::new();
    // Failing example: the scratch directory is no git clone, so there is no repository to speak of.
    let (code, out, err) = world.run(&["stats"]);
    assert_eq!(code, Some(1));
    assert!(out.is_empty() && err.contains("--all"), "{out}{err}");
}

#[test]
fn a_machine_with_no_log_says_so_and_writes_nothing() {
    let scratch = Scratch::new("stats-empty");
    let state = scratch.path.join("state");
    let done = run_isolated(
        &scratch.path,
        &["stats", "--all"],
        &[
            ("HOME", scratch.path.join("home").display().to_string()),
            ("XDG_STATE_HOME", state.display().to_string()),
        ],
    );
    assert_eq!(done.status.code(), Some(0));
    assert!(text(&done.stdout).contains("まだ無い"), "{}", text(&done.stdout));
    assert!(!state.exists(), "reading made a directory");
}
