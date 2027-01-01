//! Decision table for whose the records outside the clones are, and how they follow a repository that was moved (→ docs/decisions/records.md#記録の持ち主は-clone-の-git-ディレクトリの-id-と-claim-で決める).
//! It holds failing and passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! Every clone is made in the case's own directory, with `HOME`, `XDG_STATE_HOME` and `TMPDIR` there, so the user's `~/.local/state/agents-harness` is never read or written.

#[path = "records/cloud.rs"]
mod cloud;
mod common;

use std::fs;
use std::io::Write;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{LANG_ENV, LANG_JA, Scratch, bare_path, bin, git, run_isolated, text};
use serde_json::{Value, json};

const FIRST: &str = "https://example.invalid/me/first.git";
const SECOND: &str = "https://example.invalid/me/second.git";
const SESSION: &str = "11111111-1111-4111-8111-111111111111";

struct World {
    scratch: Scratch,
}

/// What a command said: the exit code, standard output and standard error.
struct Said {
    code: i32,
    out: String,
    err: String,
}

impl Said {
    fn all(&self) -> String {
        format!("{}{}", self.out, self.err)
    }

    #[track_caller]
    fn ok(&self) -> &Said {
        assert_eq!(self.code, 0, "{}", self.all());
        self
    }

    #[track_caller]
    fn refused(&self) -> &Said {
        assert_eq!(self.code, 1, "{}", self.all());
        self
    }

    #[track_caller]
    fn has(&self, part: &str) -> &Said {
        assert!(self.all().contains(part), "no {part:?} in:\n{}", self.all());
        self
    }

    #[track_caller]
    fn lacks(&self, part: &str) -> &Said {
        assert!(!self.all().contains(part), "{part:?} in:\n{}", self.all());
        self
    }
}

impl World {
    fn new() -> World {
        let scratch = Scratch::new("records");
        for dir in ["home", "tmp", "state"] {
            fs::create_dir_all(scratch.path.join(dir)).unwrap();
        }
        World { scratch }
    }

    fn state(&self) -> PathBuf {
        self.scratch.path.join("state").join("agents-harness")
    }

    /// The clones `app` and `app2` of `origin` under `place`.
    fn repository(&self, place: &str, origin: &str) -> (PathBuf, PathBuf) {
        let parent = self.scratch.path.join(place);
        let [first, second] = ["app", "app2"].map(|name| {
            let dir = parent.join(name);
            fs::create_dir_all(&dir).unwrap();
            git(&dir, &["init", "-q"]);
            git(&dir, &["remote", "add", "origin", origin]);
            dir
        });
        (first, second)
    }

    /// Moves both clones of `from` to `to`, and returns where they are now.
    fn moved(&self, from: &str, to: &str) -> (PathBuf, PathBuf) {
        let (from, to) = (self.scratch.path.join(from), self.scratch.path.join(to));
        fs::create_dir_all(&to).unwrap();
        for name in ["app", "app2"] {
            fs::rename(from.join(name), to.join(name)).unwrap();
        }
        (to.join("app"), to.join("app2"))
    }

    fn env(&self) -> Vec<(&'static str, String)> {
        let path = |name: &str| self.scratch.path.join(name).display().to_string();
        vec![
            ("HOME", path("home")),
            ("TMPDIR", path("tmp")),
            ("XDG_STATE_HOME", path("state")),
            ("PATH", bare_path(&self.scratch.path)),
            ("CLAUDE_CODE_SESSION_ID", SESSION.to_string()),
        ]
    }

    fn run(&self, clone: &Path, line: &str) -> Said {
        let args: Vec<&str> = line.split_whitespace().collect();
        let done = run_isolated(clone, &args, &self.env());
        Said {
            code: done.status.code().unwrap_or(-1),
            out: text(&done.stdout),
            err: text(&done.stderr),
        }
    }

