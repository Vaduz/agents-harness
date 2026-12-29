//! The decision table of `harness stop`: failing and passing examples in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The keys and the waits are covered by the crate's unit tests against a scripted tmux. Here, in a temporary directory, a throwaway tmux server (a separate socket via `-S`) runs an Organizer clone with its origin,
//! a Worker clone, and mock agents named `claude` (a script that leaves on `Ctrl-C`; the Organizer's mock also runs the commands put in `cmd`, so that `harness stop` can be typed from inside its pane; a stubborn one
//! ignores `Ctrl-C`). The sessions that `harness sessions` reads are records written by the test. The user's tmux servers are never touched. The machine's tmux is used, and the table says so and passes when it is absent.

mod common;
#[path = "stop/unanswered.rs"]
mod unanswered;

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::scene::{self, SceneCore};
use common::watchdog::{self, Mocks, note_panes, watch};
use common::{EVENT_LIMIT, Scratch, bin, git, git_as, text, write};

/// The mock agent. `claude` starts it with the name `claude` as its argv[0], the shape of the real process (`LAUNCHER`). With `MOCK_ASK` it runs the commands put in `$MOCK_DIR/cmd` (output to `out`, exit code to `rc`, written aside and renamed so that a reader never sees half of it) and waits;
/// otherwise it only waits. It leaves on `Ctrl-C` (SIGINT), except with `STUBBORN`, which ignores it.
const MOCK: &str = r#"if [ -n "$STUBBORN" ]; then trap '' INT; else trap 'exit 0' INT; fi
while true; do
  if [ -n "$MOCK_ASK" ] && [ -f "$MOCK_DIR/cmd" ]; then
    c=$(cat "$MOCK_DIR/cmd"); rm -f "$MOCK_DIR/cmd"
    sh -c "$c" > "$MOCK_DIR/out" 2>&1; echo $? > "$MOCK_DIR/rc.tmp"; mv "$MOCK_DIR/rc.tmp" "$MOCK_DIR/rc"
  fi
  sleep 0.1
done
"#;

const LAUNCHER: &str = "#!/bin/bash\nexec -a claude /bin/bash \"$(dirname \"$0\")/mock.sh\" \"$@\"\n";

const LAYOUT: &str = "session_name: ${AGENT_REPO_NAME}\nstart_directory: ${AGENT_REPO_ROOT}\n\nwindows:\n  - window_name: organizer\n    panes:\n      - sleep 1\n";

/// A throwaway tmux server with a session named like the Organizer's clone `wk` (`<scratch>/wk`): the Organizer's pane, a Worker's pane (clone `wk2`), and a pane with no agent (the watch). Killed on drop.
struct Scene {
    /// The scratch directory, the PATH, the watchdog's lifeline (None attaches no watchdog, which only the table of the leftovers uses as its failing example), and the reads of the server. Reached through `Deref`.
    core: SceneCore,
    org: PathBuf,
    worker: PathBuf,
}

impl Deref for Scene {
    type Target = SceneCore;
    fn deref(&self) -> &SceneCore {
        &self.core
    }
}

impl Scene {
    /// None (with a line saying so) if tmux is absent. `asker_role` is the `AGENT_ROLE` of the Organizer's mock (the pane `harness stop` is typed in), and `stubborn` makes the Worker's mock ignore `Ctrl-C`.
    fn new(label: &str, asker_role: &str, stubborn: bool) -> Option<Scene> {
        Scene::build(label, asker_role, stubborn, true)
    }

