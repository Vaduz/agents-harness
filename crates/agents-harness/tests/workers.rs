//! The decision table of the Worker manager (`harness workers`) and of the Workers that `start` opens.
//! Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The decisions that depend only on counts, numbers and the state of an agent or a clone are covered by the crate's unit tests. Here, in a temporary
//! directory, a throwaway tmux server (a separate socket via `-S`) runs with an Organizer clone, an origin it clones the Workers from, and a mock `claude`
//! (a script: an Organizer's mock runs the commands put in `cmd`, and a Worker's mock only waits). The user's tmux servers are never touched.
//! The machine's tmux and tmuxp are used, and the table says so and passes when either is absent. The ranges are fixture values written into the scratch clone's
//! settings (`2..=4`, `1..=5`, `1..=3` and `1..=8`, the last being the range a derived repository plans to use, which the window table needs to fill two windows); this
//! repository's own settings do not carry any of them.

mod common;

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::picker::PICKER_UI;
use common::scene::{self, SceneCore};
use common::watchdog::{Mocks, note_panes, watch};
use common::{EVENT_LIMIT, Scratch, bin, git, git_as, text, write};

/// The mock claude. With `MOCK_ASK` set it runs the command in `$MOCK_DIR/cmd` (output to `out`, exit code to `rc`, which appears whole: it is written aside and renamed, so that a reader never sees it empty); otherwise it takes the shape of the real process (argv[0] is
/// `claude`) and waits, as a Worker does. A Worker first draws `$MOCK_DIR/claude-screen` (the folder confirmation of Claude Code), or its banner when there is no such file.
const MOCK: &str = r#"#!/bin/bash
if [ "$1 $2" = "auth status" ]; then cat "$MOCK_DIR/auth" 2>/dev/null || echo '{"loggedIn": true, "authMethod": "claude.ai"}'; exit 0; fi
# The start of a cloud session: notes what it was started with and whether it has a terminal, then prints and ends as the test says.
if [ "$1" = --cloud ]; then
  printf '%s\n' "$@" >> "$MOCK_DIR/cloud-args"
  [ -t 0 ] && [ -t 1 ] && echo terminal >> "$MOCK_DIR/cloud-tty"
  cat "$MOCK_DIR/cloud-out"
  exit "$(cat "$MOCK_DIR/cloud-rc")"
fi
if [ -n "$MOCK_ASK" ]; then
  while true; do
    if [ -f "$MOCK_DIR/cmd" ]; then
      c=$(cat "$MOCK_DIR/cmd"); rm -f "$MOCK_DIR/cmd"
      sh -c "$c" > "$MOCK_DIR/out" 2>&1; echo $? > "$MOCK_DIR/rc.tmp"; mv "$MOCK_DIR/rc.tmp" "$MOCK_DIR/rc"
    fi
    sleep 0.1
  done
fi
if [ -n "$MOCK_PICKER" ] && [ -f "$MOCK_DIR/picker-ui.sh" ]; then exec -a claude bash "$MOCK_DIR/picker-ui.sh"; fi
if [ -f "$MOCK_DIR/claude-screen" ]; then cat "$MOCK_DIR/claude-screen"; else echo "Claude Code v2.1.317"; fi
exec -a claude sleep 100000
"#;

/// The mock codex. `codex update` ends at once; otherwise it draws the screen in `$MOCK_DIR/screen` (a Codex trust screen or a running prompt) and waits.
const MOCK_CODEX: &str = r#"#!/bin/bash
if [ "$1" = update ]; then exit 0; fi
cat "$MOCK_DIR/screen"
exec -a codex sleep 100000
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

/// A layout in the old form, which names Worker panes itself (the seed of v2.25.1 had four).
const LEGACY_LAYOUT: &str = "session_name: ${AGENT_REPO_NAME}
start_directory: ${AGENT_REPO_ROOT}

windows:
  - window_name: organizer
    panes:
      - shell_command: AGENT_ROLE=organizer MOCK_ASK=1 MOCK_DIR=$MOCK_DIR claude ${AGENT_ORGANIZER_FLAGS}
  - window_name: workers
    panes:
      - start_directory: ${AGENT_REPO_ROOT}2
        shell_command: AGENT_ROLE=worker claude ${AGENT_WORKER_FLAGS}
      - start_directory: ${AGENT_REPO_ROOT}3
        shell_command: AGENT_ROLE=worker claude ${AGENT_WORKER_FLAGS}
";

fn launch_settings(min: u32, max: u32) -> String {
    format!(
        "[launch]\norganizer_flags = \"--model o\"\nworker_flags = \"--model w\"\nmin_workers = {min}\nmax_workers = {max}\n"
    )
}

/// A throwaway tmux server with an Organizer clone `wk` (`<scratch>/wk`), the origin of its Worker clones, and the mock. Killed on drop.
struct Scene {
    /// The scratch directory, the PATH, the watchdog's lifeline, and the reads of the server. Reached through `Deref`. The mock of a Worker draws the screens of the picker only when the test wrote `picker-ui.sh`, which `MOCK_PICKER` switches on.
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
    /// None (with a line saying so) if tmux or tmuxp is absent.
    fn new(label: &str, layout: &str, settings: &str) -> Option<Scene> {
        Scene::with_gitignore(label, layout, settings, ".env\n")
    }

    /// `new` with the `.gitignore` that the Workers' clones get from origin.
    fn with_gitignore(label: &str, layout: &str, settings: &str, gitignore: &str) -> Option<Scene> {
        if !scene::have_tools(&["tmux", "tmuxp"], &format!("the real run of workers ({label})")) {
            return None;
        }
        let scratch = Scratch::new(label);
        // The watchdog is attached before the server is started.
        let lifeline = Some(watch(&scratch.path.join("sock"), &scratch.path, Mocks::InPanes));
        let base = scratch.path.clone();
        common::write_exec(&base.join("bin/claude"), MOCK);
        common::write_exec(&base.join("bin/codex"), MOCK_CODEX);
        let (_, org) = scene::origin_and_clone(&base);
        write(
            &org,
            ".agents/harness/prompts/organizer.md",
            "organizer の役割プロンプト\n",
        );
        write(&org, ".agents/harness/prompts/worker.md", "worker の役割プロンプト\n");
        write(&org, ".config/tmuxp.yaml", layout);
        write(&org, ".config/agent-harness.toml", settings);
        // The Workers' clones come from here, so `.env` is ignored in them (the destination of the copy must be).
        write(&org, ".gitignore", gitignore);
        scene::publish(&org);
        // tmuxp lives next to the mise shims or in the user's PATH, so the real PATH follows the mock's directory.
        let path = scene::path_with_mocks(&base);
        Some(Scene {
            core: SceneCore::new(scratch, path, lifeline, &[("MOCK_PICKER", "1")]),
            org,
        })
    }

    fn tmux(&self, args: &[&str]) -> String {
        self.core.tmux(args).1
    }
    /// `harness start -S <sock> -d`, detached so that it does not attach. Returns the exit code and the output.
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

    /// Waits until the Organizer's mock is ready, then runs `command` in it. Returns the exit code and the output.
    fn ask(&self, command: &str) -> (i32, String) {
        // `workers remove` closes a pane and `restart` respawns one; the server then no longer lists what was in it.
        note_panes(&self.sock(), &self.scratch.path);
        ask_mock(&self.scratch.path, command)
    }

    /// Runs `harness workers list` until its output has `needle`, for up to `EVENT_LIMIT`. Returns the last exit code and output.
    fn list_until(&self, needle: &str) -> (i32, String) {
        let deadline = Instant::now() + EVENT_LIMIT;
        loop {
            let (code, out) = self.harness("list");
            if out.contains(needle) || Instant::now() >= deadline {
                return (code, out);
            }
            sleep(Duration::from_millis(200));
        }
    }

    fn harness(&self, args: &str) -> (i32, String) {
        self.ask(&format!("{} workers {args}", bin().display()))
    }

    /// (window name, pane id, number) of the Worker panes, in tmux's order.
    fn workers(&self) -> Vec<(String, String, String)> {
        text(
            self.tmux(&[
                "list-panes",
                "-a",
                "-F",
                "#{window_name} #{pane_id} #{@agents-harness-worker}",
            ])
            .as_bytes(),
        )
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            match fields[..] {
                [window, pane, number] if !number.is_empty() => Some((window.into(), pane.into(), number.into())),
                _ => None,
            }
        })
        .collect()
    }

    /// Writes the record that `harness sessions` reads for the agent below `pane`, with the status given.
    fn record(&self, pane: &str, status: &str) {
        let pid = self.agent_pid(pane);
        let ticks = scene::proc_start_ticks(&pid);
        let cwd = fs::read_link(format!("/proc/{pid}/cwd")).unwrap();
        let body = format!(
            "{{\"pid\":{pid},\"sessionId\":\"s-{pid}\",\"cwd\":\"{}\",\"startedAt\":1,\"procStart\":\"{ticks}\",\"version\":\"2.1.0\",\"kind\":\"interactive\",\"entrypoint\":\"cli\",\"name\":\"n\",\"updatedAt\":1,\"status\":\"{status}\",\"statusUpdatedAt\":1}}",
            cwd.display()
        );
        write(&self.scratch.path, &format!(".claude/sessions/{pid}.json"), &body);
    }

    /// Writes `status` for each Worker pane, waiting for each to run the mock (so that its process can be found).
    fn all_are(&self, status: &str) {
        for (_, pane, _) in self.workers() {
            self.record(&pane, status);
        }
    }
}