    /// Runs the hook `name` in `clone` with `payload` on its standard input, and returns its standard output.
    fn hook(&self, name: &str, clone: &Path, payload: &Value) -> String {
        let mut command = Command::new(bin());
        command
            .args(["hook", name])
            .current_dir(clone)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(LANG_ENV, LANG_JA)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in self.env() {
            command.env(key, value);
        }
        let mut child = command.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
        let done = child.wait_with_output().unwrap();
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        text(&done.stdout)
    }

    /// The context the SessionStart hook gives a session that starts in `clone`.
    fn session_start(&self, clone: &Path) -> String {
        let payload = json!({"session_id": SESSION, "cwd": clone.display().to_string(), "source": "startup"});
        let answer: Value = serde_json::from_str(&self.hook("session-start", clone, &payload)).unwrap_or_default();
        answer["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }

    /// What the SessionStart hook shows the person who starts a session in `clone`.
    fn session_start_shown(&self, clone: &Path) -> String {
        let payload = json!({"session_id": SESSION, "cwd": clone.display().to_string(), "source": "startup"});
        let answer: Value = serde_json::from_str(&self.hook("session-start", clone, &payload)).unwrap_or_default();
        answer["systemMessage"].as_str().unwrap_or_default().to_string()
    }

    /// Runs the Stop hook of a session in `clone` whose host record holds one message of the user.
    fn stop(&self, clone: &Path, session: &str) {
        let host = self.scratch.path.join(format!("{session}.jsonl"));
        let line = json!({"type":"user","uuid":session,"timestamp":"2026-11-10T01:00:00.000Z","origin":{"kind":"human"},"message":{"role":"user","content":"words of the case"}});
        fs::write(&host, format!("{line}\n")).unwrap();
        let payload = json!({"session_id": session, "cwd": clone.display().to_string(), "transcript_path": host.display().to_string()});
        self.hook("session-stop", clone, &payload);
    }

    /// The saved conversations under `key`.
    fn kept(&self, key: &str) -> usize {
        fs::read_dir(self.state().join("recall").join(key))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
            .count()
    }

    /// Every saved conversation on the machine.
    fn saved(&self) -> usize {
        self.names("recall").iter().map(|key| self.kept(key)).sum()
    }

    /// Records the assignment of `issue` to the Worker 2 of the Organizer's clone `clone`.
    fn assign(&self, clone: &Path, issue: u32) -> Said {
        self.run(
            clone,
            &format!("tasks assign {issue} --worker 2 --record-only m-1-aaaaaaaa"),
        )
    }

    /// The names of the directories under `agents-harness/<kind>/`.
    fn names(&self, kind: &str) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(self.state().join(kind))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        found.sort();
        found
    }

    /// The key whose records name the Organizer's clone `clone`.
    fn key_of(&self, clone: &Path) -> String {
        self.names("tasks")
            .into_iter()
            .find(|key| {
                fs::read_to_string(self.state().join("tasks").join(key).join("root"))
                    .is_ok_and(|root| root.trim() == clone.display().to_string())
            })
            .unwrap_or_else(|| panic!("no records name {}", clone.display()))
    }

    /// The name of the set-aside set of the key `key` that has not been adopted.
    fn aside_of(&self, key: &str) -> String {
        self.names("set-aside")
            .into_iter()
            .find(|name| {
                let from = fs::read_to_string(self.state().join("set-aside").join(name).join("from.json"));
                name.starts_with(key) && from.is_ok_and(|from| from.contains("\"adopted\":false"))
            })
            .unwrap_or_else(|| panic!("nothing set aside from {key}"))
    }

    fn log(&self, key: &str) -> String {
        fs::read_to_string(self.state().join("tasks").join(key).join("events.jsonl")).unwrap_or_default()
    }

    /// Adds a schedule log with one approval and one other line under `key`.
    fn schedule(&self, key: &str) {
        let dir = self.state().join("schedule").join(key);
        // The state directory is used only when it is readable by its owner alone.
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).unwrap();
        fs::write(
            dir.join("events.jsonl"),
            "{\"at\":\"2026-11-11T00:00:00.000Z\",\"event\":\"approved\",\"name\":\"a\",\"hash\":\"h\"}\n\
             {\"at\":\"2026-11-11T00:00:01.000Z\",\"event\":\"sent\",\"name\":\"a\"}\n",
        )
        .unwrap();
    }

