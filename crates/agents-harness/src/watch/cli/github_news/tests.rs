use std::fs;

use super::*;
use crate::process::git::git_in;
use crate::tempdir::TempDir;

/// A `gh` that logs that it was asked, and fails while the file `fail` is beside it.
const GH: &str = r#"#!/bin/sh
dir=${0%/*}
echo "$7" >>"$dir/log"
if [ -e "$dir/fail" ]; then echo 'gh: Bad credentials (HTTP 401)' >&2; exit 1; fi
printf 'HTTP/2.0 200 OK\r\n\r\n[]'
"#;

struct Fake {
    organizer: bool,
    gh: PathBuf,
}

impl World for Fake {
    fn organizer(&mut self, _root: &Path) -> Option<Peer> {
        self.organizer.then(|| Peer {
            ident: "claude-aaaa".into(),
            agent: "claude".into(),
            session_id: "aaaa".into(),
            pid: 1,
            pane: None,
            tmux_session: None,
            role: Some("organizer".into()),
            cwd: "/clones/repo".into(),
            status: crate::session_status::Status::Idle,
            status_at_ms: None,
        })
    }

    fn send(&mut self, _target: &Peer, _body: String) -> Result<(), String> {
        Ok(())
    }

    fn gh(&self) -> Option<PathBuf> {
        Some(self.gh.clone())
    }
}

struct Table {
    scratch: TempDir,
    dirs: Dirs,
    world: Fake,
    memory: Memory,
    said: Arc<Mutex<Vec<String>>>,
}

impl Table {
    fn new() -> Table {
        let scratch = TempDir::new("github-watch-").unwrap();
        let gh = scratch.path.join("gh");
        crate::process::test_exec::write_exec(&gh, GH);
        let dirs = Dirs {
            store: scratch.path.join("state/agents-harness/messages"),
            outbox: scratch.path.join("outbox"),
        };
        Table {
            scratch,
            dirs,
            world: Fake { organizer: true, gh },
            memory: Memory::default(),
            said: Arc::default(),
        }
    }

    fn clone_of(&self, name: &str, origin: &str) -> PathBuf {
        let root = self.scratch.path.join(name);
        fs::create_dir_all(&root).unwrap();
        for args in [&["init", "--quiet"][..], &["remote", "add", "origin", origin]] {
            assert!(git_in(&root, args, 20).is_some_and(|done| done.success()), "{args:?}");
        }
        root
    }

    fn at(&mut self, root: &Path, minute: i64) {
        let sink = Arc::clone(&self.said);
        let emit: Emit = Arc::new(move |_, text, _| sink.lock().unwrap().push(text));
        let hosts = github_hosts("https://api.github.com");
        let look = Look {
            dirs: &self.dirs,
            hosts: &hosts,
            now_ms: minute * 60_000,
        };
        serve(&look, root, &mut self.memory, &mut self.world, &emit);
    }

    /// How many requests were made since the last call.
    fn asked(&self) -> usize {
        let log = self.scratch.path.join("log");
        let lines = fs::read_to_string(&log).unwrap_or_default().lines().count();
        let _ = fs::remove_file(log);
        lines
    }
}

#[test]
fn only_a_repository_on_github_with_an_organizer_session_is_asked_about() {
    let mut table = Table::new();
    let github = table.clone_of("github", "git@github.com:o/n.git");
    let elsewhere = table.clone_of("elsewhere", "git@gitlab.com:o/n.git");
    table.at(&elsewhere, 0);
    assert_eq!(table.asked(), 0);
    table.world.organizer = false;
    table.at(&github, 0);
    assert_eq!(table.asked(), 0);
    table.world.organizer = true;
    table.at(&github, 0);
    assert_eq!(table.asked(), 3);
}

#[test]
fn a_clone_pinned_before_the_records_is_not_asked_about() {
    let mut table = Table::new();
    // (the pin, how many requests). Failing examples: the release before the records. Passing examples: the first release with them, a newer one, no pin.
    for (name, pin, asked) in [
        ("old", Some("v3.2.0"), 0),
        ("first", Some("v3.3.0"), 3),
        ("newer", Some("v4.0.0"), 3),
        ("none", None, 3),
    ] {
        let root = table.clone_of(name, &format!("https://github.com/o/{name}.git"));
        if let Some(pin) = pin {
            let conf = root.join(crate::pin::CONF_D);
            fs::create_dir_all(conf.parent().unwrap()).unwrap();
            fs::write(conf, format!("[tools]\n\"{}\" = \"{pin}\"\n", crate::pin::TOOL)).unwrap();
        }
        table.at(&root, 0);
        assert_eq!(table.asked(), asked, "{name}");
    }
}

#[test]
fn a_failure_is_said_once_until_a_read_goes_well() {
    let mut table = Table::new();
    let root = table.clone_of("github", "https://github.com/o/n.git");
    let fail = table.scratch.path.join("fail");
    fs::write(&fail, "").unwrap();
    // Failed, not due yet, failed again: one line.
    for minute in [0, 1, 2] {
        table.at(&root, minute);
    }
    assert_eq!(table.said.lock().unwrap().len(), 1);
    fs::remove_file(&fail).unwrap();
    table.at(&root, 20);
    fs::write(&fail, "").unwrap();
    table.at(&root, 22);
    assert_eq!(table.said.lock().unwrap().len(), 2);
}

// The thread is not started here: it reads the state and runs the `gh` of the machine.
#[test]
fn a_watch_with_the_setting_off_is_never_due() {
    let (updates, _receiver) = std::sync::mpsc::channel();
    let mut panel = WatchPanel::empty(0, 0, None);
    panel.sessions = Some(Vec::new());
    // Failing: off. Passing: on, with a panel that holds the sessions.
    let mut off = GithubNews::new(false, updates.clone());
    assert!(off.due(&panel, EVERY_MS).is_none() && !off.pass(&panel, EVERY_MS));
    assert!(GithubNews::new(true, updates).due(&panel, EVERY_MS).is_some());
}