/// Hands `command` to the mock that watches `dir` and waits for its answer. `cmd` is written aside and renamed, so the mock never reads half of it, and `rc` is
/// renamed into place by the mock, so the exit code is never read before it is written.
fn ask_mock(dir: &Path, command: &str) -> (i32, String) {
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

fn numbers(found: &[(String, String, String)]) -> Vec<String> {
    found.iter().map(|(_, _, number)| number.clone()).collect()
}

/// The settings that give the odd-numbered Workers `opus` / `high` and the even-numbered Workers `haiku` / `low`, on top of `worker_flags = "--model w"`.
fn profile_settings() -> String {
    format!(
        "{}worker_odd_model = \"opus\"\nworker_odd_effort = \"high\"\nworker_even_model = \"haiku\"\nworker_even_effort = \"low\"\n",
        launch_settings(2, 4)
    )
}

impl Scene {
    /// What the shell of `pane` was typed (the launch line), joined across wrapped rows.
    fn typed_line(&self, pane: &str) -> String {
        let deadline = Instant::now() + EVENT_LIMIT;
        loop {
            let screen = self.tmux(&["capture-pane", "-p", "-J", "-S", "-", "-t", pane]);
            if screen.contains("--append-system-prompt") || Instant::now() >= deadline {
                return screen;
            }
            sleep(Duration::from_millis(100));
        }
    }
}

#[test]
fn the_profiles_give_the_odd_and_even_numbered_workers_their_own_model_and_effort() {
    let Some(scene) = Scene::new("workers-profile", LAYOUT, &profile_settings()) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    // start opens Workers 2 and 3: the even one gets the even profile and the odd one the odd profile, and the model and effort of `worker_flags` are replaced, not repeated.
    let found = scene.workers();
    assert_eq!(numbers(&found), ["2", "3"], "{out}");
    for (_, pane, number) in &found {
        let argv = scene.typed_line(pane);
        let (model, effort) = if number == "3" {
            ("opus", "high")
        } else {
            ("haiku", "low")
        };
        assert!(
            argv.contains(&format!("--model {model} --effort {effort}")),
            "Worker {number}: {argv}"
        );
        assert!(!argv.contains("--model w"), "Worker {number}: {argv}");
        assert_eq!(argv.matches("--model").count(), 1, "Worker {number}: {argv}");
    }
    scene.all_are("idle");
    // add --check names the line of the next Worker (4, even) with its profile, and changes nothing.
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
    let line = out
        .lines()
        .find(|line| line.starts_with("起動の行: "))
        .unwrap_or_default();
    assert!(line.contains(" --model haiku --effort low "), "{out}");
    assert!(!line.contains("--model w"), "{out}");
    assert!(
        out.contains("Worker 4 のプロファイル（model haiku, effort low）"),
        "{out}"
    );
    // restart --new --check on Worker 3 names the odd profile.
    let (code, out) = scene.ask(&format!("{} restart --worker 3 --new --check", bin().display()));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(" --model opus --effort high "), "{out}");
    assert!(!out.contains("--model w"), "{out}");
}

impl Scene {
    /// What the mock of the picker was asked, line by line (`applied`), and whether a choice was ever saved as a default (`saved`).
    fn applied(&self) -> Vec<String> {
        fs::read_to_string(self.scratch.path.join("applied"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn saved(&self) -> bool {
        self.scratch.path.join("saved").exists()
    }

    /// The pane's screen as `capture-pane -p` gives it.
    fn screen(&self, pane: &str) -> String {
        self.tmux(&["capture-pane", "-p", "-t", pane])
    }
}

// `workers set` drives the picker and the scale for this session only, against a mock that draws the screens of the real CLI: the values reach the session (`applied`), nothing is ever saved as a default, and every
// refusal leaves the screen closed. Each failing example has its passing example: a draft in the box ⇔ an empty box, a model that is not on the picker ⇔ one that is, a change that leaks into the user's settings ⇔ one that does not.
#[test]
fn set_changes_the_model_and_the_effort_of_a_running_worker_for_that_session_only() {
    let Some(scene) = Scene::new("workers-set", LAYOUT, &profile_settings()) else {
        return;
    };
    fs::write(scene.scratch.path.join("picker-ui.sh"), PICKER_UI).unwrap();
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let found = scene.workers();
    let pane = found
        .iter()
        .find(|(_, _, number)| number == "2")
        .map(|(_, pane, _)| pane.clone())
        .expect("Worker 2");
    // --check names the screen it would drive and types nothing.
    let (code, out) = scene.harness("set --worker 2 --model haiku --effort low --check");
    assert_eq!(
        code,
        0,
        "{out}\n{:?}",
        scene.tmux(&["capture-pane", "-e", "-p", "-t", &pane])
    );
    assert!(
        out.contains("設定する値: model haiku, effort low") && out.contains("/model"),
        "{out}"
    );
    assert!(scene.applied().is_empty());
    // Model and effort together: the picker, `s`.
    let (code, out) = scene.harness("set --worker 2 --model haiku --effort low");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Set model to Haiku 5.5 for this session only with low effort"),
        "{out}"
    );
    assert_eq!(scene.applied(), ["model=Haiku effort=low"]);
    // The effort alone: the scale.
    let (code, out) = scene.harness("set --worker 2 --effort high");
    assert_eq!(code, 0, "{out}");
    assert_eq!(scene.applied().last().map(String::as_str), Some("effort=high"));
    // The model alone leaves the effort as it was (the picker shows the model's own default, and the effort is brought back).
    let (code, out) = scene.harness("set --worker 2 --model opus");
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        scene.applied().last().map(String::as_str),
        Some("model=Opus effort=high")
    );
    // Without values the profile of the number (Worker 2 is even: haiku, low).
    let (code, out) = scene.harness("set --worker 2");
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        scene.applied().last().map(String::as_str),
        Some("model=Haiku effort=low")
    );
    // Passing example: the same values again choose nothing.
    let before = scene.applied().len();
    let (code, out) = scene.harness("set --worker 2");
    assert!(code == 0 && out.contains("すでにその値"), "{out}");
    // The Escape that closed the picker is read by the mock a little later (it waits to tell a lone Escape from an arrow).
    let deadline = Instant::now() + EVENT_LIMIT;
    while scene.applied().len() < before + 1 && Instant::now() < deadline {
        sleep(Duration::from_millis(50));
    }
    assert_eq!(scene.applied().len(), before + 1, "{:?}", scene.applied());
    assert_eq!(scene.applied().last().map(String::as_str), Some("cancelled"));
    let (code, out) = scene.harness("set --worker 2 --effort low");
    assert!(code == 0 && out.contains("すでにその値"), "{out}");
    assert!(
        !scene.saved(),
        "made the selection that saves the choice as the default"
    );
}

// The refusals of `workers set`, each a failing example whose passing example is the test above.
#[test]
fn set_refuses_what_the_screen_cannot_take_and_answers_the_confirmation_of_the_history() {
    let Some(scene) = Scene::new("workers-set-refuse", LAYOUT, &profile_settings()) else {
        return;
    };
    fs::write(scene.scratch.path.join("picker-ui.sh"), PICKER_UI).unwrap();
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let found = scene.workers();
    let pane = found
        .iter()
        .find(|(_, _, number)| number == "2")
        .map(|(_, pane, _)| pane.clone())
        .expect("Worker 2");
    // Failing example: a model that is not on the picker is refused with the models that are, and the picker is closed (Escape). The passing example is the choices above.
    let (code, out) = scene.harness("set --worker 2 --model gpt-6");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("選択画面にモデル gpt-6 が無い") && out.contains("Default / Sonnet / Fable / Opus / Haiku"),
        "{out}"
    );
    assert!(out.contains("中止したときの画面:"), "{out}");
    assert!(
        !scene.screen(&pane).contains("Select model"),
        "the selection screen stays open"
    );
    // Failing example: a level that the scale does not have.
    let (code, out) = scene.harness("set --worker 2 --effort ultra");
    assert!(
        code == 2 && out.contains("引数 --effort が ultra になっている"),
        "{out}"
    );
    // The refusal names the argument in both languages (the same value in English is the pair of the Japanese sentence).
    let en = |args: &str| {
        scene.ask(&format!(
            "AGENTS_HARNESS_LANG=en {} workers set {args}",
            bin().display()
        ))
    };
    let (code, out) = en("--worker 2 --effort ultra");
    assert!(code == 2 && out.contains("the argument --effort is ultra"), "{out}");
    let (code, out) = en("--worker 2 --model 'a b' --check");
    assert!(code == 2 && out.contains("the argument --model is a b"), "{out}");
    let (code, out) = scene.harness("set --worker 2 --model 'a b' --check");
    assert!(code == 2 && out.contains("引数 --model が a b になっている"), "{out}");
    assert!(!out.contains("[launch]"), "{out}");
    // Failing example: text in the input box stops it before any key, and the keys are not typed into the text. The box emptied is the passing example.
    let before = scene.applied();
    scene.tmux(&["send-keys", "-t", &pane, "-l", "half"]);
    let (code, out) = scene.harness("set --worker 2 --model sonnet");
    assert!(code == 1 && out.contains("入力欄に文字がある"), "{out}");
    assert_eq!(scene.applied(), before);
    for _ in 0..4 {
        scene.tmux(&["send-keys", "-t", &pane, "BSpace"]);
    }
    // After a prompt was sent, a change of the model asks to confirm that the history is read again, and is answered.
    scene.tmux(&["send-keys", "-t", &pane, "-l", "hello"]);
    scene.tmux(&["send-keys", "-t", &pane, "Enter"]);
    // The mock answers a prompt with this line, and its input box is empty again from then on.
    let until = Instant::now() + EVENT_LIMIT;
    while !scene.screen(&pane).contains("● ok") {
        assert!(Instant::now() < until, "{}", scene.screen(&pane));
        sleep(Duration::from_millis(50));
    }
    let (code, out) = scene.harness("set --worker 2 --model opus --effort medium");
    assert_eq!(code, 0, "{out}");
    let applied = scene.applied();
    assert_eq!(
        &applied[applied.len() - 2..],
        ["confirmed", "model=Opus effort=medium"],
        "{applied:?}"
    );
    // The list says the profile of each Worker and what it last asked for (no record here, so not readable yet).
    let (code, out) = scene.harness("list");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("プロファイル: 設定 model haiku, effort low・直近のリクエスト まだ読めない"),
        "{out}"
    );
    assert!(
        out.contains("プロファイル: 設定 model opus, effort high・直近のリクエスト まだ読めない"),
        "{out}"
    );
    // Nothing the harness did was saved as a default.
    assert!(
        !scene.saved(),
        "made the selection that saves the choice as the default"
    );
}