    fn schedule_log(&self, key: &str) -> String {
        fs::read_to_string(self.state().join("schedule").join(key).join("events.jsonl")).unwrap_or_default()
    }
}

#[test]
fn moved_records_are_adopted_and_another_repository_at_the_former_path_neither_sees_nor_writes_them() {
    let world = World::new();
    // Repository A at P has Issue 7, and moves to Q.
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    let (first_now, _) = world.moved("p", "q");
    // At Q nothing is under A's key, and the records at P are named, to adopt. The list has no Issue of its own.
    world
        .run(&first_now, "tasks list")
        .ok()
        .has(&format!("records adopt {key_p}"))
        .lacks(" 7 ");
    // Repository B, with another origin, has Issue 9 at R and moves to P.
    let (second, _) = world.repository("r", SECOND);
    world.assign(&second, 9).ok();
    let key_r = world.key_of(&second);
    let (second_now, _) = world.moved("r", "p");
    // In B: nothing of A's is shown or written; its own records are named.
    let listed = world.run(&second_now, "tasks list");
    listed
        .ok()
        .has("records set-aside")
        .has(&format!("records adopt {key_r}"))
        .lacks(" 7 ");
    let before = world.log(&key_p);
    world.assign(&second_now, 10).refused().has("records set-aside");
    assert_eq!(world.log(&key_p), before);
    let context = world.session_start(&second_now);
    assert!(
        context.contains("別のリポジトリ") && context.contains("records set-aside"),
        "{context}"
    );
    // Adopting another key is refused while the records under its own are not its own.
    world
        .run(&second_now, &format!("records adopt {key_r}"))
        .refused()
        .has("先に harness records set-aside");
    // `--check` writes nothing; then A's records are set aside, B's adopted, and B shows its own.
    world.run(&second_now, "records set-aside --check").ok().has("--check");
    assert_eq!(world.log(&key_p), before);
    world.run(&second_now, "records set-aside").ok().has("削除はしていない");
    assert_eq!(world.log(&key_p), "");
    let aside = world.aside_of(&key_p);
    world
        .run(&second_now, &format!("records adopt {key_r}"))
        .ok()
        .has("引き継いだ");
    world.run(&second_now, "tasks list").ok().has(" 9 ").lacks(" 7 ");
    // In A at Q: what B set aside is named and adopted. Each repository has its own Issue and only that.
    world
        .run(&first_now, "tasks list")
        .ok()
        .has(&format!("records adopt {aside}"));
    world
        .run(&first_now, &format!("records adopt {aside}"))
        .ok()
        .has("引き継いだ");
    world
        .run(&first_now, "tasks list")
        .ok()
        .has(" 7 ")
        .lacks(" 9 ")
        .lacks("records adopt");
    let (key_q, key_now_b) = (world.key_of(&first_now), world.key_of(&second_now));
    assert!(world.log(&key_q).contains("\"7\"") && !world.log(&key_q).contains("\"9\""));
    assert!(world.log(&key_now_b).contains("\"9\"") && !world.log(&key_now_b).contains("\"7\""));
    // Adopting the same set again is refused: it is no longer offered.
    world.run(&first_now, &format!("records adopt {aside}")).refused();
}

