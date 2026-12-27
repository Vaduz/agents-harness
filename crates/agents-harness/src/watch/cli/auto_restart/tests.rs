use super::*;
use crate::tempdir::TempDir;
use crate::test_support::{session_row, tool_row};
use crate::watch::cli::session_actions::Outcome;
use crate::watch::core::section::Update;
use crate::watch::core::types::event::WatchEvent;
use crate::watch::core::types::session::AgentSessionRow;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=a@b", "-c", "user.name=x"])
        .args(args)
        .output()
        .expect("git");
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// A repository with one commit at `dir`.
fn repository(dir: &Path, content: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q"]);
    std::fs::write(dir.join("f"), content).unwrap();
    git(dir, &["add", "f"]);
    git(dir, &["commit", "-q", "-m", content]);
    dir.canonicalize().unwrap()
}

fn clone_of(from: &Path, to: &Path) -> PathBuf {
    let done = Command::new("git")
        .args(["clone", "-q"])
        .arg(from)
        .arg(to)
        .output()
        .expect("git");
    assert!(done.status.success());
    to.canonicalize().unwrap()
}

fn work(root: &Path) -> Work {
    let (sender, _receiver) = mpsc::channel();
    Work {
        root: root.to_path_buf(),
        shared: Arc::new(Mutex::new(Shared::default())),
        emit: emit_to(&sender, now_ms),
        versions: Vec::new(),
        outside: outside(),
    }
}

/// Answers that read nothing and restart nothing: a test replaces the ones it is about.
fn outside() -> Outside {
    Outside {
        read: || Ok(Vec::new()),
        screen: |_| None,
        start_command: |_| Ok(None),
        width: |_| None,
        argv: |_| Vec::new(),
        restart: |_| Outcome {
            ok: false,
            steps: Vec::new(),
        },
    }
}

#[test]
fn only_the_clone_of_the_watch_and_the_worker_clones_of_the_same_repository_are_in_scope() {
    let dir = TempDir::new("auto-restart-scope-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let worker = clone_of(&root, &dir.path.join("app2"));
    // The same name and a number, but another repository: the first commit differs. A clone of this repository under a name that is not `<name><number>`: the name differs.
    let other_repository = repository(&dir.path.join("app3"), "two");
    let other_name = clone_of(&root, &dir.path.join("app-copy"));
    let unrelated = repository(&dir.path.join("elsewhere"), "three");
    let work = work(&root);
    let inside = |path: &Path| work.in_repository(&path.display().to_string());
    assert!(inside(&root));
    assert!(inside(&worker));
    assert!(!inside(&other_repository));
    assert!(!inside(&other_name));
    assert!(!inside(&unrelated));
    // A directory below a clone counts as that clone; a directory that is not a git tree counts as none.
    std::fs::create_dir_all(worker.join("sub")).unwrap();
    assert!(inside(&worker.join("sub")));
    assert!(!inside(&dir.path));
}

fn idle_behind(pid: u32, cwd: &Path) -> AgentSessionRow {
    let mut row = session_row();
    row.pid = pid;
    row.agent = "claude".to_string();
    row.status = crate::session_status::Status::Idle;
    row.idle_seconds = Some(MIN_IDLE_SECONDS);
    row.version = Some("2.1.317".to_string());
    row.session_id = Some(format!("conversation-{pid}"));
    row.cwd = cwd.display().to_string();
    row
}

fn panel(rows: Vec<AgentSessionRow>) -> WatchPanel {
    let mut panel = WatchPanel::empty(0, 0, None);
    panel.sessions = Some(rows);
    panel.versions = vec![tool_row("claude", Some("2.1.318"), Some("2.1.318"))];
    panel
}

fn events(receiver: &Receiver<Update>) -> Vec<WatchEvent> {
    let mut found = Vec::new();
    while let Ok(update) = receiver.recv_timeout(Duration::from_millis(300)) {
        if let Update::Event(event) = update {
            found.push(event);
        }
    }
    found
}

fn wait_done(restart: &AutoRestart) {
    let began = Instant::now();
    while restart.is_running() && began.elapsed() < crate::test_support::EVENT_LIMIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!restart.is_running());
}

