//! The decision table of which repository `harness stats` counts a clone for, on a machine where two repositories have clones of the same names (→ docs/decisions/events.md#セッションがどのリポジトリのものかは記録が名前を持つ会話は記録で決めほかは場所で決める).
//! Failing and passing examples are kept in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! Every clone, the state directory and `HOME` are in the case's own directory, so nothing of the machine's is read or written. The lines of the events log have the shape every version has written.

mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{LANG_ENV, LANG_JA, Scratch, bare_path, bin, git, run_isolated, text, write};
use serde_json::{Value, json};

const DAY: &str = "2026-11-02";

/// A session of the events log: its conversation, the output tokens of its one reply, and the minutes it waited.
struct Seen {
    id: &'static str,
    tokens: u32,
    waited: u32,
}

const ONE: Seen = Seen {
    id: "11111111-1111-4111-8111-111111111111",
    tokens: 11,
    waited: 10,
};
const TWO: Seen = Seen {
    id: "22222222-2222-4222-8222-222222222222",
    tokens: 22,
    waited: 20,
};
const REMOVED: Seen = Seen {
    id: "33333333-3333-4333-8333-333333333333",
    tokens: 33,
    waited: 5,
};

fn at(time: &str) -> String {
    format!("{DAY}T{time}:00.000Z")
}

struct World {
    scratch: Scratch,
    events: Vec<String>,
    pid: u32,
}

impl World {
    fn new() -> World {
        let scratch = Scratch::new("stats-repositories");
        for dir in ["home", "tmp", "state"] {
            fs::create_dir_all(scratch.path.join(dir)).unwrap();
        }
        World {
            scratch,
            events: vec![json!({"schema": 1, "event": "watch", "at": at("03:00"), "kind": "started"}).to_string()],
            pid: 10,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.scratch.path.join(name)
    }

    /// The clones `app` and `app2` of `origin` under `place`.
    fn repository(&self, place: &str, origin: &str) -> (PathBuf, PathBuf) {
        let [first, second] = ["app", "app2"].map(|name| {
            let dir = self.path(place).join(name);
            fs::create_dir_all(&dir).unwrap();
            git(&dir, &["init", "-q"]);
            git(&dir, &["remote", "add", "origin", origin]);
            dir
        });
        (first, second)
    }

    fn env(&self) -> Vec<(&'static str, String)> {
        let path = |name: &str| self.path(name).display().to_string();
        vec![
            ("HOME", path("home")),
            ("TMPDIR", path("tmp")),
            ("XDG_STATE_HOME", path("state")),
            ("PATH", bare_path(&self.scratch.path)),
            ("TZ", "UTC".to_string()),
            (
                "CLAUDE_CODE_SESSION_ID",
                "00000000-0000-4000-8000-000000000000".to_string(),
            ),
        ]
    }

    #[track_caller]
    fn run(&self, clone: &Path, line: &str) -> String {
        let args: Vec<&str> = line.split_whitespace().collect();
        let done = run_isolated(clone, &args, &self.env());
        assert_eq!(done.status.code(), Some(0), "{line}: {}", text(&done.stderr));
        text(&done.stdout)
    }

    /// The report of the day typed in `clone`.
    #[track_caller]
    fn stats(&self, clone: &Path, extra: &str) -> String {
        write(
            &self.scratch.path,
            "state/agents-harness/events/2026-11.jsonl",
            &format!("{}\n", self.events.join("\n")),
        );
        self.run(clone, &format!("stats --since {DAY} --until {DAY} {extra}"))
    }

    /// A session of the log in `dir`, busy from 04:00 to 05:00 but for the minutes it waited, with its conversation record.
    fn session(&mut self, dir: &Path, seen: &Seen) {
        self.pid += 1;
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let states = [
            ("04:00".to_string(), None, Some("busy")),
            ("04:30".to_string(), Some("busy"), Some("waiting")),
            (format!("04:{:02}", 30 + seen.waited), Some("waiting"), Some("busy")),
            ("05:00".to_string(), Some("busy"), None),
        ];
        for (time, from, to) in states {
            self.events.push(
                json!({"schema": 1, "event": "session", "at": at(&time), "agent": "claude",
                    "session": format!("claude-{}", seen.id), "pid": self.pid, "clone": name,
                    "cwd": dir.display().to_string(), "role": null, "from": from, "to": to, "cause": "change"})
                .to_string(),
            );
        }
        write(
            &self.scratch.path,
            &format!("home/.claude/projects/-p/{}.jsonl", seen.id),
            &format!(
                "{}\n",
                json!({"type": "assistant", "timestamp": at("04:10"), "message": {"id": "m1", "usage": {
                    "input_tokens": 1, "output_tokens": seen.tokens, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0}}})
            ),
        );
    }

    /// Records Issues in the log of the Organizer's clone `clone`, as (number, clone's name): assigned at 03:30 and accepted at 06:30. Returns the key.
    fn tasks(&self, clone: &Path, issues: &[(&str, &str)]) -> String {
        let before = self.keys();
        self.run(clone, "tasks assign 1 --worker 2 --record-only m-1-aaaaaaaa");
        let key = self.keys().into_iter().find(|key| !before.contains(key)).unwrap();
        let lines: Vec<String> = issues
            .iter()
            .flat_map(|(issue, name)| {
                [("assigned", "03:30"), ("accepted", "06:30")].map(|(event, time)| {
                    json!({"schema": 1, "event": event, "at": at(time), "repo": key, "issue": issue,
                        "clone": name, "worker": 2, "by": {"role": "organizer", "clone": "app", "session": null}})
                    .to_string()
                })
            })
            .collect();
        write(
            &self.scratch.path,
            &format!("state/agents-harness/tasks/{key}/events.jsonl"),
            &format!("{}\n", lines.join("\n")),
        );
        key
    }

    fn keys(&self) -> Vec<String> {
        fs::read_dir(self.path("state/agents-harness/tasks"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().join("events.jsonl").exists())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    }

    /// The Stop hook of the session in `clone`, which saves its conversation: from then on the records name it.
    fn save(&self, clone: &Path, seen: &Seen) {
        let host = self.path(&format!("{}.jsonl", seen.id));
        let line = json!({"type":"user","uuid":seen.id,"timestamp":at("04:00"),"origin":{"kind":"human"},"message":{"role":"user","content":"words of the case"}});
        fs::write(&host, format!("{line}\n")).unwrap();
        let payload = json!({"session_id": seen.id, "cwd": clone.display().to_string(), "transcript_path": host.display().to_string()});
        let mut command = Command::new(bin());
        command
            .args(["hook", "session-stop"])
            .current_dir(clone)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(LANG_ENV, LANG_JA)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (key, value) in self.env() {
            command.env(key, value);
        }
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(Value::to_string(&payload).as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }
}

/// The row of the report that holds `part`, as its cells.
#[track_caller]
fn row<'a>(out: &'a str, part: &str) -> Vec<&'a str> {
    out.lines()
        .find(|line| line.contains(part))
        .unwrap_or_else(|| panic!("no {part:?} in:\n{out}"))
        .split_whitespace()
        .collect()
}

/// The output tokens of the Issue's row.
#[track_caller]
fn tokens<'a>(out: &'a str, issue: &str) -> &'a str {
    let cells = row(out, issue);
    cells[cells.len() - 3]
}