#[test]
fn a_clone_made_again_at_the_path_confirms_its_key_and_another_clone_standing_at_a_key_keeps_it() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    let (other, _) = world.repository("o", FIRST);
    // Failing: the records of a clone that stands where they were kept are not taken.
    world
        .run(&other, &format!("records adopt {key}"))
        .refused()
        .has("別の clone がある");
    world
        .run(&other, "records list")
        .ok()
        .has(&key)
        .has("ここでは引き継げない");
    // The clone at P is made again: the same origin, no id.
    fs::remove_dir_all(&first).unwrap();
    fs::create_dir_all(&first).unwrap();
    git(&first, &["init", "-q"]);
    git(&first, &["remote", "add", "origin", FIRST]);
    world
        .run(&first, "tasks list")
        .ok()
        .has(&format!("records adopt {key}"))
        .lacks(" 7 ");
    world
        .run(&first, &format!("records adopt {key} --check"))
        .ok()
        .has("--check");
    world.run(&first, "tasks list").ok().lacks(" 7 ");
    // Passing: its own key is confirmed, and confirming again changes nothing.
    world
        .run(&first, &format!("records adopt {key}"))
        .ok()
        .has("この clone のものにした");
    world.run(&first, "tasks list").ok().has(" 7 ");
    world.run(&first, &format!("records adopt {key}")).ok().has("すでに");
}

#[test]
fn a_clone_made_again_elsewhere_adopts_without_the_approvals_and_says_what_the_merge_hides() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    world.schedule(&key_p);
    fs::remove_dir_all(world.scratch.path.join("p")).unwrap();
    // A new clone of the same origin elsewhere: a possible match, never a certain one.
    let (again, worker) = world.repository("q", FIRST);
    world.assign(&again, 9).ok();
    let key_q = world.key_of(&again);
    world.run(&again, "records list").ok().has("origin が同じ");
    fs::remove_dir_all(&worker).unwrap();
    let planned = world.run(&again, &format!("records adopt {key_p} --check"));
    planned
        .ok()
        .has("承認は引き継がない")
        .has("Issue 7")
        .has("一覧に出ない")
        .has("--check");
    assert!(!world.log(&key_q).contains("\"7\""));
    world
        .run(&again, &format!("records adopt {key_p}"))
        .ok()
        .has("一覧に出ない");
    assert!(world.log(&key_q).contains("\"7\"") && world.log(&key_q).contains("\"9\""));
    assert_eq!(world.log(&key_p), "");
    // The line that is not an approval moved; the approval did not.
    assert!(world.schedule_log(&key_q).contains("\"sent\""));
    assert!(!world.schedule_log(&key_q).contains("approved"));
}

#[test]
fn a_moved_clone_takes_the_approvals_along_and_is_told_of_a_task_whose_clone_is_not_there() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    world.schedule(&key_p);
    // Only the Organizer's clone moves.
    let first_now = world.scratch.path.join("q").join("app");
    fs::create_dir_all(world.scratch.path.join("q")).unwrap();
    fs::rename(&first, &first_now).unwrap();
    let adopted = world.run(&first_now, &format!("records adopt {key_p}"));
    adopted.ok().has("予定の承認も引き継ぐ").has("Issue 7").has("隣に無い");
    let key_q = world.key_of(&first_now);
    assert!(world.schedule_log(&key_q).contains("approved"));
}

#[test]
fn records_without_a_claim_are_claimed_once_and_forms_that_write_nothing_claim_nothing() {
    let world = World::new();
    let (first, worker) = world.repository("p", FIRST);
    let made = |world: &World| world.state().join("repos").exists() || first.join(".git/agents-harness").exists();
    // Failing: help, `--check`, the records list and a Worker's clone claim nothing.
    for (clone, line) in [
        (&first, "tasks -h"),
        (&first, "tasks assign 7 --worker 2 --check --record-only m-1-aaaaaaaa"),
        (&first, "records list"),
        (&first, "records set-aside --check"),
        (&first, "tasks list"),
        (&worker, "tasks brief"),
    ] {
        world.run(clone, line);
        assert!(!made(&world), "{line}");
    }
    // Records that an earlier version wrote: under the key, with no claim.
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    fs::remove_dir_all(world.state().join("repos")).unwrap();
    fs::remove_dir_all(first.join(".git/agents-harness")).unwrap();
    for (clone, line) in [(&first, "records list"), (&worker, "tasks brief")] {
        world.run(clone, line).ok();
        assert!(!made(&world), "{line}");
    }
    // Passing: a command in the Organizer's clone claims them and says so once.
    world
        .run(&first, "tasks list")
        .ok()
        .has(&key)
        .has("records set-aside")
        .has(" 7 ");
    assert!(made(&world));
    world
        .run(&first, "tasks list")
        .ok()
        .lacks("records set-aside")
        .has(" 7 ");
}

