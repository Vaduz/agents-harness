//! The decision table of `harness workers open`: a Worker clone whose pane is gone is opened again on its previous conversation or on a new one.
//! Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! Like `tests/workers.rs`, a throwaway tmux server (a separate socket via `-S`) runs in a temporary directory with an Organizer clone, an origin and a mock `claude`; the user's tmux servers are never
//! touched, and the table says so and passes when tmux or tmuxp is absent. The dead sessions are files written under the scratch `HOME` (`.claude/projects/<slug>/<id>.jsonl`, which is what the real CLI leaves behind
//! when its pane is closed from tmux, and `.claude/sessions/<pid>.json` with a pid no process has, which it leaves only when the process is killed outright).

mod common;

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::scene::{self, SceneCore};
use common::watchdog::{Mocks, watch};
use common::{EVENT_LIMIT, Scratch, bin, text, write};

const MOCK: &str = r#"#!/bin/bash
if [ -n "$MOCK_ASK" ]; then
  while true; do
    if [ -f "$MOCK_DIR/cmd" ]; then
      c=$(cat "$MOCK_DIR/cmd"); rm -f "$MOCK_DIR/cmd"
      sh -c "$c" > "$MOCK_DIR/out" 2>&1; echo $? > "$MOCK_DIR/rc.tmp"; mv "$MOCK_DIR/rc.tmp" "$MOCK_DIR/rc"
    fi
    sleep 0.1
  done
fi
echo "Claude Code v2.1.317"
exec -a claude sleep 100000
"#;

const LAYOUT: &str = "session_name: ${AGENT_REPO_NAME}
start_directory: ${AGENT_REPO_ROOT}

windows:
  - window_name: organizer
    panes:
      - shell_command: AGENT_ROLE=organizer MOCK_ASK=1 MOCK_DIR=$MOCK_DIR claude ${AGENT_ORGANIZER_FLAGS}
  - window_name: watch
    panes:
      - shell_command: sleep 100000
";

const SETTINGS: &str =
    "[launch]\norganizer_flags = \"--model o\"\nworker_flags = \"--model w\"\nmin_workers = 1\nmax_workers = 4\n";

const OLD: &str = "11111111-1111-4111-8111-111111111111";
const NEW: &str = "22222222-2222-4222-8222-222222222222";
const BARE: &str = "33333333-3333-4333-8333-333333333333";
const LIVE: &str = "55555555-5555-4555-8555-555555555555";
const OTHER: &str = "44444444-4444-4444-8444-444444444444";

struct Scene {
    /// The scratch directory, the PATH, the watchdog's lifeline, and the reads of the server. Reached through `Deref`.
    core: SceneCore,
    org: PathBuf,
}

impl Deref for Scene {
    type Target = SceneCore;
    fn deref(&self) -> &SceneCore {
        &self.core
    }
}

impl Scene {
    fn with_settings(label: &str, settings: &str) -> Option<Scene> {
        if !scene::have_tools(&["tmux", "tmuxp"]) {
            eprintln!("no tmux or tmuxp, so the real run of workers open ({label}) is not run");
            return None;
        }
        let scratch = Scratch::new(label);
        let lifeline = Some(watch(&scratch.path.join("sock"), &scratch.path, Mocks::InPanes));
        let base = scratch.path.clone();
        common::write_exec(&base.join("bin/claude"), MOCK);
        let (_, org) = scene::origin_and_clone(&base);
        write(
            &org,
            ".agents/harness/prompts/organizer.md",
            "organizer の役割プロンプト\n",
        );
        write(&org, ".agents/harness/prompts/worker.md", "worker の役割プロンプト\n");
        write(&org, ".config/tmuxp.yaml", LAYOUT);
        write(&org, ".config/agent-harness.toml", settings);
        write(&org, ".gitignore", ".env\n");
        scene::publish(&org);
        let path = scene::path_with_mocks(&base);
        Some(Scene {
            core: SceneCore::new(scratch, path, lifeline, &[]),
            org,
        })
    }

    fn tmux(&self, args: &[&str]) -> String {
        self.core.tmux(args).1
    }

    fn start(&self) -> (i32, String) {
        let done = self
            .command(&bin(), &self.org)
            .args(["start", "-S"])
            .arg(self.sock())
            .arg("-d")
            .output()
            .expect("start");
        (
            done.status.code().unwrap_or(-1),
            format!("{}{}", text(&done.stdout), text(&done.stderr)),
        )
    }

    /// Runs `command` in the Organizer's mock and returns the exit code and the output.
    fn ask(&self, command: &str) -> (i32, String) {
        ask_in(&self.scratch.path, command)
    }

    fn harness(&self, args: &str) -> (i32, String) {
        self.ask(&format!("{} workers {args}", bin().display()))
    }