#[test]
fn the_pass_does_nothing_when_off_busy_or_the_sessions_are_unread_and_nothing_is_said() {
    let dir = TempDir::new("auto-restart-pass-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let (sender, receiver) = mpsc::channel();
    let rows = panel(vec![idle_behind(7, &root)]);
    // Failing examples: off, busy, and sessions not read yet.
    let mut off = AutoRestart::new(false, &root, sender.clone()).with_outside(outside());
    assert!(!off.pass(&rows, 0, false));
    let mut on = AutoRestart::new(true, &root, sender.clone()).with_outside(outside());
    assert!(!on.pass(&rows, 0, true));
    let mut unread = rows.clone();
    unread.sessions = None;
    assert!(!on.pass(&unread, 0, false));
    // Passing example: the same panel, on and not busy, starts the pass.
    assert!(on.pass(&rows, 0, false));
    wait_done(&on);
    assert!(events(&receiver).is_empty());
}

#[test]
fn a_session_of_another_repository_is_settled_without_a_word_and_never_looked_at_again() {
    let dir = TempDir::new("auto-restart-other-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let other = repository(&dir.path.join("elsewhere"), "two");
    let (sender, receiver) = mpsc::channel();
    let mut restart = AutoRestart::new(true, &root, sender).with_outside(outside());
    let rows = panel(vec![idle_behind(7, &other)]);
    assert!(restart.pass(&rows, 0, false));
    wait_done(&restart);
    assert!(events(&receiver).is_empty());
    // The decision is final for this installed version, so the next pass finds nothing to do.
    assert!(!restart.pass(&rows, 1, false));
}

#[test]
fn a_session_in_scope_but_not_in_a_pane_is_held_with_its_reason_said_once_and_looked_at_again_later() {
    let dir = TempDir::new("auto-restart-nopane-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let (sender, receiver) = mpsc::channel();
    let mut restart = AutoRestart::new(true, &root, sender).with_outside(outside());
    // The fresh read must still show the session, or nothing is done to it: a session that has gone is left alone.
    let rows = panel(vec![idle_behind(7, &root)]);
    assert!(restart.pass(&rows, 0, false));
    wait_done(&restart);
    assert!(events(&receiver).is_empty());
    // With the session in the fresh read and no pane, the reason is said, once.
    restart.outside.read = || Ok(vec![idle_behind(7, &PathBuf::from("/"))]);
    let pane_less = rows.clone();
    // Failing example: asked again before the wait is over, it does nothing.
    let base = now_ms();
    let mut said = Vec::new();
    let mut started = Vec::new();
    for later in [0, super::RETRY_AFTER_MS / 2, 2 * super::RETRY_AFTER_MS] {
        let begun = restart.pass(&pane_less, base + later, false);
        if begun {
            wait_done(&restart);
        }
        started.push(begun);
        said.extend(events(&receiver));
    }
    // Looked at on the first ask, not within the wait, and again once the wait is over.
    assert_eq!(started, [true, false, true]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].text.contains("pid 7"), "{:?}", said[0].text);
    // It is held, not settled: it comes round again after the wait.
    assert!(restart.pass(&pane_less, base + 4 * super::RETRY_AFTER_MS, false));
    wait_done(&restart);
}

static RESTARTED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn restart_fails_for_7_and_succeeds_for_8(row: &AgentSessionRow) -> Outcome {
    RESTARTED.lock().unwrap().push(row.pid);
    Outcome {
        ok: row.pid == 8,
        steps: Vec::new(),
    }
}

/// A session with a role, in a pane, that is behind: the restart does not need to read its argv.
fn worker_behind(pid: u32, cwd: &Path) -> AgentSessionRow {
    let mut row = idle_behind(pid, cwd);
    row.role = Some("worker".to_string());
    row.pane = Some(format!("%{pid}"));
    row.restartable = true;
    row
}

static OWN_PANE_RESTARTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A session in a pane that is its own command is held, as one in no pane is: stopping it would close the pane. Passing example: the same session under a shell is restarted (`a_session_is_restarted_once_per_installed_version_...`).
#[test]
fn a_session_whose_pane_would_close_with_it_is_held_and_not_restarted() {
    let dir = TempDir::new("auto-restart-own-pane-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let (sender, receiver) = mpsc::channel();
    let mut restart = AutoRestart::new(true, &root, sender).with_outside(Outside {
        read: || {
            let mut row = worker_behind(7, Path::new("/"));
            row.restartable = false;
            Ok(vec![row])
        },
        screen: |_| Some("────────────\n❯\n────────────\n".to_string()),
        start_command: |_| Ok(None),
        width: |_| None,
        argv: |_| Vec::new(),
        restart: |row| {
            OWN_PANE_RESTARTS.lock().unwrap().push(row.pid);
            Outcome {
                ok: true,
                steps: Vec::new(),
            }
        },
    });
    assert!(restart.pass(&panel(vec![worker_behind(7, &root)]), 0, false));
    wait_done(&restart);
    let said = events(&receiver);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].text.contains("pid 7"), "{:?}", said[0].text);
    assert!(OWN_PANE_RESTARTS.lock().unwrap().is_empty());
}

#[test]
fn a_session_is_restarted_once_per_installed_version_whether_the_restart_failed_or_the_session_still_reads_old() {
    let dir = TempDir::new("auto-restart-once-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    // The fresh read returns the same rows, as a session that is still behind after a restart does. The scope is read from the panel's row, so the fresh read's folder does not matter.
    let (sender, receiver) = mpsc::channel();
    let mut restart = AutoRestart::new(true, &root, sender).with_outside(Outside {
        read: || Ok(vec![worker_behind(7, Path::new("/")), worker_behind(8, Path::new("/"))]),
        screen: |_| Some("────────────\n❯\n────────────\n".to_string()),
        start_command: |_| Ok(None),
        width: |_| None,
        argv: |_| Vec::new(),
        restart: restart_fails_for_7_and_succeeds_for_8,
    });
    let table = panel(vec![worker_behind(7, &root), worker_behind(8, &root)]);
    // Passing example: the first pass restarts each of them, and says so.
    assert!(restart.pass(&table, 0, false));
    wait_done(&restart);
    let said = events(&receiver);
    assert_eq!(*RESTARTED.lock().unwrap(), [7, 8], "{said:?}");
    assert_eq!(said.len(), 2);
    // Failing examples: later passes find nothing to do, for the one whose restart failed (7) and for the one that went through but still reads old (8).
    assert!(!restart.pass(&table, 10 * super::RETRY_AFTER_MS, false));
    assert_eq!(*RESTARTED.lock().unwrap(), [7, 8]);
}

static LAUNCHING_RESTARTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// A session whose pane was started with the agent's own line (the form measured in a pane of a downstream repository) is held with its reason said once, and looked at again after the wait: the pane may be rebuilt by then. It is not settled,
/// and the restart is not called. Passing example: the same session in a pane with no start command is restarted (`a_session_is_restarted_once_per_installed_version_...`).
#[test]
fn a_session_in_a_pane_started_with_the_agents_line_is_held_with_its_reason_and_not_restarted() {
    let dir = TempDir::new("auto-restart-start-command-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let (sender, receiver) = mpsc::channel();
    let mut restart = AutoRestart::new(true, &root, sender).with_outside(Outside {
        read: || Ok(vec![worker_behind(7, Path::new("/"))]),
        screen: |_| Some("────────────\n❯\n────────────\n".to_string()),
        start_command: |_| Ok(Some(r#"zsh -ic "claude -r conversation-7; exec zsh""#.to_string())),
        width: |_| None,
        argv: |_| Vec::new(),
        restart: |row| {
            LAUNCHING_RESTARTS.lock().unwrap().push(row.pid);
            Outcome {
                ok: true,
                steps: Vec::new(),
            }
        },
    });
    let table = panel(vec![worker_behind(7, &root)]);
    let base = now_ms();
    let mut said = Vec::new();
    let mut started = Vec::new();
    for later in [0, super::RETRY_AFTER_MS / 2, 2 * super::RETRY_AFTER_MS] {
        let begun = restart.pass(&table, base + later, false);
        if begun {
            wait_done(&restart);
        }
        started.push(begun);
        said.extend(events(&receiver));
    }
    assert_eq!(started, [true, false, true]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].text.contains("pid 7")
            && said[0].text.contains("%7")
            && said[0].text.contains("claude -r conversation-7"),
        "{:?}",
        said[0].text
    );
    assert!(LAUNCHING_RESTARTS.lock().unwrap().is_empty());
}

/// A session whose input box cannot be read from the screen is held, and the reason says the width of the pane when it is known. Passing example: the same hold says no width when the width cannot be read
/// (the first pass); the failing examples are the two holds that are not restarted.
#[test]
fn a_session_whose_input_box_cannot_be_read_is_held_and_the_width_of_the_pane_is_said_when_it_is_known() {
    let dir = TempDir::new("auto-restart-width-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let said_with = |width: fn(&str) -> Option<u32>| {
        let (sender, receiver) = mpsc::channel();
        let mut restart = AutoRestart::new(true, &root, sender).with_outside(Outside {
            read: || Ok(vec![worker_behind(7, Path::new("/"))]),
            screen: |_| Some("a screen with no input box\n".to_string()),
            start_command: |_| Ok(None),
            width,
            argv: |_| Vec::new(),
            restart: |_| Outcome {
                ok: true,
                steps: Vec::new(),
            },
        });
        let table = panel(vec![worker_behind(7, &root)]);
        if restart.pass(&table, now_ms(), false) {
            wait_done(&restart);
        }
        events(&receiver)
    };
    let unknown = said_with(|_| None);
    assert_eq!(unknown.len(), 1, "{unknown:?}");
    assert!(!unknown[0].text.contains("ペインの幅"), "{:?}", unknown[0].text);
    let known = said_with(|_| Some(19));
    assert_eq!(known.len(), 1, "{known:?}");
    assert!(known[0].text.contains("ペインの幅は 19 桁"), "{:?}", known[0].text);
}

static UNANSWERED_RESTARTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Not knowing is not "no start command" and not "in no pane": the session is held, the reason says that tmux did not answer, and the restart is not called. Passing example: the same session with an answer
/// is restarted (`a_session_is_restarted_once_per_installed_version_...`).
#[test]
fn a_session_is_held_and_not_restarted_while_tmux_does_not_answer() {
    let dir = TempDir::new("auto-restart-unanswered-").unwrap();
    let root = repository(&dir.path.join("app"), "one");
    let late = || Unanswered::Late { seconds: 2 };
    let restarts = |row: &AgentSessionRow| {
        UNANSWERED_RESTARTS.lock().unwrap().push(row.pid);
        Outcome {
            ok: true,
            steps: Vec::new(),
        }
    };
    let without_a_start_command = Outside {
        read: || Ok(vec![worker_behind(7, Path::new("/"))]),
        screen: |_| Some("────────────\n❯\n────────────\n".to_string()),
        start_command: |_| Err(Unanswered::Late { seconds: 2 }),
        width: |_| None,
        argv: |_| Vec::new(),
        restart: restarts,
    };
    let without_the_sessions = Outside {
        read: || Err(Unanswered::Late { seconds: 2 }),
        start_command: |_| Ok(None),
        ..without_a_start_command
    };
    for outside in [without_a_start_command, without_the_sessions] {
        let (sender, receiver) = mpsc::channel();
        let mut restart = AutoRestart::new(true, &root, sender).with_outside(outside);
        assert!(restart.pass(&panel(vec![worker_behind(7, &root)]), 0, false));
        wait_done(&restart);
        let said = events(&receiver);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].text.contains("pid 7") && said[0].text.contains(&late().to_string()),
            "{:?}",
            said[0].text
        );
    }
    assert!(UNANSWERED_RESTARTS.lock().unwrap().is_empty());
}