// One row for each command that takes the records. Each runs first on records that have no claim, succeeding or refused, and a command after it says nothing more (→ docs/decisions/records.md#claim-するのは-organizer-の-clone-のコマンドと-sessionstart-だけ).
#[test]
fn every_command_that_claims_older_records_says_the_line_once() {
    for (line, code) in [
        ("tasks list", 0),
        ("tasks list --json", 0),
        ("tasks withdraw 7", 0),
        // Refused after the claim: the clone already has a task, the task is not reported, and a report is a Worker's.
        ("tasks assign 8 --worker 2 --record-only m-1-bbbbbbbb", 1),
        ("tasks accept 7", 1),
        ("tasks reject 7 --reason no --record-only m-1-bbbbbbbb", 1),
        ("tasks report 7 --summary done", 1),
        ("recall list --json", 0),
        ("recall search words --json", 0),
        ("recall show claude-none", 1),
        ("recall sweep", 0),
        ("recall import", 0),
        ("schedule list --json", 0),
        ("schedule approve", 0),
    ] {
        let world = World::new();
        let (first, _) = world.repository("p", FIRST);
        // Records that an earlier version wrote: under the key, with no claim.
        world.assign(&first, 7).ok();
        fs::remove_dir_all(world.state().join("repos")).unwrap();
        fs::remove_dir_all(first.join(".git/agents-harness")).unwrap();
        let said = world.run(&first, line);
        assert_eq!(said.code, code, "{line}:\n{}", said.all());
        assert_eq!(
            said.err.matches("records set-aside").count(),
            1,
            "{line}:\n{}",
            said.all()
        );
        assert!(!said.out.contains("records set-aside"), "{line}:\n{}", said.out);
        // It comes before the reason the command itself gives for stopping.
        if let Some(reason) = said.err.find(&format!("{}: ", line.split(' ').next().unwrap())) {
            assert!(
                said.err.find("records set-aside").unwrap() < reason,
                "{line}:\n{}",
                said.err
            );
        }
        if line.ends_with("--json") {
            assert!(
                serde_json::from_str::<Value>(&said.out).is_ok(),
                "{line}:\n{}",
                said.out
            );
        }
        world.run(&first, "tasks list").ok().lacks("records set-aside");
    }
}

// `adopt` of another set claims the records already under the clone's key too, without going through `access`.
#[test]
fn adopting_another_set_says_that_the_unclaimed_records_under_the_own_key_are_claimed() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    let (other, other_worker) = world.repository("q", SECOND);
    world.assign(&first, 7).ok();
    world.assign(&other, 8).ok();
    let (key, other_key) = (world.key_of(&first), world.key_of(&other));
    // As an earlier version left them: no claim of either, and the other clone is gone.
    fs::remove_dir_all(world.state().join("repos")).unwrap();
    fs::remove_dir_all(first.join(".git/agents-harness")).unwrap();
    fs::remove_dir_all(&other).unwrap();
    fs::remove_dir_all(&other_worker).unwrap();

    // `--check` says what would happen, before what it says of the other set, and writes nothing.
    let checked = world.run(&first, &format!("records adopt {other_key} --check"));
    checked.ok().has(&key);
    assert_eq!(checked.out.matches("records set-aside").count(), 1, "{}", checked.all());
    assert!(
        checked.out.find("records set-aside").unwrap() < checked.out.find(&other_key).unwrap(),
        "{}",
        checked.out
    );
    assert!(!world.state().join("repos").exists() && !first.join(".git/agents-harness").exists());

    // The adoption claims them and says so once, with the counts of before the merge.
    let adopted = world.run(&first, &format!("records adopt {other_key}"));
    adopted.ok();
    assert_eq!(adopted.err.matches("records set-aside").count(), 1, "{}", adopted.all());
    assert!(adopted.err.contains("tasks 1 行"), "{}", adopted.err);
    assert!(!adopted.out.contains("records set-aside"), "{}", adopted.out);
    world.run(&first, "tasks list").ok().lacks("records set-aside");

    // Passing: where the records under the key have their claim already, `adopt` says nothing of them.
    let (third, third_worker) = world.repository("r", SECOND);
    world.assign(&third, 9).ok();
    let third_key = world.key_of(&third);
    fs::remove_dir_all(&third).unwrap();
    fs::remove_dir_all(&third_worker).unwrap();
    for line in [
        format!("records adopt {third_key} --check"),
        format!("records adopt {third_key}"),
    ] {
        world.run(&first, &line).ok().lacks("records set-aside");
    }
}