/// A started scene whose Workers are idle and draw the picker, with the pane of Worker 2: what each scene of the table below starts from. None without tmux or tmuxp.
fn picker_scene(label: &str) -> Option<(Scene, String)> {
    let scene = Scene::new(label, LAYOUT, &profile_settings())?;
    fs::write(scene.scratch.path.join("picker-ui.sh"), PICKER_UI).unwrap();
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let found = scene.workers();
    let pane = found
        .iter()
        .find(|(_, _, number)| number == "2")
        .map(|(_, pane, _)| pane.clone())
        .expect("Worker 2");
    Some((scene, pane))
}

fn set_closes_a_screen_that_does_not_take_s() {
    let Some((scene, pane)) = picker_scene("workers-set-no-s") else {
        return;
    };
    // Failing example: a screen that does not take `s`. The command reads the screen again, closes it with Escape and says so; no value was chosen. The passing example is every choice above (the screen takes `s`).
    let before = scene.applied();
    fs::write(scene.scratch.path.join("no-s"), "1").unwrap();
    let (code, out) = scene.harness("set --worker 2 --model fable");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("このセッションだけに適用したという行が画面に表示されなかった")
            && out.contains("中止したときの画面:"),
        "{out}"
    );
    assert!(!out.contains("画面が開いたまま"), "{out}");
    assert!(
        !scene.screen(&pane).contains("Select model"),
        "the selection screen stays open"
    );
    assert_eq!(&scene.applied()[..before.len()], &before[..]);
}

fn set_says_that_a_screen_that_ignores_escape_is_open() {
    let Some((scene, pane)) = picker_scene("workers-set-stuck") else {
        return;
    };
    // The screen does not take `s` here either, so that it is still open when the command tries to close it.
    fs::write(scene.scratch.path.join("no-s"), "1").unwrap();
    // Failing example: a screen that does not close on Escape either. The failure says that it is open and prints the screen, and the keys the command sent are only the ones the picker takes (no digit, no Enter of the picker).
    // The passing example is the case above (it closes).
    fs::write(scene.scratch.path.join("stuck"), "1").unwrap();
    let (code, out) = scene.harness("set --worker 2 --model fable");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("画面が開いたまま") && out.contains("Select model"),
        "{out}"
    );
    assert!(
        !scene.saved(),
        "made the selection that saves the choice as the default"
    );
    // The screen is left open on purpose here; the test closes it (Escape, once the mock takes it again) before it goes on.
    fs::remove_file(scene.scratch.path.join("stuck")).unwrap();
    fs::remove_file(scene.scratch.path.join("no-s")).unwrap();
    scene.tmux(&["send-keys", "-t", &pane, "Escape"]);
    let deadline = Instant::now() + EVENT_LIMIT;
    while scene.screen(&pane).contains("Select model") && Instant::now() < deadline {
        sleep(Duration::from_millis(100));
    }
    assert!(!scene.screen(&pane).contains("Select model"));
}

fn set_sends_nothing_more_when_the_picker_goes_away() {
    let Some((scene, _)) = picker_scene("workers-set-vanish") else {
        return;
    };
    // Failing example: the picker goes away after the first arrow. Nothing more is sent (the arrows are sent one by one, each after a read), and the failure says the screen is gone. The passing example is the choices above.
    fs::write(scene.scratch.path.join("vanish"), "1").unwrap();
    let (code, out) = scene.harness("set --worker 2 --model haiku");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("そのキーを受け付ける画面（モデルの選択・effort の選択・確認）が表示されていない"),
        "{out}"
    );
    let keys = fs::read_to_string(scene.scratch.path.join("keys")).unwrap_or_default();
    assert_eq!(keys.lines().filter(|key| *key == "DOWN").count(), 1, "{keys}");
    assert!(
        !keys
            .lines()
            .any(|key| key == "s" || key.len() == 1 && key.chars().all(|ch| ch.is_ascii_digit())),
        "{keys}"
    );
}

// A screen that stays open is the danger of `workers set`: once the lock is released a notice typed into an open picker is read as keys. Every way out reads the screen and closes it, and the keys are sent one by one after a read.
// Each failing example below has the passing example of the choices in the tests above.
#[test]
fn set_closes_the_screen_on_every_way_out_and_says_when_it_cannot() {
    // Each way out waits out the limits of the product for a screen, and each has a scene of its own, so they are run at the same time.
    std::thread::scope(|scope| {
        common::parallel::spawn_named(scope, set_closes_a_screen_that_does_not_take_s);
        common::parallel::spawn_named(scope, set_says_that_a_screen_that_ignores_escape_is_open);
        common::parallel::spawn_named(scope, set_sends_nothing_more_when_the_picker_goes_away);
    });
}

// A screen that cannot be read is not a closed screen: a pane that goes away at the first arrow stops the command before any further key (the screen is not read, so no key is sent), and a pane that goes away at the Escape that was to
// close the picker is said to leave it unconfirmed, with exit code 1. The passing examples are the tests above, whose screens are read and close.
#[test]
fn set_says_it_cannot_confirm_when_the_pane_cannot_be_read_after_the_keys() {
    let Some(scene) = Scene::new("workers-set-gone", LAYOUT, &profile_settings()) else {
        return;
    };
    fs::write(scene.scratch.path.join("picker-ui.sh"), PICKER_UI).unwrap();
    // Worker 3: the pane goes away at the first arrow.
    fs::write(scene.scratch.path.join("kill-on-down"), "1").unwrap();
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let (code, out) = scene.harness("set --worker 3 --model haiku");
    assert!(code == 1 && out.contains("画面を読めない"), "{out}");
    fs::remove_file(scene.scratch.path.join("kill-on-down")).unwrap();
    // Worker 2: the screen does not take `s`, so it is open at the end, and the pane goes away at the Escape that closes it.
    fs::write(scene.scratch.path.join("no-s"), "1").unwrap();
    fs::write(scene.scratch.path.join("die-on-escape"), "1").unwrap();
    let (code, out) = scene.harness("set --worker 2 --model haiku");
    assert!(
        code == 1 && out.contains("Escape の後にペイン") && out.contains("画面が閉じたかを確認できない"),
        "{out}"
    );
}

// The picker of the production shape (names with the version, two spaces after the number, another order, a row without a number; Claude Code 2.1.325, 2026-11-15): the row of the profile's model is found by its first word,
// `fable` is the Fable row and not the Default row whose description says Fable 5.2, and a name that no numbered row has (`models`, the row `More models`) chooses nothing. The passing example is the shape of the tests above.
#[test]
fn set_finds_the_row_of_the_model_in_the_picker_of_the_production_shape() {
    let Some(scene) = Scene::new("workers-set-production", LAYOUT, &profile_settings()) else {
        return;
    };
    fs::write(scene.scratch.path.join("picker-ui.sh"), PICKER_UI).unwrap();
    fs::write(scene.scratch.path.join("production"), "1").unwrap();
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    // Worker 2 is even (haiku, low): the row below the cursor.
    let (code, out) = scene.harness("set --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Set model to Haiku 5.5 for this session only"), "{out}");
    assert_eq!(scene.applied(), ["model=Haiku 5.5 effort=low"]);
    // `fable`: the Fable row (the third), not the Default row.
    let (code, out) = scene.harness("set --worker 2 --model fable --effort high");
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        scene.applied().last().map(String::as_str),
        Some("model=Fable 5.2 effort=high")
    );
    // Failing examples: the row without a number and a model with no row choose nothing, say the rows that there are, and close the screen.
    let before = scene.applied().len();
    for wanted in ["models", "gpt"] {
        let (code, out) = scene.harness(&format!("set --worker 2 --model {wanted}"));
        assert!(
            code == 1
                && out.contains("選択画面にモデル")
                && out.contains("Default / Opus 5.5 / Fable 5.2 / Sonnet 5.5 / Haiku 5.5"),
            "{out}"
        );
    }
    let deadline = Instant::now() + EVENT_LIMIT;
    while scene.applied().len() < before + 2 && Instant::now() < deadline {
        sleep(Duration::from_millis(50));
    }
    assert_eq!(scene.applied()[before..], ["cancelled", "cancelled"]);
    assert!(
        !scene.saved(),
        "made the selection that saves the choice as the default"
    );
}