    fn numbers(&self) -> Vec<String> {
        text(
            self.tmux(&["list-panes", "-a", "-F", "#{@agents-harness-worker}"])
                .as_bytes(),
        )
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
    }

    /// Writes the record of a live session in the clone `clone`: the pid and start time of the mock below `pane`, with the cwd the test names.
    fn live_record(&self, pane: &str, clone: &Path) -> PathBuf {
        let pid = self.agent_pid(pane);
        let ticks = scene::proc_start_ticks(&pid);
        let body = format!(
            "{{\"pid\":{pid},\"sessionId\":\"{LIVE}\",\"cwd\":\"{}\",\"startedAt\":1,\"procStart\":\"{ticks}\",\"version\":\"2.1.0\",\"kind\":\"interactive\",\"entrypoint\":\"cli\",\"name\":\"live\",\"updatedAt\":1,\"status\":\"idle\",\"statusUpdatedAt\":1}}",
            clone.display()
        );
        let rel = format!(".claude/sessions/{pid}.json");
        write(&self.scratch.path, &rel, &body);
        self.scratch.path.join(rel)
    }

    fn pane_of(&self, number: u32) -> String {
        let panes = self.tmux(&["list-panes", "-a", "-F", "#{pane_id} #{@agents-harness-worker}"]);
        panes
            .lines()
            .find_map(|line| line.strip_suffix(&format!(" {number}")))
            .expect("the pane")
            .to_string()
    }

    /// The directory name Claude Code gives a cwd under `~/.claude/projects/`.
    fn slug(path: &Path) -> String {
        path.display()
            .to_string()
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
            .collect()
    }

    /// The transcript of a conversation of the clone `clone`, last written `age` seconds ago (older is a larger number). Closing a pane from tmux leaves exactly this behind: Claude Code removes its session record when it
    /// is hung up.
    fn transcript(&self, clone: &Path, id: &str, age: u64) {
        let rel = format!(".claude/projects/{}/{id}.jsonl", Scene::slug(clone));
        write(&self.scratch.path, &rel, "{\"type\":\"user\"}\n");
        let file = fs::File::options()
            .write(true)
            .open(self.scratch.path.join(rel))
            .unwrap();
        file.set_modified(std::time::SystemTime::now() - Duration::from_secs(age))
            .unwrap();
    }

    /// The record that is left when the process is killed outright, for a pid no process has.
    fn left_record(&self, pid: u32, id: &str, clone: &Path) {
        let body = format!(
            "{{\"pid\":{pid},\"sessionId\":\"{id}\",\"cwd\":\"{}\",\"startedAt\":1,\"procStart\":\"1\",\"version\":\"2.1.0\",\"kind\":\"interactive\",\"entrypoint\":\"cli\",\"name\":\"left-{pid}\",\"updatedAt\":1,\"status\":\"busy\",\"statusUpdatedAt\":1}}",
            clone.display()
        );
        write(&self.scratch.path, &format!(".claude/sessions/{pid}.json"), &body);
    }

    /// A scene in which Worker 2's clone exists and has no pane: `start` opened it, a second Worker was added so that one is left, and the pane of Worker 2 was closed from tmux.
    fn gone(label: &str) -> Option<(Scene, PathBuf)> {
        Scene::gone_with(label, SETTINGS)
    }

    fn gone_with(label: &str, settings: &str) -> Option<(Scene, PathBuf)> {
        let scene = Scene::with_settings(label, settings)?;
        let (code, out) = scene.start();
        assert_eq!(code, 0, "{out}");
        let (code, out) = scene.harness("add");
        assert_eq!(code, 0, "{out}");
        assert_eq!(scene.numbers().len(), 2, "{out}");
        let clone = scene.scratch.path.join("wk2");
        // The pane is closed the way the accident closed it: from tmux, so the clone and its files stay.
        let panes = scene.tmux(&["list-panes", "-a", "-F", "#{pane_id} #{@agents-harness-worker}"]);
        let pane = panes
            .lines()
            .find_map(|line| line.strip_suffix(" 2"))
            .expect("the pane of Worker 2")
            .to_string();
        scene.tmux(&["kill-pane", "-t", &pane]);
        assert!(clone.is_dir(), "{out}");
        assert_eq!(scene.numbers(), ["3"], "{out}");
        Some((scene, clone))
    }
}