#[test]
fn a_worker_is_told_to_tell_the_organizer_and_runs_no_records_command() {
    let world = World::new();
    let (first, worker) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    world.run(&worker, "tasks brief").ok().has("Issue 7");
    world
        .run(&worker, "records list")
        .refused()
        .has("Organizer の clone で実行する");
    // Another repository takes the path.
    fs::remove_dir_all(world.scratch.path.join("p")).unwrap();
    let (first, worker) = world.repository("p", SECOND);
    world
        .run(&worker, "tasks brief")
        .ok()
        .has("records set-aside")
        .has("Organizer")
        .lacks("Issue 7");
    world.run(&first, "schedule list").ok().has("records set-aside");
    world
        .run(&first, "records adopt nothing-here")
        .refused()
        .has("先に harness records set-aside");
    world.run(&first, "records set-aside").ok();
    world.run(&first, "records set-aside").ok().has("退避する記録は無い");
    world
        .run(&first, "records adopt nothing-here")
        .refused()
        .has("という名前の記録は無い");
    world
        .run(&first, &format!("records adopt {key}"))
        .ok()
        .has("記録は無い");
}

#[test]
fn a_conversation_is_not_added_to_the_records_of_another_repository() {
    let world = World::new();
    // Passing: with the clone's own records, the Stop hook keeps the conversation.
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    world.stop(&first, "aaaa-1111");
    assert_eq!(world.kept(&key), 1);
    // Failing: another repository at the path adds nothing, sweeps nothing and finds nothing; the failure is on record.
    fs::remove_dir_all(world.scratch.path.join("p")).unwrap();
    let (second, _) = world.repository("p", SECOND);
    world.stop(&second, "bbbb-2222");
    assert_eq!(world.kept(&key), 1);
    let errors = fs::read_to_string(world.state().join("recall").join("errors.jsonl")).unwrap();
    assert!(
        errors.contains("claude-bbbb-2222") && errors.contains("別のリポジトリ"),
        "{errors}"
    );
    world
        .run(&second, "recall search words")
        .ok()
        .has("records set-aside")
        .lacks("words of the case");
    world.run(&second, "recall sweep").refused();
    // Once A's records are out of the way, the conversation of B is kept.
    world.run(&second, "records set-aside").ok();
    world.stop(&second, "bbbb-2222");
    assert_eq!(world.kept(&key), 1);
    world.run(&second, "recall search words").ok().has("words of the case");
}