#[test]
fn set_reports_a_change_of_the_users_settings_and_refuses_a_worker_that_is_not_claude_or_not_there() {
    let Some(scene) = Scene::new("workers-set-leak", LAYOUT, &profile_settings()) else {
        return;
    };
    fs::write(scene.scratch.path.join("picker-ui.sh"), PICKER_UI).unwrap();
    // Failing example: the choice reaches the session but the user's settings were written too (as the typed `/model <name>` does): reported, with the exit code 1. The passing example is the test above.
    fs::write(scene.scratch.path.join("leak"), "1").unwrap();
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let (code, out) = scene.harness("set --worker 3 --model haiku");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("ユーザの設定") && out.contains("変わった"), "{out}");
    assert_eq!(scene.applied(), ["model=Haiku effort=high"]);
    // No Worker of that number.
    let (code, out) = scene.harness("set --worker 9 --effort low");
    assert!(
        code == 1 && out.contains("Worker 9 のペインが 1 個に決まらない"),
        "{out}"
    );
    // Neither values nor a profile: Worker 3 has the odd profile, and a settings without it says so.
    let none = launch_settings(2, 4);
    write(&scene.org, ".config/agent-harness.toml", &none);
    git_as(
        &scene.org,
        "probe",
        &["commit", "-q", "-m", "no profile", "--", ".config/agent-harness.toml"],
    );
    let (code, out) = scene.harness("set --worker 3");
    assert!(code == 1 && out.contains("プロファイルも無い"), "{out}");
    // Failing example: without values the profile is the committed one: an uncommitted edit of it is refused with the reason, and nothing is typed. The passing example is the committed profiles of the tests above.
    let before = scene.applied();
    write(&scene.org, ".config/agent-harness.toml", &profile_settings());
    let (code, out) = scene.harness("set --worker 3");
    assert!(code == 1 && out.contains("commit していない変更がある"), "{out}");
    assert_eq!(scene.applied(), before);
}

#[test]
fn a_profile_that_is_not_a_model_and_an_effort_stops_a_launch_and_a_settings_without_one_changes_nothing() {
    // Passing example: a settings without a profile gives the line that `worker_flags` alone gives.
    let Some(scene) = Scene::new("workers-profile-none", LAYOUT, &launch_settings(2, 4)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
    let line = out
        .lines()
        .find(|line| line.starts_with("起動の行: "))
        .unwrap_or_default();
    assert!(line.contains(" --model w "), "{out}");
    assert!(!line.contains("--effort"), "{out}");
    assert!(!out.contains("のプロファイル"), "{out}");
    // Failing examples: an effort that Claude Code does not know, and a model written as a flag, committed in the settings, stop `add --check` with the key named, and no pane is added.
    for (label, extra) in [
        ("effort", "worker_even_effort = \"ultra\"\n"),
        (
            "model",
            "worker_even_model = \"haiku --dangerously-skip-permissions\"\n",
        ),
    ] {
        write(
            &scene.org,
            ".config/agent-harness.toml",
            &format!("{}{extra}", launch_settings(2, 4)),
        );
        git_as(
            &scene.org,
            "probe",
            &["commit", "-q", "-m", label, "--", ".config/agent-harness.toml"],
        );
        let (code, out) = scene.harness("add --check");
        assert_eq!(code, 1, "{label}: {out}");
        assert!(out.contains("worker_even_"), "{label}: {out}");
        assert_eq!(scene.workers().len(), 2, "{label}");
    }
}

#[test]
fn start_opens_the_minimum_and_add_goes_up_to_the_maximum() {
    let Some(scene) = Scene::new("workers-add", LAYOUT, &launch_settings(2, 4)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    // Passing example: the layout names no Worker, so start opens the minimum.
    assert_eq!(numbers(&scene.workers()), ["2", "3"], "{out}");
    scene.all_are("idle");
    // Failing example: --check names the next Worker and changes neither the panes nor the clones.
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("番号 4"), "{out}");
    assert_eq!(scene.workers().len(), 2);
    assert!(!scene.scratch.path.join("wk4").exists());
    for expected in ["4", "5"] {
        let (code, out) = scene.harness("add");
        assert_eq!(code, 0, "{out}");
        assert!(scene.scratch.path.join(format!("wk{expected}/.git")).is_dir());
    }
    assert_eq!(numbers(&scene.workers()), ["2", "3", "4", "5"]);
    // Failing example: the fifth stops with the reason, and nothing is added.
    let (code, out) = scene.harness("add");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("max_workers = 4"), "{out}");
    assert_eq!(scene.workers().len(), 4);
    assert!(!scene.scratch.path.join("wk6").exists());
    // The Workers are on `harness sessions --json` with the role worker (polled: the mock of a pane that was just opened may not have exec'd yet).
    let prefix = scene.scratch.path.display().to_string();
    let worker_roles = || -> Vec<String> {
        let (_, listing) = scene.ask(&format!("{} sessions --json", bin().display()));
        let rows: serde_json::Value = serde_json::from_str(&listing).expect("sessions --json");
        rows["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| {
                row["cwd"]
                    .as_str()
                    .is_some_and(|cwd| cwd.starts_with(&prefix) && cwd.ends_with(char::is_numeric))
            })
            .filter_map(|row| row["role"].as_str().map(ToString::to_string))
            .collect()
    };
    let deadline = Instant::now() + EVENT_LIMIT;
    let mut roles = worker_roles();
    while roles.len() < 4 && Instant::now() < deadline {
        scene.all_are("idle");
        roles = worker_roles();
    }
    assert_eq!(roles, ["worker"; 4], "{roles:?}");
}

#[test]
fn a_window_holds_four_panes_with_equal_widths() {
    let Some(scene) = Scene::new("workers-windows", LAYOUT, &launch_settings(1, 8)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    assert_eq!(scene.workers().len(), 1, "{out}");
    for _ in 0..7 {
        let (code, out) = scene.harness("add");
        assert_eq!(code, 0, "{out}");
    }
    let found = scene.workers();
    let windows: Vec<&str> = found.iter().map(|(window, _, _)| window.as_str()).collect();
    assert_eq!(
        windows,
        ["workers"; 4]
            .iter()
            .chain(["workers-2"; 4].iter())
            .copied()
            .collect::<Vec<_>>()
    );
    // Equal widths: the layout of each window is the one even-horizontal gives, whose panes differ by at most one column.
    for window in ["workers", "workers-2"] {
        let widths: Vec<i32> = scene
            .tmux(&["list-panes", "-t", window, "-F", "#{pane_width}"])
            .lines()
            .map(|width| width.parse().unwrap())
            .collect();
        assert_eq!(widths.len(), 4, "{window}");
        assert!(
            widths.iter().max().unwrap() - widths.iter().min().unwrap() <= 1,
            "{window}: {widths:?}"
        );
    }
    let (code, out) = scene.harness("add");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("max_workers = 8"), "{out}");
}

/// Stops the clone of Worker 3 in a rebase on a conflict (another clone pushes a different `c.txt` first). Failing example for the detail
/// of `remove`: it says the operation, the conflicted file, and who types what next (and `--check` says it too). After the rebase is aborted, the clone is
/// as before.
fn stop_clone_in_a_rebase(scene: &Scene, clone3: &Path) {
    let clone2 = scene.scratch.path.join("wk2");
    write(&clone2, "c.txt", "from 2\n");
    git(&clone2, &["add", "--", "c.txt"]);
    git_as(&clone2, "probe", &["commit", "-q", "-m", "c from 2", "--", "c.txt"]);
    git(&clone2, &["push", "-q", "origin", "HEAD:main"]);
    write(clone3, "c.txt", "from 3\n");
    git(clone3, &["add", "--", "c.txt"]);
    git_as(clone3, "probe", &["commit", "-q", "-m", "c from 3", "--", "c.txt"]);
    let stopped = common::git_unchecked(
        clone3,
        &[
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
            "pull",
            "-q",
            "--rebase",
            "origin",
            "main",
        ],
    );
    assert!(!stopped.status.success(), "rebase does not stop on a conflict");
    for command in ["remove --worker 3", "remove --worker 3 --check"] {
        let (code, out) = scene.harness(command);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("途中の操作: rebase-merge"), "{out}");
        assert!(out.contains("衝突したファイル: c.txt"), "{out}");
        assert!(
            out.contains("git rebase --abort") && out.contains("Organizer は他の clone のワーキングツリーを変更しない"),
            "{out}"
        );
    }
    git(clone3, &["rebase", "--abort"]);
    git(clone3, &["reset", "-q", "--hard", "HEAD~1"]);
    git_as(clone3, "probe", &["pull", "-q", "--rebase", "origin", "main"]);
    let (code, out) = scene.harness("remove --worker 3");
    assert_eq!(code, 1, "{out}");
    assert!(!out.contains("途中の操作"), "{out}");
    assert_eq!(scene.workers().len(), 3);
}