#[track_caller]
fn has(out: &str, seen: &Seen) {
    assert!(out.contains(seen.id), "{} is not in:\n{out}", seen.id);
}

#[track_caller]
fn lacks(out: &str, part: &str) {
    assert!(!out.contains(part), "{part:?} is in:\n{out}");
}

#[test]
fn two_repositories_with_clones_of_the_same_names_are_counted_apart() {
    let mut world = World::new();
    let (one, one2) = world.repository("one", "https://example.invalid/me/first.git");
    let (two, two2) = world.repository("two", "https://example.invalid/me/second.git");
    world.tasks(&one, &[("alpha", "app2")]);
    world.tasks(&two, &[("beta", "app2")]);
    world.session(&one2, &ONE);
    world.session(&two2, &TWO);
    for (clone, issue, other_issue, own, other, waited) in [
        (&one, "#alpha", "#beta", &ONE, &TWO, "10m"),
        (&two, "#beta", "#alpha", &TWO, &ONE, "20m"),
    ] {
        let out = world.stats(clone, "");
        assert_eq!(tokens(&out, issue), own.tokens.to_string(), "{out}");
        lacks(&out, other_issue);
        // Its session is in the days and in the waits, and the other's in neither.
        has(&out, own);
        lacks(&out, other.id);
        assert!(out.contains(&format!("合計: {waited}（1 回）")), "{out}");
        // One repository: its clones are called by their names alone.
        lacks(&out, "/app2");
    }
    // The whole machine has both, each Issue with its own tokens, and the two clones called apart.
    let out = world.stats(&one, "--all");
    for (issue, clone, seen) in [("#alpha", "one/app2", &ONE), ("#beta", "two/app2", &TWO)] {
        assert_eq!(row(&out, issue)[1], clone, "{out}");
        assert_eq!(tokens(&out, issue), seen.tokens.to_string(), "{out}");
        assert!(row(&out, &format!("claude-{}", seen.id)).contains(&clone), "{out}");
    }
    assert!(out.contains("合計: 30m（2 回）"), "{out}");
    let page = world.path("all.html");
    world.stats(&one, &format!("--all --html {}", page.display()));
    let page = fs::read_to_string(page).unwrap();
    for clone in ["one/app2", "two/app2"] {
        assert!(page.contains(&format!("<td>{clone}</td>")), "{clone}\n{page}");
    }
}