    /// `new`, with the choice of whether the watchdog is attached.
    fn build(label: &str, asker_role: &str, stubborn: bool, watched: bool) -> Option<Scene> {
        if !have_tmux() {
            eprintln!("no tmux, so the real run of stop ({label}) is not run");
            return None;
        }
        let scratch = Scratch::new(label);
        // The watchdog is attached before the server is started.
        let lifeline = watched.then(|| watch(&scratch.path.join("sock"), &scratch.path, Mocks::InPanes));
        let base = scratch.path.clone();
        common::write_exec(&base.join("bin/claude"), LAUNCHER);
        common::write_exec(&base.join("bin/mock.sh"), MOCK);
        let (origin, org) = scene::origin_and_clone(&base);
        write(&org, ".config/tmuxp.yaml", LAYOUT);
        scene::publish(&org);
        let worker = base.join("wk2");
        scene::clone_to(&base, &origin, &worker);
        let path = scene::path_with_mocks(&base);
        let scene = Scene {
            core: SceneCore::new(scratch, path, lifeline, &[]),
            org,
            worker,
        };
        scene.open_session(asker_role, stubborn);
        Some(scene)
    }

    /// Opens the session: a shell in each pane, into which the launch line is typed, as the launcher does.
    fn open_session(&self, asker_role: &str, stubborn: bool) {
        let org = self.org.display().to_string();
        let worker = self.worker.display().to_string();
        self.tmux(&[
            "new-session",
            "-d",
            "-s",
            "wk",
            "-n",
            "organizer",
            "-x",
            "160",
            "-y",
            "40",
            "-c",
            &org,
        ]);
        let asker = format!("AGENT_ROLE={asker_role} MOCK_ASK=1 claude");
        self.tmux(&["send-keys", "-t", "wk:organizer", "-l", &asker]);
        self.tmux(&["send-keys", "-t", "wk:organizer", "Enter"]);
        self.tmux(&["new-window", "-t", "wk:", "-n", "workers", "-c", &worker]);
        self.tmux(&["set-option", "-p", "-t", "wk:workers", "@agents-harness-worker", "2"]);
        let line = if stubborn {
            "STUBBORN=1 AGENT_ROLE=worker claude"
        } else {
            "AGENT_ROLE=worker claude"
        };
        self.tmux(&["send-keys", "-t", "wk:workers", "-l", line]);
        self.tmux(&["send-keys", "-t", "wk:workers", "Enter"]);
        self.tmux(&["new-window", "-t", "wk:", "-n", "watch", "-c", &org]);
        self.tmux(&["send-keys", "-t", "wk:watch", "-l", "sleep 100000"]);
        self.tmux(&["send-keys", "-t", "wk:watch", "Enter"]);
        // `harness stop` closes the session, also when the Organizer's mock is the one that asks for it; what the panes left running is ended with the rest.
        note_panes(&self.sock(), &self.scratch.path);
    }

    /// The pid of the mock below `pane` (its argv[0] is `claude`). Waits, for up to `EVENT_LIMIT`, for the mock to be running.
    fn agent_pid(&self, pane: &str) -> u32 {
        self.core.agent_pid(pane).parse().expect("pid")
    }

    /// Writes the record that `harness sessions` reads for the mock below `pane`, with the status given.
    fn record(&self, pane: &str, status: &str) -> u32 {
        let pid = self.agent_pid(pane);
        let ticks = scene::proc_start_ticks(pid);
        let cwd = fs::read_link(format!("/proc/{pid}/cwd")).unwrap();
        let body = format!(
            "{{\"pid\":{pid},\"sessionId\":\"s-{pid}\",\"cwd\":\"{}\",\"startedAt\":1,\"procStart\":\"{ticks}\",\"version\":\"2.1.0\",\"kind\":\"interactive\",\"entrypoint\":\"cli\",\"name\":\"n\",\"updatedAt\":1,\"status\":\"{status}\",\"statusUpdatedAt\":1}}",
            cwd.display()
        );
        write(&self.scratch.path, &format!(".claude/sessions/{pid}.json"), &body);
        pid
    }

    /// Writes `status` for both mocks and gives their pids (the Organizer's, the Worker's).
    fn all_are(&self, status: &str) -> (u32, u32) {
        (self.record("wk:organizer", status), self.record("wk:workers", status))
    }