/// The screen of `pane` joined across wrapped rows, waited for until it has `needle` (`EVENT_LIMIT` at most).
fn loop_screen(scene: &Scene, pane: &str, needle: &str) -> String {
    let deadline = Instant::now() + EVENT_LIMIT;
    loop {
        let screen = scene.tmux(&["capture-pane", "-p", "-J", "-S", "-", "-t", pane]);
        if screen.contains(needle) || Instant::now() >= deadline {
            return screen;
        }
        sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_clone_with_no_pane_is_opened_on_its_previous_conversation_or_on_a_new_one() {
    let Some((scene, clone)) = Scene::gone("workers-open") else {
        return;
    };
    // Three conversations of the clone, none with a session record (what the accident leaves), and one of another clone, which is newer than all: the newest of this clone's own is chosen.
    scene.transcript(&clone, OLD, 300);
    scene.transcript(&clone, NEW, 100);
    scene.transcript(&clone, BARE, 200);
    scene.transcript(&scene.scratch.path.join("wk3"), OTHER, 1);
    let (code, out) = scene.harness("open --worker 2 --resume --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("前の会話 {NEW} を続ける")), "{out}");
    assert!(out.contains(&format!("--resume {NEW}")), "{out}");
    assert!(out.contains(OLD) && out.contains(BARE), "{out}");
    assert!(!out.contains(OTHER), "{out}");
    assert_eq!(scene.numbers(), ["3"], "no pane is added because of --check: {out}");
    // A new conversation: no --resume in the line, and the candidates are not read.
    let (code, out) = scene.harness("open --worker 2 --new --check");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("新しい会話で開く") && !out.contains("--resume") && !out.contains(OLD),
        "{out}"
    );
    // A record left by a kill (an older conversation's, with a name) adds its name to that conversation, and one that a live session runs is left out.
    // Failing: neither of the two, and both.
    for args in ["open --worker 2", "open --worker 2 --resume --new"] {
        let (code, out) = scene.harness(args);
        assert_eq!(code, 2, "{args}: {out}");
    }
    // Opening it: the pane exists, is numbered and its line continues the conversation.
    let (code, out) = scene.harness("open --worker 2 --resume");
    assert_eq!(code, 0, "{out}");
    assert_eq!(scene.numbers().len(), 2, "{out}");
    assert!(scene.numbers().contains(&"2".to_string()), "{out}");
    let panes = scene.tmux(&["list-panes", "-a", "-F", "#{pane_id} #{@agents-harness-worker}"]);
    let pane = panes
        .lines()
        .find_map(|line| line.strip_suffix(" 2"))
        .expect("pane 2")
        .to_string();
    let typed = loop_screen(&scene, &pane, &format!("--resume {NEW}"));
    assert!(typed.contains(&format!("--resume {NEW}")), "{typed}");
    // Failing: the number is held now.
    let (code, out) = scene.harness("open --worker 2 --resume");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("にある。open はペインの無い clone だけを開く"), "{out}");
}

#[test]
fn an_id_given_needs_the_shape_and_a_transcript_of_this_clone() {
    let Some((scene, clone)) = Scene::gone("workers-open-id") else {
        return;
    };
    scene.transcript(&clone, OLD, 10);
    // The transcript of another clone's conversation only.
    scene.transcript(&scene.scratch.path.join("wk3"), OTHER, 10);
    // A record left by a kill names the conversation OLD.
    scene.left_record(900_001, OLD, &clone);
    // Passing: an id that is no candidate (its transcript is older than the others') is still taken when it is in this clone's directory.
    scene.transcript(&clone, NEW, 5);
    let (code, out) = scene.harness(&format!("open --worker 2 --resume {OLD} --check"));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!("--resume {OLD}")) && out.contains("名前 left-900001"),
        "{out}"
    );
    // Failing: another clone's conversation, one with no transcript at all, a word that is not an id, and a clone that does not exist.
    for (args, reason) in [
        (
            format!("open --worker 2 --resume {OTHER} --check"),
            "project のディレクトリの下に無い",
        ),
        (
            format!("open --worker 2 --resume {BARE} --check"),
            "project のディレクトリの下に無い",
        ),
        (format!("open --worker 9 --resume {OLD} --check"), "が無い"),
        ("open --worker 9 --new --check".to_string(), "が無い"),
    ] {
        let (code, out) = scene.harness(&args);
        assert_eq!(code, 1, "{args}: {out}");
        assert!(out.contains(reason), "{args}: {out}");
    }
    // Failing: arguments that are wrong by themselves end with 2. Quoted, so that the harness receives the metacharacters as one argument and not the shell.
    let (code, out) = scene.harness("open --worker 2 --resume 'x;rm' --check");
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("形式ではない"), "{out}");
}

#[test]
fn with_no_transcript_of_the_clone_resume_stops_and_says_where_it_looked() {
    let Some((scene, _clone)) = Scene::gone("workers-open-none") else {
        return;
    };
    let (code, out) = scene.harness("open --worker 2 --resume --check");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("<id>.jsonl") && out.contains("--new"), "{out}");
    // Passing: a new conversation needs no record.
    let (code, out) = scene.harness("open --worker 2 --new");
    assert_eq!(code, 0, "{out}");
    assert!(scene.numbers().contains(&"2".to_string()), "{out}");
}