#[test]
fn remove_goes_down_to_the_minimum_and_never_loses_work() {
    let Some(scene) = Scene::new("workers-remove", LAYOUT, &launch_settings(1, 5)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    for _ in 0..2 {
        scene.harness("add");
    }
    assert_eq!(numbers(&scene.workers()), ["2", "3", "4"]);
    let clone3 = scene.scratch.path.join("wk3");
    // Failing example: an agent that is busy is not removed, and --check says so too.
    scene.all_are("busy");
    let (code, out) = scene.harness("remove --worker 3 --check");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("busy"), "{out}");
    scene.all_are("idle");
    // Failing examples: uncommitted changes, and a commit that is on no remote.
    // The setting that hides untracked files from `git status` does not hide them from the check, here or in the passing
    // example at the end.
    git(&clone3, &["config", "status.showUntrackedFiles", "no"]);
    write(&clone3, "note.txt", "x\n");
    let (code, out) = scene.harness("remove --worker 3");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("commit していない変更"), "{out}");
    // Passing example for the detail: changes only, so the next step is for changes, and there is no operation or conflict to name.
    assert!(
        out.contains("次にすること: その clone のエージェントが commit して push する"),
        "{out}"
    );
    assert!(
        !out.contains("途中の操作") && !out.contains("衝突したファイル"),
        "{out}"
    );
    git(&clone3, &["add", "--", "note.txt"]);
    git_as(&clone3, "probe", &["commit", "-q", "-m", "wip", "--", "note.txt"]);
    let (code, out) = scene.harness("remove --worker 3");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("どの remote にも無い commit"), "{out}");
    stop_clone_in_a_rebase(&scene, &clone3);
    // Passing example: an idle agent in a clone with everything pushed is removed, and the clone stays.
    git(&clone3, &["push", "-q", "origin", "HEAD:main"]);
    let (code, out) = scene.harness("remove --worker 3");
    assert_eq!(code, 0, "{out}");
    assert_eq!(numbers(&scene.workers()), ["2", "4"]);
    assert!(clone3.join("note.txt").is_file());
    // The next Worker takes the lowest free number, in the clone that is already there.
    let (code, out) = scene.harness("add");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("すでにある"), "{out}");
    assert_eq!(numbers(&scene.workers()), ["2", "4", "3"]);
    // Failing example: down to the minimum, and the next one stops.
    scene.all_are("idle");
    for number in ["3", "4"] {
        git(
            &scene.scratch.path.join(format!("wk{number}")),
            &["pull", "-q", "--ff-only", "origin", "main"],
        );
        let (code, out) = scene.harness(&format!("remove --worker {number}"));
        assert_eq!(code, 0, "{out}");
    }
    let (code, out) = scene.harness("remove --worker 2");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("min_workers = 1"), "{out}");
    assert_eq!(numbers(&scene.workers()), ["2"]);
}

#[test]
fn add_can_start_a_codex_worker_with_its_own_flags() {
    let settings = format!("{}codex_worker_flags = \"-s read-only\"\n", launch_settings(1, 3));
    let Some(scene) = Scene::new("workers-codex", LAYOUT, &settings) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    // --check names the Codex line (codex update, the role, the flags of codex_worker_flags and not those of worker_flags) and writes nothing.
    let (code, out) = scene.harness("add --agent codex --check");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("codex update && AGENT_ROLE=worker codex -s read-only -c developer_instructions=")
            && !out.contains("--model w"),
        "{out}"
    );
    // A new Codex gets the first prompt as the last argument of its line (it makes no rollout, so is not listed, before its first turn).
    let line = out
        .lines()
        .find(|line| line.starts_with("起動の行: "))
        .unwrap_or_default();
    assert!(line.ends_with(" '起動の確認です。ツールを使わず、何もせずに、次の指示を待ってください。返答は「待機」の 1 語にしてください。'"), "{out}");
    assert_eq!(scene.workers().len(), 1);
    assert!(!scene.scratch.path.join("wk3").exists());
}

#[test]
fn add_says_which_trust_screen_a_new_codex_stopped_at_and_that_it_passed_when_the_prompt_ran() {
    // (the screen the mock codex draws, what `add` says) — the folder screen and the hook screen stop the start and are named; a running prompt passed.
    // The options of the folder screen are not matched, so the second option is the one this version of Codex draws.
    let rows = [
        (
            "  Folder access\n  Trust this folder? Your trust decision will be saved.\n› 1. Trust and continue\n  2. Back to Agent Command Center\n",
            "フォルダの信頼の画面（Trust this folder?）で止まっている",
        ),
        (
            "  Hooks need review\n  2 hooks are new or changed.\n› 1. Review hooks\n  2. Trust all and continue\n",
            "フックの信頼の画面（Hooks need review）で止まっている",
        ),
        (
            "› wait\n◦ Working (0s • esc to interrupt)\n› Ask Codex to do anything\n",
            "信頼の画面で止まらず、最初のプロンプトまで進んだ",
        ),
    ];
    for (index, (screen, says)) in rows.iter().enumerate() {
        let Some(scene) = Scene::new(&format!("workers-trust-{index}"), LAYOUT, &launch_settings(1, 3)) else {
            return;
        };
        assert_eq!(scene.start().0, 0);
        fs::write(scene.scratch.path.join("screen"), screen).unwrap();
        let (code, out) = scene.harness("add --agent codex");
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(says), "{index}: {out}");
        // Any of the three adds the Worker, and the exit code stays 0.
        assert_eq!(scene.workers().len(), 2, "{index}");
        // A claude Worker is watched for its own confirmation, so the screens of Codex do not make it say that it stopped.
        let (code, out) = scene.harness("add --agent claude");
        assert_eq!(code, 0, "{out}");
        assert!(
            !out.contains("止まっている") && out.contains("claude は、フォルダの信頼の確認で止まらず"),
            "{index}: {out}"
        );
    }
}

#[test]
fn add_says_that_a_new_claude_stopped_at_the_folder_confirmation_and_that_it_passed_when_the_banner_was_drawn() {
    // (the screen the mock claude draws, what `add` says) — the confirmation stops the start and is named, in its newer and its older wording; the banner (the input prompt) passed.
    let rows = [
        (
            " Trust this folder?\n /tmp/x\n Files here can run code without asking. Learn more\n ❯ No, exit\n   Yes, I trust this folder\n enter to confirm · esc to cancel\n",
            "claude が、フォルダの信頼の確認（Trust this folder?）で止まっている",
        ),
        (
            " Accessing workspace:\n /tmp/x\n Quick safety check: Is this a project you created or one you trust?\n ⚠ This folder pre-approves 32 tool permissions in .claude/settings.json:\n ❯ No, exit\n   Yes, I trust this folder\n Enter to confirm · Esc to cancel\n",
            "claude が、フォルダの信頼の確認（Quick safety check）で止まっている",
        ),
        (
            " ▐▛███▛█   Claude Code v2.1.317\n────\n❯ \n────\n",
            "claude は、フォルダの信頼の確認で止まらず、起動の表示まで進んだ",
        ),
    ];
    for (index, (screen, says)) in rows.iter().enumerate() {
        let Some(scene) = Scene::new(&format!("workers-trust-claude-{index}"), LAYOUT, &launch_settings(1, 3)) else {
            return;
        };
        assert_eq!(scene.start().0, 0);
        fs::write(scene.scratch.path.join("claude-screen"), screen).unwrap();
        let (code, out) = scene.harness("add --agent claude");
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(says), "{index}: {out}");
        // The Worker is added and the exit code stays 0 whichever it saw.
        assert_eq!(scene.workers().len(), 2, "{index}");
    }
}

#[test]
fn restart_of_a_codex_worker_says_which_trust_screen_it_stopped_at() {
    let Some(scene) = Scene::new("workers-trust-restart", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    fs::write(
        scene.scratch.path.join("screen"),
        "› wait\n◦ Working (0s • esc to interrupt)\n",
    )
    .unwrap();
    let (code, out) = scene.harness("add --agent codex");
    assert_eq!(code, 0, "{out}");
    // The restarted codex draws the folder screen this time.
    fs::write(
        scene.scratch.path.join("screen"),
        "  Trust this folder? Your trust decision will be saved.\n› 1. Trust and continue\n",
    )
    .unwrap();
    let (code, out) = scene.ask(&format!("{} restart --worker 3 --new", bin().display()));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("フォルダの信頼の画面（Trust this folder?）で止まっている"),
        "{out}"
    );
}

#[test]
fn restart_of_a_claude_worker_says_that_it_stopped_at_the_folder_confirmation() {
    let Some(scene) = Scene::new("workers-trust-restart-claude", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    let (code, out) = scene.harness("add --agent claude");
    assert_eq!(code, 0, "{out}");
    // The restarted claude draws the confirmation this time.
    fs::write(
        scene.scratch.path.join("claude-screen"),
        " Trust this folder?\n ❯ No, exit\n   Yes, I trust this folder\n",
    )
    .unwrap();
    let (code, out) = scene.ask(&format!("{} restart --worker 3 --new", bin().display()));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("claude が、フォルダの信頼の確認（Trust this folder?）で止まっている"),
        "{out}"
    );
}

#[test]
fn a_pane_without_an_agent_is_removed_by_the_state_of_its_clone_alone() {
    let Some(scene) = Scene::new("workers-shell", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    scene.harness("add");
    // The agent of Worker 2 ends and leaves the shell.
    let (_, pane, _) = scene.workers().remove(1);
    // C-c is sent once the agent runs: sent earlier, it reaches the pane's shell before the agent starts, and the agent then lives on (or the shell ends).
    scene.agent_pid(&pane);
    scene.tmux(&["send-keys", "-t", &pane, "C-c"]);
    let (code, out) = scene.list_until("エージェントなし");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("エージェントなし") && out.contains("Worker: 今 2 個"),
        "{out}"
    );
    let (code, out) = scene.harness("remove --worker 3");
    assert_eq!(code, 0, "{out}");
    assert_eq!(numbers(&scene.workers()), ["2"]);
}