    fn session_exists(&self) -> bool {
        self.tmux(&["has-session", "-t", "=wk"]).0
    }

    /// `harness stop -S <sock> <args>` typed in a terminal outside the session, in the Organizer's clone. Returns the exit code and the output.
    fn stop(&self, args: &[&str]) -> (i32, String) {
        // The session is closed by the command, and the server then no longer lists its panes.
        note_panes(&self.sock(), &self.scratch.path);
        let done = self
            .command(&bin(), &self.org)
            .args(["stop", "-S"])
            .arg(self.sock())
            .args(args)
            .output()
            .expect("stop");
        (
            done.status.code().unwrap_or(-1),
            format!("{}{}", text(&done.stdout), text(&done.stderr)),
        )
    }

    /// `harness stop <args>` typed by the Organizer's mock, in its pane. Returns the exit code and the output.
    fn stop_inside(&self, args: &str) -> (i32, String) {
        let dir = &self.scratch.path;
        let _ = fs::remove_file(dir.join("rc"));
        crate::common::write_whole(&dir.join("cmd"), format!("{} stop {args}", bin().display()));
        let deadline = Instant::now() + EVENT_LIMIT;
        while Instant::now() < deadline {
            if let Ok(code) = fs::read_to_string(dir.join("rc")) {
                let out = fs::read_to_string(dir.join("out")).unwrap_or_default();
                return (code.trim().parse().expect("rc is a number"), out);
            }
            sleep(Duration::from_millis(100));
        }
        panic!(
            "the mock claude does not answer: {}",
            self.tmux(&["capture-pane", "-p", "-t", "wk:organizer"]).1.trim()
        );
    }
}

/// Whether the machine has tmux.
fn have_tmux() -> bool {
    Command::new("tmux")
        .arg("-V")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
        && fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z "))
}

/// Waits until `done` holds, for up to `EVENT_LIMIT`.
fn until(done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + EVENT_LIMIT;
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        sleep(Duration::from_millis(200));
    }
    done()
}