#[test]
fn a_worker_clone_that_was_removed_is_still_the_repositorys() {
    let mut world = World::new();
    let (one, _) = world.repository("one", "https://example.invalid/me/first.git");
    world.tasks(&one, &[("gamma", "app3")]);
    world.session(&one.with_file_name("app3"), &REMOVED);
    // Failing example: the same name next to another repository's clones is not this one's.
    world.session(&world.path("two").join("app3"), &TWO);
    let out = world.stats(&one, "");
    assert_eq!(tokens(&out, "#gamma"), "33", "{out}");
    has(&out, &REMOVED);
    lacks(&out, TWO.id);
    // A directory of that name that is now another repository's clone is not this one's; one that is this repository's is, whatever numbers it accepts.
    for (origin, counted) in [("second", false), ("first", true)] {
        let dir = one.with_file_name("app3");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        git(
            &dir,
            &[
                "remote",
                "add",
                "origin",
                &format!("https://example.invalid/me/{origin}.git"),
            ],
        );
        write(&dir, ".config/agent-harness.toml", "[launch]\nmax_workers = 1\n");
        write(&one, ".config/agent-harness.toml", "[launch]\nmax_workers = 1\n");
        let out = world.stats(&one, "");
        assert_eq!(out.contains(REMOVED.id), counted, "{origin}: {out}");
    }
}

#[test]
fn the_sessions_from_before_a_move_that_the_records_name_keep_their_tokens_after_adopt() {
    let mut world = World::new();
    let (one, one2) = world.repository("one", "https://example.invalid/me/first.git");
    let key = world.tasks(&one, &[("alpha", "app2")]);
    world.session(&one2, &ONE);
    // A conversation that no record names is told by its place alone.
    world.session(&one2, &TWO);
    world.save(&one2, &ONE);
    fs::create_dir_all(world.path("moved")).unwrap();
    for name in ["app", "app2"] {
        fs::rename(world.path("one").join(name), world.path("moved").join(name)).unwrap();
    }
    let moved = world.path("moved").join("app");
    // Failing example: before the records follow, neither the Issue nor the session is this repository's.
    let out = world.stats(&moved, "");
    lacks(&out, "#alpha");
    lacks(&out, ONE.id);
    world.run(&moved, &format!("records adopt {key}"));
    let out = world.stats(&moved, "");
    has(&out, &ONE);
    lacks(&out, TWO.id);
    assert_eq!(tokens(&out, "#alpha"), "11", "{out}");
    // Another repository is cloned where this one was: on the whole machine the conversation the records name stays with the moved clone, under one name.
    let (again, again2) = world.repository("one", "https://example.invalid/me/second.git");
    world.tasks(&again, &[("beta", "app2")]);
    world.session(&again2, &REMOVED);
    let out = world.stats(&moved, "--all");
    assert_eq!(row(&out, "#alpha")[1], "moved/app2", "{out}");
    assert!(
        row(&out, &format!("claude-{}", ONE.id)).contains(&"moved/app2"),
        "{out}"
    );
    assert!(
        row(&out, &format!("claude-{}", REMOVED.id)).contains(&"one/app2"),
        "{out}"
    );
}

#[test]
fn at_a_path_another_repository_used_its_conversations_are_out_and_this_ones_are_in() {
    let mut world = World::new();
    let (one, one2) = world.repository("one", "https://example.invalid/me/first.git");
    world.tasks(&one, &[("alpha", "app2")]);
    world.session(&one2, &ONE);
    world.save(&one2, &ONE);
    // Another repository is cloned at the same path.
    fs::remove_dir_all(world.path("one")).unwrap();
    let (again, again2) = world.repository("one", "https://example.invalid/me/second.git");
    // Its records are another's: no Issue, the sentence that says whose, and the named conversation stays out.
    let out = world.stats(&again, "");
    lacks(&out, "#alpha");
    lacks(&out, ONE.id);
    assert!(
        out.contains("harness records set-aside") && out.contains("Issue は出さない"),
        "{out}"
    );
    world.run(&again, "records set-aside");
    world.session(&again2, &TWO);
    world.save(&again2, &TWO);
    // A conversation nothing names, from before the other repository left the path, is not told by its place.
    world.session(&again2, &REMOVED);
    let out = world.stats(&again, "");
    has(&out, &TWO);
    lacks(&out, ONE.id);
    lacks(&out, REMOVED.id);
    lacks(&out, "Issue は出さない");
}