#[test]
fn recall_import_leaves_the_conversations_of_the_repository_that_used_the_path_before() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    world.stop(&first, "aaaa-1111");
    fs::remove_dir_all(world.scratch.path.join("p")).unwrap();
    let (second, _) = world.repository("p", SECOND);
    world.run(&second, "records set-aside").ok();
    // The host keeps both sessions under the path the two repositories shared.
    let projects = world.scratch.path.join("home/.claude/projects/-shared");
    fs::create_dir_all(&projects).unwrap();
    for session in ["aaaa-1111", "bbbb-2222"] {
        let line = json!({"type":"user","uuid":session,"timestamp":"2026-11-10T01:00:00.000Z","cwd":second.display().to_string(),"origin":{"kind":"human"},"message":{"role":"user","content":"words of the case"}});
        fs::write(projects.join(format!("{session}.jsonl")), format!("{line}\n")).unwrap();
    }
    // Failing: the session the former repository's records name is left. Passing: the other one is taken, and the report says that unnamed ones cannot be told apart.
    let done = world.run(&second, "recall import --agent claude --json");
    done.ok().has("\"otherRepository\":1").has("\"new\":1");
    world
        .run(&second, "recall import --agent claude")
        .ok()
        .has("区別できない");
    world.run(&second, "recall list").ok().has("bbbb").lacks("aaaa");
}

#[test]
fn records_under_a_name_that_is_no_key_are_listed_and_adopted() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    // Someone renamed the directory by hand: no hash at its end. The claim of the key is gone with it.
    let tasks = world.state().join("tasks");
    fs::rename(tasks.join(&key), tasks.join("app.old")).unwrap();
    fs::remove_dir_all(world.state().join("repos")).unwrap();
    world
        .run(&first, "records list")
        .ok()
        .has("app.old")
        .has("key の形でない");
    world.run(&first, "records adopt app.old").ok().has("引き継いだ");
    world.run(&first, "tasks list").ok().has(" 7 ");
    assert!(world.log(&key).contains("\"7\""));
}

/// Clones of one repository with Issue 7 at P, then moved to Q.
fn moved_clones(world: &World) -> (PathBuf, PathBuf, String) {
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    let (first, worker) = world.moved("p", "q");
    (first, worker, key_p)
}

#[test]
fn after_a_move_a_workers_stop_before_the_claim_does_not_turn_the_clones_records_into_anothers() {
    // The two orders: a Worker's session ends a turn before anything ran in the Organizer's clone, and after a command ran there.
    for organizer_first in [false, true] {
        let world = World::new();
        let (first, worker, key_p) = moved_clones(&world);
        if organizer_first {
            world.run(&first, "tasks list").ok();
        }
        world.stop(&worker, "bbbb-2222");
        // Where no claim had been made, nothing was kept; and nothing of the clone's became another's.
        assert_eq!(world.saved(), usize::from(organizer_first));
        world.run(&first, "tasks list").ok().lacks("records set-aside");
        world.assign(&first, 8).ok();
        // A later Stop keeps the conversation from its beginning.
        world.stop(&worker, "bbbb-2222");
        world.run(&first, "recall search words").ok().has("words of the case");
        world
            .run(&first, &format!("records adopt {key_p}"))
            .ok()
            .has("一致: この clone のもの")
            .has("Issue 7");
        world.run(&first, "tasks list").ok().has(" 8 ");
    }
}

#[test]
fn records_of_another_repository_left_without_a_claim_are_not_taken_by_a_clone_that_moves_there() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let (second, _) = world.repository("r", SECOND);
    world.assign(&second, 9).ok();
    let key_r = world.key_of(&second);
    let key_p = world.key_of(&first);
    // As a released version leaves them: no claim under the key A leaves behind.
    fs::remove_dir_all(world.scratch.path.join("p")).unwrap();
    fs::remove_file(world.state().join("repos").join(format!("{key_p}.json"))).unwrap();
    let (second, worker) = world.moved("r", "p");
    world
        .run(&second, "tasks list")
        .ok()
        .has("records set-aside")
        .has(&format!("records adopt {key_p}"))
        .lacks(" 7 ");
    // Taking them as this clone's says that nothing shows they are.
    world
        .run(&second, &format!("records adopt {key_p} --check"))
        .ok()
        .has("注意");
    // The Worker's clone is told that the commands are not its to run, for the records at the former place too.
    world
        .run(&worker, "tasks brief")
        .ok()
        .has(&key_r)
        .has("tells the Organizer")
        .lacks("Issue 7");
}