#[test]
fn a_busy_agent_or_an_unsaved_clone_stops_it_and_force_goes_past_them() {
    let Some(scene) = Scene::new("stop-held", "organizer", false) else {
        return;
    };
    // Failing example: a Worker that is busy. Nothing is done, and --check says so too.
    let (organizer, worker) = scene.all_are("idle");
    scene.record("wk:workers", "busy");
    let (code, out) = scene.stop(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("busy") && out.contains("--force"), "{out}");
    assert_eq!(scene.stop(&["--check"]).0, 1);
    assert!(alive(organizer) && alive(worker) && scene.session_exists());
    // Failing example: a Worker clone with a change that is not committed.
    scene.record("wk:workers", "idle");
    // The setting that hides untracked files from `git status` does not hide them from the check.
    git(&scene.worker, &["config", "status.showUntrackedFiles", "no"]);
    fs::write(scene.worker.join("note.md"), "x\n").unwrap();
    let (code, out) = scene.stop(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("commit していない変更") && out.contains("wk2"), "{out}");
    assert!(alive(organizer) && alive(worker) && scene.session_exists());
    // Failing example: a commit that is on no remote.
    git(&scene.worker, &["add", "--", "note.md"]);
    git_as(&scene.worker, "probe", &["commit", "-q", "-m", "work", "--", "note.md"]);
    let (code, out) = scene.stop(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("どの remote にも無い commit"), "{out}");
    assert!(alive(organizer) && alive(worker) && scene.session_exists());
    // Passing example: --force goes past both, the agents end, the session is closed, and the clone and its commit stay.
    let (code, out) = scene.stop(&["--force"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("--force なので"), "{out}");
    assert!(
        until(|| !alive(organizer) && !alive(worker) && !scene.session_exists()),
        "{out}"
    );
    assert!(scene.worker.join("note.md").is_file());
}

#[test]
fn idle_agents_in_clean_clones_end_and_the_session_is_closed() {
    let Some(scene) = Scene::new("stop-clean", "organizer", false) else {
        return;
    };
    let (organizer, worker) = scene.all_are("idle");
    // A clean clone is not held back with the setting that hides untracked files, either.
    git(&scene.worker, &["config", "status.showUntrackedFiles", "no"]);
    // --check does nothing.
    let (code, out) = scene.stop(&["--check"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("--check なので何もしていない") && out.contains("ペイン 3 個"),
        "{out}"
    );
    assert!(alive(organizer) && alive(worker) && scene.session_exists());
    // Passing example: nothing holds it back.
    let (code, out) = scene.stop(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(
        until(|| !alive(organizer) && !alive(worker) && !scene.session_exists()),
        "{out}"
    );
    // The session is gone, so a second one says so and does nothing.
    let (code, out) = scene.stop(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("セッション wk が無い"), "{out}");
}

#[test]
fn typed_in_the_organizers_pane_it_ends_the_others_first_and_itself_last() {
    let Some(scene) = Scene::new("stop-inside", "organizer", false) else {
        return;
    };
    let (organizer, worker) = scene.all_are("idle");
    let (code, out) = scene.stop_inside("");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("このペインの claude の終了は tmux サーバに渡した"),
        "{out}"
    );
    // When the command returns, the others have ended and this pane has not (the tmux server does it later).
    assert!(!alive(worker), "{out}");
    assert!(alive(organizer), "{out}");
    assert!(scene.session_exists());
    // Then the pane ends, and the session is closed.
    assert!(until(|| !alive(organizer) && !scene.session_exists()), "{out}");
}

#[test]
fn a_worker_pane_does_not_close_the_session_also_when_the_server_is_named_with_a_flag() {
    let Some(scene) = Scene::new("stop-worker", "worker", false) else {
        return;
    };
    let (organizer, worker) = scene.all_are("idle");
    let (code, out) = scene.stop_inside(&format!("-S {}", scene.sock().display()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("organizer"), "{out}");
    assert!(alive(organizer) && alive(worker) && scene.session_exists());
}

// The role of the side that typed it is read the way `restart` and `workers` read it (`tmux_server::current_role`): a value that is not UTF-8 is read by replacing it, so the refusal shows the replaced text and not the word for "absent".
// Both a role that is absent and one that is not UTF-8 refuse; only the shown word differs.
#[test]
fn a_role_that_is_not_utf8_refuses_and_shows_the_replaced_text() {
    let Some(scene) = Scene::new("stop-role-bytes", "\"$(printf '\\377')\"", false) else {
        return;
    };
    let (organizer, worker) = scene.all_are("idle");
    let (code, out) = scene.stop_inside(&format!("-S {}", scene.sock().display()));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("このペインの役割は \u{fffd} なので stop できない。organizer のペインか、セッションの外のターミナルで実行する"),
        "{out}"
    );
    assert!(alive(organizer) && alive(worker) && scene.session_exists());
}

#[test]
fn an_agent_that_does_not_end_is_left_with_the_session_and_nothing_is_killed() {
    let Some(scene) = Scene::new("stop-stubborn", "organizer", true) else {
        return;
    };
    let (organizer, worker) = scene.all_are("idle");
    let (code, out) = scene.stop(&[]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("終了しないエージェント") && out.contains("何も kill せず"),
        "{out}"
    );
    // The agent that ended is gone, the one that did not is still there, and so is the session.
    assert!(!alive(organizer), "{out}");
    assert!(alive(worker) && scene.session_exists(), "{out}");
}

// --- Cleaning up when a decision table ends midway ------------------------------------------------

/// The variable that gives the file in which the stand-in for a table that ends midway (`held_scene`) writes the directory of its scene. If unset, `held_scene` does nothing.
const HELD: &str = "AGENTS_HARNESS_STOP_HELD";
/// If set, `held_scene` attaches no watchdog (cleanup by drop only, the shape before the watchdog).
const HELD_BARE: &str = "AGENTS_HARNESS_STOP_HELD_BARE";

/// The stand-in for a table that ends midway: opens a scene (with the stubborn Worker, the mock that outlives `Ctrl-C`), writes the directory to the file `HELD` names once both mocks run, and waits to be killed. Run only
/// by `leftovers_after_kill`, as another process.
#[test]
#[ignore = "run by leftovers_after_kill as another process"]
fn held_scene() {
    let Ok(file) = std::env::var(HELD) else {
        return;
    };
    let Some(scene) = Scene::build("stop-held-kill", "organizer", true, std::env::var(HELD_BARE).is_err()) else {
        return;
    };
    scene.all_are("idle");
    fs::write(&file, scene.scratch.path.display().to_string()).unwrap();
    sleep(Duration::from_secs(300));
}

/// The processes that have `dir` in their command line (the throwaway server and the mocks do).
fn holders(dir: &Path) -> Vec<String> {
    let listed = Command::new("ps").args(["-eo", "pid=,args="]).output().expect("ps");
    let needle = dir.display().to_string();
    text(&listed.stdout)
        .lines()
        .filter(|line| line.contains(&needle))
        .map(|line| line.trim().to_string())
        .collect()
}

#[test]
fn leftovers_after_kill() {
    if Command::new("tmux").arg("-V").output().is_err() {
        eprintln!("no tmux, so the pair for cleanup when the decision table ends midway is not run");
        return;
    }
    let scratch = Scratch::new("stop-held");
    // (description, whether the watchdog is attached).
    let rows = [
        (
            "failing example: the form that cleans up only by drop, stopped by SIGKILL",
            false,
        ),
        ("passing example: the form with a watchdog, stopped by SIGKILL", true),
    ];
    std::thread::scope(|scope| {
        for (index, (label, watched)) in rows.into_iter().enumerate() {
            let base = scratch.path.as_path();
            scope.spawn(move || {
                let file = base.join(format!("held-{index}.dir"));
                let log = base.join(format!("held-{index}.log"));
                let filter = watchdog::exact_name(module_path!(), "held_scene");
                let mut held = watchdog::spawn_stand_in(&filter, HELD, &file, HELD_BARE, watched, &log, false);
                watchdog::wait_stand_in(
                    &mut held,
                    || file.exists() && !fs::read_to_string(&file).unwrap_or_default().is_empty(),
                    || format!("{label}: the scene does not open"),
                );
                let dir = PathBuf::from(fs::read_to_string(&file).unwrap());
                // A watchdog of the table's own, which ends what the failing example leaves, also when an assertion fails on the way.
                let backstop = watch(&dir.join("sock"), &dir, Mocks::InPanes);
                let before = holders(&dir);
                assert!(
                    before.iter().any(|line| line.contains("tmux -S "))
                        && before.iter().any(|line| line.contains("mock.sh")),
                    "{label}: the server and the mock are not all present: {before:?}"
                );
                held.kill().unwrap();
                held.wait().unwrap();
                if watched {
                    watchdog::assert_cleaned_by_watchdog(label, &dir, holders);
                } else {
                    // Failing example: the server and the stubborn mock are still there after 3 seconds. The table's own watchdog stops them.
                    sleep(watchdog::RESIDUE_WAIT);
                    let left = holders(&dir);
                    drop(backstop);
                    assert!(
                        left.iter().any(|line| line.contains("tmux -S "))
                            && left.iter().any(|line| line.contains("mock.sh")),
                        "{label}: what should remain does not remain: {left:?}"
                    );
                    assert!(
                        watchdog::settle(&dir, holders).is_empty(),
                        "{label}: still left after the teardown"
                    );
                }
            });
        }
    });
}