#[test]
fn a_worker_pane_of_another_repository_is_not_read_as_a_worker_of_the_repository_the_command_is_typed_in() {
    let Some(scene) = Scene::new("workers-other-repo", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    scene.harness("add");
    assert_eq!(numbers(&scene.workers()), ["2", "3"]);
    scene.all_are("idle");
    let (_, pane, _) = scene.workers().remove(0);
    // Another repository sits in a directory of its own. The command is typed from it, in the same tmux session.
    let side = scene.scratch.path.join("side");
    let other = side.join("other");
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q"]);
    let from_other = |args: &str| scene.ask(&format!("cd {} && {} workers {args}", other.display(), bin().display()));
    // Failing example: the panes marked 2 and 3 work in a clone of this repository, not of the other one, so the other one has no Worker.
    let (_, out) = from_other("list");
    assert!(!out.contains(&pane) && !out.contains("Worker: 今 2 個"), "{out}");
    let (_, out) = from_other("remove --worker 2 --check");
    assert!(!out.contains(&pane), "{out}");
    // Passing example: from its own repository the same panes are found.
    let (code, out) = scene.harness("remove --worker 2 --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&pane), "{out}");
}

#[test]
fn a_shell_that_a_person_opened_in_a_worker_clone_is_not_a_worker() {
    let Some(scene) = Scene::new("workers-human", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    scene.harness("add");
    assert_eq!(numbers(&scene.workers()), ["2", "3"]);
    // A person splits the Organizer's window and opens a shell, then moves it into the clone of Worker 2. No agent runs in it and it has no mark.
    let clone2 = scene.scratch.path.join("wk2").display().to_string();
    let human = scene.tmux(&[
        "split-window",
        "-d",
        "-P",
        "-F",
        "#{pane_id}",
        "-t",
        "wk:organizer",
        "-c",
        &clone2,
    ]);
    let human = human.trim();
    assert!(human.starts_with('%'), "{human}");
    scene.all_are("idle");
    // Failing example: the shell is not counted, so the list has two Workers and none of them is the shell.
    let (code, out) = scene.harness("list");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Worker: 今 2 個"), "{out}");
    assert!(!out.contains(human), "{out}");
    // The same result as when the shell is not there: add is below the maximum (3), and remove names the one pane of Worker 2.
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("番号 4"), "{out}");
    let (code, out) = scene.harness("remove --worker 2 --check");
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains(human), "{out}");
    // Passing example: the pane of a Worker whose agent ended is still counted, and it is reduced.
    let (_, pane, _) = scene.workers().remove(1);
    // C-c is sent once the agent runs: sent earlier, it reaches the pane's shell before the agent starts, and the agent then lives on (or the shell ends).
    scene.agent_pid(&pane);
    scene.tmux(&["send-keys", "-t", &pane, "C-c"]);
    let (code, out) = scene.list_until("エージェントなし");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("エージェントなし") && out.contains("Worker: 今 2 個"),
        "{out}"
    );
    let (code, out) = scene.harness("remove --worker 3");
    assert_eq!(code, 0, "{out}");
    assert_eq!(numbers(&scene.workers()), ["2"]);
    // The shell of the person is untouched.
    assert!(scene.tmux(&["list-panes", "-a", "-F", "#{pane_id}"]).contains(human));
}

#[test]
fn restart_worker_and_workers_read_the_same_pane_as_worker_n_and_restart_says_why_it_will_not_act() {
    let Some(scene) = Scene::new("workers-restart-same-pane", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    scene.harness("add");
    assert_eq!(numbers(&scene.workers()), ["2", "3"]);
    scene.all_are("idle");
    let restart = |args: &str| scene.ask(&format!("{} restart --worker {args} --new --check", bin().display()));
    let (_, pane2, _) = scene.workers().remove(0);
    let (_, pane3, _) = scene.workers().remove(1);
    // Passing example: a Worker whose agent works in its clone is the pane both read.
    let (code, out) = restart("2");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&pane2), "{out}");
    // Failing example 1: the pane of Worker 3 is marked, and its agent ended and left the shell. `workers list` counts it; `restart --worker 3` finds the same pane and says that no agent runs in it
    // (not that there is no pane).
    scene.agent_pid(&pane3);
    scene.tmux(&["send-keys", "-t", &pane3, "C-c"]);
    let (_, listed) = scene.list_until("エージェントなし");
    assert!(
        listed.contains(&format!("ペイン {pane3}")) && listed.contains("Worker: 今 2 個"),
        "{listed}"
    );
    let (code, out) = restart("3");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&pane3) && !out.contains("ペインが 0 個"), "{out}");
    // Failing example 2: the agent of Worker 2 is started in `/tmp`, outside any repository. The mark still names the clone, so `workers list` counts the pane; `restart --worker 2` refuses it and says where the agent works
    // (`--pane` points at it on purpose).
    scene.tmux(&["respawn-pane", "-k", "-t", &pane2, "-c", "/tmp"]);
    scene.tmux(&[
        "send-keys",
        "-t",
        &pane2,
        "bash -c 'exec -a claude sleep 100000'",
        "Enter",
    ]);
    scene.agent_pid(&pane2);
    let (_, listed) = scene.harness("list");
    assert!(listed.contains(&format!("ペイン {pane2}")), "{listed}");
    let (code, out) = restart("2");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(&pane2) && out.contains("/tmp") && out.contains("--pane"),
        "{out}"
    );
}

#[test]
fn the_stops_hold_even_with_check() {
    let Some(scene) = Scene::new("workers-stops", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    let before = numbers(&scene.workers());
    // Failing example: a pane whose role is worker. It is opened by hand in the same session, with the same mock.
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
    let (rc, out) = ask_mock(&dir, &format!("{} workers add --check", bin().display()));
    assert_eq!(rc, 1, "{out}");
    // The sentence names `workers`, not the restart that the same role check serves.
    assert!(
        out.contains("workers の add・remove・set・open は実行できない。organizer のペインで実行する")
            && !out.contains("再起動"),
        "{out}"
    );
    // Failing example: settings that differ from HEAD.
    write(&scene.org, ".config/agent-harness.toml", &launch_settings(1, 9));
    // `add` and `remove` both stop with the sentence of `workers`, not the one `restart` gives.
    for args in ["add --check", "remove --worker 2 --check"] {
        let (code, out) = scene.harness(args);
        assert_eq!(code, 1, "{args}: {out}");
        assert!(
            out.contains("workers は") && out.contains("commit していない変更"),
            "{args}: {out}"
        );
    }
    // Passing example: `list` only reads, so it does not need the config to be committed.
    assert_eq!(scene.harness("list").0, 0);
    write(&scene.org, ".config/agent-harness.toml", &launch_settings(1, 3));
    // Failing example: limits that cannot hold (the minimum is above the maximum).
    git(&scene.org, &["add", "--", ".config/agent-harness.toml"]);
    write(&scene.org, ".config/agent-harness.toml", &launch_settings(4, 3));
    git(&scene.org, &["add", "--", ".config/agent-harness.toml"]);
    git_as(
        &scene.org,
        "probe",
        &["commit", "-q", "-m", "limits", "--", ".config/agent-harness.toml"],
    );
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("min_workers"), "{out}");
    // Failing example: a TMUX whose server pid is not the one that started the session.
    let (code, out) = scene.ask(&format!("TMUX=\"${{TMUX%%,*}},1,0\" {} workers list", bin().display()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("pid"), "{out}");
    assert_eq!(numbers(&scene.workers()), before);
}

/// The pin of a Worker clone, in the form `init` writes.
fn pin_clone(clone: &Path, version: &str) {
    write(
        clone,
        ".config/mise/conf.d/agents-harness.toml",
        &common::pin_line(version),
    );
}

#[test]
fn an_existing_clone_whose_pin_is_older_than_the_handover_gets_no_pane_from_add_or_restart_new() {
    let Some(scene) = Scene::new("workers-old-pin", LAYOUT, &launch_settings(1, 3)) else {
        return;
    };
    assert_eq!(scene.start().0, 0);
    scene.all_are("idle");
    let before = numbers(&scene.workers());
    // The next number is 3, and the clone is already there (left from before), with a pin older than the first release that has the handover.
    let origin = scene.scratch.path.join("origin.git");
    let wk3 = scene.scratch.path.join("wk3");
    git(
        &scene.scratch.path,
        &["clone", "-q", &origin.display().to_string(), &wk3.display().to_string()],
    );
    pin_clone(&wk3, "v2.34.0");
    // Failing examples: both `add --check` and `add` stop with the pin, the clone and the fix, and open nothing.
    for args in ["add --check", "add"] {
        let (code, out) = scene.harness(args);
        assert_eq!(code, 1, "{args}: {out}");
        assert!(
            out.contains("wk3") && out.contains("v2.34.0") && out.contains("git pull --ff-only"),
            "{args}: {out}"
        );
        assert_eq!(numbers(&scene.workers()), before, "{args}");
    }
    // Passing example: the same clone with the pin raised.
    pin_clone(&wk3, "v2.47.0");
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("git pull --ff-only"), "{out}");
    // `restart --new` of a Worker whose clone has the old pin stops the same way, with --check too; `--resume` is not stopped; and the raised pin passes.
    pin_clone(&scene.scratch.path.join("wk2"), "2.33.0");
    let restart = |flags: &str| scene.ask(&format!("{} restart --worker 2 {flags}", bin().display()));
    let (code, out) = restart("--new --check");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("wk2") && out.contains("2.33.0") && out.contains("git pull --ff-only"),
        "{out}"
    );
    assert!(!restart("--resume --check").1.contains("git pull --ff-only"));
    pin_clone(&scene.scratch.path.join("wk2"), "v2.47.0");
    let (code, out) = restart("--new --check");
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("git pull --ff-only"), "{out}");
}