#[test]
fn the_line_of_the_first_claim_is_shown_to_the_person_once() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    // A new repository has nothing to say, at its first session or at the next one after a conversation was kept.
    assert!(!world.session_start_shown(&first).contains("records set-aside"));
    world.stop(&first, "aaaa-1111");
    assert!(!world.session_start_shown(&first).contains("records set-aside"));
    // Records that an earlier version wrote: under the key, with no claim.
    fs::remove_dir_all(world.state().join("repos")).unwrap();
    fs::remove_dir_all(first.join(".git/agents-harness")).unwrap();
    // One run tells both the agent and the person.
    let payload = json!({"session_id": SESSION, "cwd": first.display().to_string(), "source": "startup"});
    let answer: Value = serde_json::from_str(&world.hook("session-start", &first, &payload)).unwrap();
    for said in [
        &answer["hookSpecificOutput"]["additionalContext"],
        &answer["systemMessage"],
    ] {
        assert!(said.as_str().unwrap().contains("records set-aside"), "{answer}");
    }
    assert!(!world.session_start_shown(&first).contains("records set-aside"));
}

#[test]
fn a_wrong_adoption_is_taken_back_and_both_repositories_end_with_their_own() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    world.stop(&first, "aaaa-1111");
    let key_p = world.key_of(&first);
    world.schedule(&key_p);
    let (first, _) = world.moved("p", "q");
    let (second, _) = world.repository("r", SECOND);
    world.assign(&second, 9).ok();
    world.stop(&second, "bbbb-2222");
    let key_r = world.key_of(&second);
    // Nothing says that A's records are B's, and both forms say so.
    world
        .run(&second, &format!("records adopt {key_p} --check"))
        .ok()
        .has("一致するものは無い")
        .has("根拠は無い");
    let adopted = world.run(&second, &format!("records adopt {key_p}"));
    adopted.ok().has("根拠は無い");
    let back = adopted
        .out
        .split("records adopt ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap()
        .to_string();
    assert!(back.starts_with(&format!("{key_r}-before-adopt-")), "{back}");
    assert_eq!(world.kept(&key_r), 2);
    // What B writes afterwards stays.
    world.run(&second, "tasks withdraw 9").ok();
    let log = world.log(&key_r);
    // Failing: without the set it came from, nothing says which lines it brought, so nothing is taken back and nothing written.
    let aside = world.state().join("set-aside");
    let source = world
        .names("set-aside")
        .into_iter()
        .find(|name| name.starts_with(&format!("{key_p}-")) && !name.contains("-before-"))
        .unwrap();
    fs::rename(aside.join(&source), aside.join("elsewhere")).unwrap();
    for form in [format!("records adopt {back} --check"), format!("records adopt {back}")] {
        world.run(&second, &form).refused().has("取り消せない");
    }
    assert_eq!(world.log(&key_r), log);
    fs::rename(aside.join("elsewhere"), aside.join(&source)).unwrap();
    world
        .run(&second, &format!("records adopt {back} --check"))
        .ok()
        .has("--check");
    assert_eq!(world.log(&key_r), log);
    world
        .run(&second, &format!("records adopt {back}"))
        .ok()
        .has("取り消した");
    assert!(world.log(&key_r).contains("\"9\"") && !world.log(&key_r).contains("\"7\""));
    assert!(world.log(&key_r).contains("withdrawn"));
    assert_eq!(world.schedule_log(&key_r), "");
    assert_eq!(world.kept(&key_r), 1);
    world.run(&second, "recall list").ok().has("bbbb").lacks("aaaa");
    // It is taken back once.
    world.run(&second, &format!("records adopt {back}")).refused();
    // A adopts what was given back.
    let aside = world.aside_of(&key_p);
    world.run(&first, &format!("records adopt {aside}")).ok();
    world.run(&first, "tasks list").ok().has(" 7 ").lacks(" 9 ");
    world.run(&first, "recall list").ok().has("aaaa").lacks("bbbb");
}