#[test]
fn a_live_session_in_the_clone_stops_both_modes_and_nothing_else_does() {
    let Some((scene, clone)) = Scene::gone("workers-open-live") else {
        return;
    };
    scene.transcript(&clone, OLD, 10);
    // Passing: with no live session in the clone, both modes pass.
    for mode in ["--resume", "--new"] {
        let (code, out) = scene.harness(&format!("open --worker 2 {mode} --check"));
        assert_eq!(code, 0, "{mode}: {out}");
    }
    // Failing: a live session whose cwd is the clone (the mock of Worker 3 stands in, with the record naming the clone).
    let record = scene.live_record(&scene.pane_of(3), &clone);
    for mode in ["--resume", "--new"] {
        let (code, out) = scene.harness(&format!("open --worker 2 {mode} --check"));
        assert_eq!(code, 1, "{mode}: {out}");
        assert!(out.contains("生きているセッション"), "{mode}: {out}");
    }
    assert_eq!(scene.numbers(), ["3"]);
    // The stop is the session's, not the file's: once the record is gone it passes again.
    fs::remove_file(record).unwrap();
    let (code, out) = scene.harness("open --worker 2 --new --check");
    assert_eq!(code, 0, "{out}");
}

#[test]
fn the_pane_limit_of_the_settings_stops_opening_and_a_count_under_it_does_not() {
    let settings =
        "[launch]\norganizer_flags = \"--model o\"\nworker_flags = \"--model w\"\nmin_workers = 1\nmax_workers = 2\n";
    let Some((scene, clone)) = Scene::gone_with("workers-open-limit", settings) else {
        return;
    };
    scene.transcript(&clone, OLD, 10);
    // Another clone with no pane, a copy of the first.
    let fourth = scene.scratch.path.join("wk4");
    let done = Command::new("cp")
        .arg("-r")
        .arg(&clone)
        .arg(&fourth)
        .output()
        .expect("cp");
    assert!(done.status.success(), "{}", text(&done.stderr));
    // Passing: one Worker (3) of at most 2, so a second may be opened.
    let (code, out) = scene.harness("open --worker 4 --new --check");
    assert_eq!(code, 0, "{out}");
    let (code, out) = scene.harness("open --worker 2 --new");
    assert_eq!(code, 0, "{out}");
    // Failing: two Workers now, the maximum.
    let (code, out) = scene.harness("open --worker 4 --new --check");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("max_workers"), "{out}");
}

#[test]
fn only_the_organizers_pane_may_type_it() {
    let Some((scene, clone)) = Scene::gone("workers-open-role") else {
        return;
    };
    scene.transcript(&clone, OLD, 10);
    // Passing: the Organizer's pane.
    let (code, out) = scene.harness("open --worker 2 --resume --check");
    assert_eq!(code, 0, "{out}");
    // Failing: a pane whose role is a Worker's (a window with a mock that asks, as `tests/workers.rs` does).
    scene.tmux(&[
        "new-window",
        "-d",
        "-t",
        "wk:",
        "-n",
        "hand",
        "-c",
        &scene.org.display().to_string(),
    ]);
    let dir = scene.scratch.path.join("hand");
    fs::create_dir_all(&dir).unwrap();
    scene.tmux(&[
        "send-keys",
        "-t",
        "wk:hand",
        "-l",
        &format!("AGENT_ROLE=worker MOCK_ASK=1 MOCK_DIR={} claude", dir.display()),
    ]);
    scene.tmux(&["send-keys", "-t", "wk:hand", "Enter"]);
    let command = format!("{} workers open --worker 2 --resume --check", bin().display());
    let (code, out) = ask_in(&dir, &command);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("organizer のペインで実行する"), "{out}");
}

#[test]
fn codex_takes_a_new_conversation_only() {
    let Some((scene, clone)) = Scene::gone("workers-open-codex") else {
        return;
    };
    scene.transcript(&clone, OLD, 10);
    let (code, out) = scene.harness("open --worker 2 --new --agent codex --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("codex update"), "{out}");
    let (code, out) = scene.harness("open --worker 2 --resume --agent codex --check");
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("Codex"), "{out}");
}

/// Hands `command` to the mock that watches `dir` and waits for its answer.
fn ask_in(dir: &Path, command: &str) -> (i32, String) {
    let _ = fs::remove_file(dir.join("rc"));
    crate::common::write_whole(&dir.join("cmd"), command);
    let deadline = Instant::now() + EVENT_LIMIT;
    while Instant::now() < deadline {
        if let Ok(code) = fs::read_to_string(dir.join("rc")) {
            let out = fs::read_to_string(dir.join("out")).unwrap_or_default();
            return (code.trim().parse().expect("rc is a number"), out);
        }
        sleep(Duration::from_millis(100));
    }
    panic!("the mock claude does not answer: {command}");
}