#[test]
fn a_layout_that_names_worker_panes_starts_as_written() {
    let Some(scene) = Scene::new("workers-legacy", LEGACY_LAYOUT, &launch_settings(1, 4)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    // Passing example: the two panes the layout names open, and the minimum (1) adds nothing on top.
    assert!(out.contains("配置が Worker のペインを 2 個書いている"), "{out}");
    let panes = scene.tmux(&["list-panes", "-a", "-F", "#{window_name} #{pane_current_path}"]);
    assert_eq!(
        panes.lines().filter(|line| line.starts_with("workers ")).count(),
        2,
        "{panes}"
    );
    // They count as Workers by where their agents work, with no mark, so add continues from them. A pane with no mark counts once its agent runs, so the table waits for both.
    let deadline = Instant::now() + EVENT_LIMIT;
    let (mut code, mut out) = scene.harness("list");
    while !out.contains("Worker: 今 2 個") && Instant::now() < deadline {
        sleep(Duration::from_millis(300));
        (code, out) = scene.harness("list");
    }
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Worker: 今 2 個"), "{out}");
    let (code, out) = scene.harness("add");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("番号 4"), "{out}");
}

/// A value that stands for a secret. It must not appear in anything the commands print, in a pane, or in the restart record.
const MARK: &str = "SECRET-MARK-7d3b1e";

impl Scene {
    /// Writes the Organizer's `.env` (untracked), with the marker and `extra` lines.
    fn put_env(&self, extra: &str) {
        fs::write(self.org.join(".env"), format!("TOKEN={MARK}\n{extra}")).unwrap();
    }

    fn worker_env(&self, number: u32) -> Option<String> {
        fs::read_to_string(self.scratch.path.join(format!("wk{number}/.env"))).ok()
    }

    /// Everything on the screens of all panes and the restart records kept as pane options.
    fn screens(&self) -> String {
        let panes = self.tmux(&["list-panes", "-a", "-F", "#{pane_id}"]);
        let mut all = self.tmux(&["list-panes", "-a", "-F", "#{@agents-harness-restart}"]);
        for pane in panes.lines() {
            all.push_str(&self.tmux(&["capture-pane", "-p", "-t", pane]));
        }
        all
    }
}

/// The settings of a clone that has the pane of a Worker restarted when `--closed` is typed (the default is to send `/clear`, which copies nothing).
fn restart_on_close_settings() -> String {
    format!("{}\n[harness]\nworker_on_close = \"restart\"\n", launch_settings(2, 4))
}

fn copy_settings(extra: &str) -> String {
    format!("{}{extra}", launch_settings(2, 4))
}

#[test]
fn start_workers_add_and_restart_copy_the_env_and_a_new_line_reaches_the_clone() {
    let Some(scene) = Scene::new("workers-copy", LAYOUT, &restart_on_close_settings()) else {
        return;
    };
    scene.put_env("");
    // start: the clones are prepared and the file is copied before the panes open.
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(".env をコピーした"), "{out}");
    for number in [2, 3] {
        assert_eq!(scene.worker_env(number), Some(format!("TOKEN={MARK}\n")), "wk{number}");
    }
    let mut seen = out;
    scene.all_are("idle");
    // add --check says what it would copy, writes nothing, and cannot judge the destination of a clone that is not there yet.
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(".env をコピーする。コピー先は clone を用意した後に確認する"),
        "{out}"
    );
    assert!(!scene.scratch.path.join("wk4").exists());
    seen.push_str(&out);
    // A line added to the Organizer's .env afterwards reaches the next Worker (add).
    scene.put_env("ADDED=1\n");
    let (code, out) = scene.harness("add");
    assert_eq!(code, 0, "{out}");
    assert_eq!(scene.worker_env(4), Some(format!("TOKEN={MARK}\nADDED=1\n")));
    seen.push_str(&out);
    // restart --worker --closed: --check shows the plan and writes nothing; the real run replaces the old copy.
    scene.put_env("ADDED=2\n");
    let restart = |flags: &str| scene.ask(&format!("{} restart --worker 2 {flags}", bin().display()));
    let (code, out) = restart("--closed --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("を上書きする"), "{out}");
    assert_eq!(scene.worker_env(2), Some(format!("TOKEN={MARK}\n")), "--check wrote it");
    seen.push_str(&out);
    let (code, out) = restart("--closed");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("を上書きした"), "{out}");
    assert_eq!(scene.worker_env(2), Some(format!("TOKEN={MARK}\nADDED=2\n")));
    seen.push_str(&out);
    // The same contents are left alone.
    let (code, out) = restart("--new");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("は同じなので変更しなかった"), "{out}");
    seen.push_str(&out);
    sleep(Duration::from_millis(500));
    seen.push_str(&scene.screens());
    assert_eq!(
        seen.matches(MARK).count(),
        0,
        "the marker of the secret value appeared in the output or on the screen"
    );
}

#[test]
fn a_destination_that_git_does_not_ignore_is_not_written_and_the_reason_is_told() {
    let Some(scene) = Scene::new("workers-copy-tracked", LAYOUT, &restart_on_close_settings()) else {
        return;
    };
    scene.put_env("");
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    // Failing example: once wk2 stops ignoring .env, a new value is not written there.
    fs::write(scene.scratch.path.join("wk2/.gitignore"), "other\n").unwrap();
    scene.put_env("ADDED=1\n");
    let (code, out) = scene.ask(&format!("{} restart --worker 2 --closed", bin().display()));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(".env をコピーしなかった: その clone で git がコピー先を無視していない"),
        "{out}"
    );
    assert_eq!(scene.worker_env(2), Some(format!("TOKEN={MARK}\n")));
    assert!(!out.contains(MARK));
    // Passing example: wk3 still ignores it and gets the line.
    let (code, out) = scene.ask(&format!("{} restart --worker 3 --closed", bin().display()));
    assert_eq!(code, 0, "{out}");
    assert_eq!(scene.worker_env(3), Some(format!("TOKEN={MARK}\nADDED=1\n")));
}

#[test]
fn an_empty_list_turns_the_copy_off() {
    let Some(scene) = Scene::new("workers-copy-off", LAYOUT, &copy_settings("worker_copy_files = []\n")) else {
        return;
    };
    scene.put_env("");
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    assert_eq!(numbers(&scene.workers()), ["2", "3"], "{out}");
    assert_eq!(scene.worker_env(2), None);
    assert_eq!(scene.worker_env(3), None);
    assert!(!out.contains(".env"), "{out}");
}

#[test]
fn a_layout_that_names_worker_panes_gets_the_copy_before_tmuxp_opens_them() {
    let Some(scene) = Scene::new("workers-copy-legacy", LEGACY_LAYOUT, &launch_settings(1, 4)) else {
        return;
    };
    scene.put_env("");
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    for number in [2, 3] {
        assert_eq!(scene.worker_env(number), Some(format!("TOKEN={MARK}\n")), "wk{number}");
    }
    assert!(!out.contains(MARK));
}

#[test]
fn start_check_plans_the_copy_and_writes_nothing() {
    let Some(scene) = Scene::new("workers-copy-check", LAYOUT, &launch_settings(2, 4)) else {
        return;
    };
    scene.put_env("");
    let done = scene
        .command(&bin(), &scene.org)
        .args(["start", "--check"])
        .output()
        .expect("start --check");
    let out = format!("{}{}", text(&done.stdout), text(&done.stderr));
    assert_eq!(done.status.code(), Some(0), "{out}");
    assert!(
        out.contains(".env をコピーする。コピー先は clone を用意した後に確認する"),
        "{out}"
    );
    assert!(!scene.scratch.path.join("wk2").exists() && !scene.scratch.path.join("wk3").exists());
    assert!(!out.contains(MARK), "{out}");
}

#[test]
fn the_gitignore_a_new_repository_gets_lets_the_env_be_copied() {
    // The .gitignore that init places (the seed), not a fixture of this table.
    let seed = include_str!("../../../src/agents_harness/template/.gitignore.seed");
    let Some(scene) = Scene::with_gitignore("workers-copy-seed", LAYOUT, &launch_settings(2, 4), seed) else {
        return;
    };
    scene.put_env("");
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    for number in [2, 3] {
        assert_eq!(
            scene.worker_env(number),
            Some(format!("TOKEN={MARK}\n")),
            "wk{number}\n{out}"
        );
    }
    // The files the wiring stops Read of are ignored, and a file to track is not.
    let clone = scene.scratch.path.join("wk2");
    let ignored = |name: &str| {
        Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(["check-ignore", "-q", "--", name])
            .status()
            .unwrap()
            .success()
    };
    for name in [
        ".env",
        ".envrc",
        ".env.local",
        ".env.production.local",
        "sub/.env.local",
        "sub/.env.test.local",
    ] {
        assert!(ignored(name), "{name} is not ignored");
    }
    for name in [".env.example", ".env.sample", "sub/.env.example"] {
        assert!(!ignored(name), "even {name} is ignored");
    }
    assert!(!out.contains(MARK));
}

/// The rows of the `worker_add` and `worker_remove` phases: each appends the phase, the directory it ran in and the Worker's number to a file beside the clones (a file inside the clone would be an uncommitted change that stops `remove`).
/// `break_add` and `break_remove` put `exit 3` before that, so the row fails; `required` is written to the `worker_add` row.
fn phase_settings(min: u32, break_add: bool, required: bool, break_remove: bool) -> String {
    let row = |phase: &str, broken: bool, extra: &str| {
        let fail = if broken { "exit 3; " } else { "" };
        format!(
            "\n[[phase.{phase}]]\nlabel = \"mark\"\ncommand = \"sh\"\nargs = [\"-c\", \"{fail}echo \\\"$HARNESS_PHASE|$PWD|$HARNESS_PHASE_WORKER\\\" >> ../{phase}.mark\"]\n{extra}\n"
        )
    };
    format!(
        "{}{}{}",
        launch_settings(min, 4),
        row("worker_add", break_add, if required { "required = true" } else { "" }),
        row("worker_remove", break_remove, "")
    )
}

#[test]
fn the_phase_commands_run_in_the_workers_clone_when_one_is_added_and_when_one_is_removed() {
    let Some(scene) = Scene::new("workers-phase", LAYOUT, &phase_settings(2, false, false, false)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let marks = |phase: &str| fs::read_to_string(scene.scratch.path.join(format!("{phase}.mark"))).ok();
    let wk4 = fs::canonicalize(&scene.scratch.path).unwrap().join("wk4");
    // `--check` says what would run and runs nothing.
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("フェーズ worker_add が実行するもの") && out.contains("mark: sh"),
        "{out}"
    );
    assert_eq!(marks("worker_add"), None);
    // Passing example: the command ran once, in the new clone, before the pane was opened (the pane is there when `add` ends).
    let (code, out) = scene.harness("add");
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        marks("worker_add"),
        Some(format!("worker_add|{}|4\n", wk4.display())),
        "{out}"
    );
    assert_eq!(numbers(&scene.workers()), ["2", "3", "4"]);
    // The same for removing: it runs after the pane is closed, in the clone that stays.
    scene.all_are("idle");
    let (code, out) = scene.harness("remove --worker 4 --check");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("フェーズ worker_remove が実行するもの"), "{out}");
    assert_eq!(marks("worker_remove"), None);
    let (code, out) = scene.harness("remove --worker 4");
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        marks("worker_remove"),
        Some(format!("worker_remove|{}|4\n", wk4.display())),
        "{out}"
    );
    assert_eq!(numbers(&scene.workers()), ["2", "3"]);
}

#[test]
fn a_required_row_that_fails_keeps_the_pane_from_opening_and_one_that_is_not_required_does_not() {
    // Failing example: the required `worker_add` row fails, so `add` stops, the pane is not opened, and the clone stays.
    let Some(scene) = Scene::new("workers-phase-required", LAYOUT, &phase_settings(2, true, true, false)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let (code, out) = scene.harness("add");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("required の行 mark が失敗した") && out.contains("ペインを開かない"),
        "{out}"
    );
    assert_eq!(numbers(&scene.workers()), ["2", "3"]);
    assert!(scene.scratch.path.join("wk4").is_dir());
    // Passing example: the same failure without `required` warns, and the pane opens.
    let Some(scene) = Scene::new("workers-phase-optional", LAYOUT, &phase_settings(2, true, false, true)) else {
        return;
    };
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let (code, out) = scene.harness("add");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("mark が失敗した: 終了コード 3"), "{out}");
    assert_eq!(numbers(&scene.workers()), ["2", "3", "4"]);
    // The `worker_remove` row fails too, and it is not required: the removal goes through with the exit code 0 and a warning.
    scene.all_are("idle");
    let (code, out) = scene.harness("remove --worker 4");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("mark が失敗した: 終了コード 3"), "{out}");
    assert_eq!(numbers(&scene.workers()), ["2", "3"]);
}

/// What `claude --cloud` prints when it made a session: fake values.
const CLOUD_PRINTS: &str = "Created cloud session: wk-cloud\nView: https://claude.ai/code/session_FAKE01?from=cli\nResume with: claude --teleport session_FAKE01\n";

impl Scene {
    /// Makes the clone one that a cloud Worker can be added to: an origin on GitHub, which the mock of `gh` reads.
    fn on_github(&self) {
        common::write_exec(&self.scratch.path.join("bin/gh"), "#!/bin/sh\nexit 0\n");
        git(
            &self.org,
            &["remote", "set-url", "origin", "https://github.com/example/demo.git"],
        );
    }

    fn cloud_answers(&self, printed: &str, code: i32) {
        write(&self.scratch.path, "cloud-out", printed);
        write(&self.scratch.path, "cloud-rc", &code.to_string());
    }

    /// How many sessions the mock was asked to start.
    fn cloud_starts(&self) -> usize {
        fs::read_to_string(self.scratch.path.join("cloud-args"))
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "--cloud")
            .count()
    }
}

/// The settings with a maximum of cloud Workers, committed: `workers` does not run on settings that differ from HEAD.
fn allow_cloud_with(scene: &Scene, max: u32, more: &str) {
    write(
        &scene.org,
        ".config/agent-harness.toml",
        &format!("{}max_cloud_workers = {max}\n{more}", launch_settings(1, 2)),
    );
    git_as(
        &scene.org,
        "probe",
        &["commit", "-q", "-m", "cloud", "--", ".config/agent-harness.toml"],
    );
}

// Cloud Workers are counted apart from the Workers of this machine: at the maximum of one kind the other is still added. Failing and passing examples in pairs:
// no setting ⇔ a maximum of 1, a second add ⇔ an add after remove, a `claude` that fails or prints no address ⇔ one that prints it.
#[test]
fn a_cloud_worker_is_started_once_recorded_and_forgotten() {
    let Some(scene) = Scene::new("workers-cloud", LAYOUT, &launch_settings(1, 2)) else {
        return;
    };
    scene.cloud_answers(CLOUD_PRINTS, 0);
    // `start` makes the clone of Worker 2 from origin, so origin becomes one on GitHub only after it.
    let (code, out) = scene.start();
    assert_eq!(code, 0, "{out}");
    scene.on_github();
    let (_, before) = scene.list_until("Worker 2:");

    // Without the setting: the reason and exit code 1, and the list is as before.
    let (code, out) = scene.harness("add --cloud --check");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("max_cloud_workers が 0"), "{out}");
    let (_, list) = scene.harness("list");
    assert!(!list.contains("クラウド"), "{list}");
    assert_eq!(list.lines().next(), before.lines().next(), "{list}");

    allow_cloud_with(&scene, 1, "");
    // An origin that is not on GitHub has no pull request, so no session is started.
    let local = scene.scratch.path.join("origin.git").display().to_string();
    git(&scene.org, &["remote", "set-url", "origin", &local]);
    let (code, out) = scene.harness("add --cloud --check");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("GitHub"), "{out}");
    scene.on_github();
    // Signed in, but not to claude.ai.
    write(
        &scene.scratch.path,
        "auth",
        r#"{"loggedIn": true, "authMethod": "apiKey"}"#,
    );
    let (code, out) = scene.harness("add --cloud");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("claude.ai にログインしていない"), "{out}");
    fs::remove_file(scene.scratch.path.join("auth")).unwrap();
    // The push flow has no pull request.
    allow_cloud_with(&scene, 1, "[tasks]\nflow = \"push\"\n");
    let (code, out) = scene.harness("add --cloud");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("PR の形だけ"), "{out}");
    assert_eq!(scene.cloud_starts(), 0, "{out}");
    allow_cloud_with(&scene, 1, "");
    let (code, out) = scene.harness("add --cloud --check");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("cloud-1") && out.contains(".agents/harness/prompts/worker.md"),
        "{out}"
    );
    assert_eq!(scene.cloud_starts(), 0, "{out}");

    // `claude` that fails, and one that prints no address: nothing is recorded, and what it printed is said.
    for (printed, rc) in [(CLOUD_PRINTS, 1), ("Something else happened\n", 0)] {
        scene.cloud_answers(printed, rc);
        let (code, out) = scene.harness("add --cloud");
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(printed.lines().next().unwrap()), "{out}");
        assert!(!scene.harness("list").1.contains("Worker cloud-1"));
    }

    // The machine has its maximum of Workers (2), which does not count here.
    git(&scene.org, &["remote", "set-url", "origin", &local]);
    let (code, out) = scene.harness("add");
    assert_eq!(code, 0, "{out}");
    scene.on_github();
    scene.cloud_answers(CLOUD_PRINTS, 0);
    let (code, out) = scene.harness("add --cloud");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("https://claude.ai/code/session_FAKE01"), "{out}");
    assert_eq!(scene.cloud_starts(), 3, "{out}");
    let args = fs::read_to_string(scene.scratch.path.join("cloud-args")).unwrap();
    assert!(args.contains("--name\nwk-cloud-1\n--model\nsonnet\n"), "{args}");
    assert_eq!(
        fs::read_to_string(scene.scratch.path.join("cloud-tty"))
            .unwrap()
            .lines()
            .count(),
        3
    );

    let (_, list) = scene.harness("list");
    assert!(list.contains("クラウドの Worker: 今 1 個（最大 1）"), "{list}");
    assert!(
        list.contains("Worker cloud-1: クラウドのセッション・担当なし・https://claude.ai/code/session_FAKE01"),
        "{list}"
    );
    let (code, out) = scene.harness("add --cloud");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("max_cloud_workers = 1"), "{out}");
    assert_eq!(scene.cloud_starts(), 3, "{out}");

    let (code, out) = scene.harness("remove --worker cloud-1 --check");
    assert_eq!(code, 0, "{out}");
    assert!(scene.harness("list").1.contains("Worker cloud-1"));
    let (code, out) = scene.harness("remove --worker cloud-1");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("セッションそのものは残る") && out.contains("session_FAKE01"),
        "{out}"
    );
    assert!(!scene.harness("list").1.contains("Worker cloud-1"));
    let (code, out) = scene.harness("remove --worker cloud-1");
    assert_eq!(code, 1, "{out}");

    // With the cloud Worker added again, the maximum of the machine is judged from its panes alone.
    let (code, out) = scene.harness("add --cloud");
    assert_eq!(code, 0, "{out}");
    scene.all_are("idle");
    let (code, out) = scene.harness("remove --worker 3");
    assert_eq!(code, 0, "{out}");
    git(&scene.org, &["remote", "set-url", "origin", &local]);
    let (code, out) = scene.harness("add --check");
    assert_eq!(code, 0, "{out}");
}
