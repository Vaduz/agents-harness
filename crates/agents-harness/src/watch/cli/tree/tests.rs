//! The decision table of the clone group: the observer and the acting side against a real (throwaway) git repository, with fake servers and a fake runner. Failing and passing
//! examples are in pairs: a merge that happens and one that is refused for each reason.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::apply::TreeApply;
use super::observer::Observer;
use super::settings::{TreeSettings, settings_of};
use super::testing::{FakeServer, FakeSteps, runtime};
use super::{TreeFlags, TreeRuntime};
use crate::config::value::Value;
use crate::tempdir::TempDir;
use crate::test_support::{EVENT_LIMIT, table, values};
use crate::watch::core::section::{Section, TreeSnapshot, Update};
use crate::watch::core::types::{
    event::{Mark, WatchEvent},
    panel::WatchPanel,
    session::AgentSessionRow,
};
use crate::watch::io::git::test_repo::{
    Trio, commit_file, git, git_stops, merge_resolved_by_hand, prepare_conflict, push_file, resolve_conflict_by_hand,
    trio,
};

/// Settings for a clone that pulls, with a server `web` that restarts for anything but `docs/`.
fn pulling(extra: &[(&str, Value)]) -> TreeSettings {
    let mut entries = vec![
        ("PULL", Value::Bool(true)),
        (
            "SERVERS",
            Value::List(vec![table(&[
                ("id", Value::str("web")),
                ("script", Value::str("dev")),
                ("ignore_paths", Value::strs(&["docs/"])),
            ])]),
        ),
    ];
    entries.extend(extra.iter().cloned());
    settings_of(&values(&entries))
}

fn session(cwd: &str) -> AgentSessionRow {
    let mut row = crate::test_support::session_row();
    row.pid = 4242;
    row.name = "x".to_string();
    row.tree = "x".to_string();
    row.cwd = cwd.to_string();
    row
}

fn panel(sessions: Option<Vec<AgentSessionRow>>) -> WatchPanel {
    let mut panel = WatchPanel::empty(0, 0, None);
    panel.sessions = sessions;
    panel
}

fn events(receiver: &Receiver<Update>) -> Vec<WatchEvent> {
    receiver
        .try_iter()
        .filter_map(|update| match update {
            Update::Event(event) => Some(event),
            _ => None,
        })
        .collect()
}

fn texts(events: &[WatchEvent]) -> String {
    events
        .iter()
        .map(|event| event.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn wait_until_idle(apply: &TreeApply) {
    let until = Instant::now() + EVENT_LIMIT;
    while apply.is_running() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!apply.is_running(), "the worker did not end");
}

fn snapshot(updates: Vec<Update>) -> (Vec<WatchEvent>, Option<TreeSnapshot>) {
    let mut said = Vec::new();
    let mut tree = None;
    for update in updates {
        match update {
            Update::Event(event) => said.push(event),
            Update::Section(Section::Tree(snapshot)) => tree = Some(*snapshot),
            _ => {}
        }
    }
    (said, tree)
}

fn head(dir: &std::path::Path) -> String {
    git(dir, &["rev-parse", "HEAD"]).trim().to_string()
}

struct Case {
    repo: Trio,
    rt: Arc<TreeRuntime>,
    calls: Arc<Mutex<Vec<String>>>,
}

fn case(settings: TreeSettings, flags: TreeFlags, failing: &[&str]) -> Case {
    let repo = trio();
    let (rt, calls) = runtime(&repo.watched, settings, flags, &[("web", true)], failing);
    Case { repo, rt, calls }
}

/// What was asked of the servers and the runner, without the notice that the watch is ending (the acting side tells the servers when it is dropped).
fn recorded(case: &Case) -> Vec<String> {
    case.calls
        .lock()
        .unwrap()
        .iter()
        .filter(|line| !line.starts_with("leave"))
        .cloned()
        .collect()
}

/// Runs one observing pass in the loop's mode and one acting pass, and returns (the events of both, the sessions it was given).
fn watch_once_through(case: &Case, sessions: Option<Vec<AgentSessionRow>>) -> (Vec<WatchEvent>, bool) {
    let (sender, receiver) = mpsc::channel();
    let (mut said, _) = snapshot(Observer::new(Arc::clone(&case.rt), false).read(1_000_000));
    let mut apply = TreeApply::new(Some(Arc::clone(&case.rt)), sender);
    // The startup pass comes first (the servers the watch owns), then the pull.
    let mut panel = panel(sessions);
    let mut started = false;
    for _ in 0..2 {
        started |= apply.pass(&mut panel, 0, false);
        wait_until_idle(&apply);
    }
    said.extend(events(&receiver));
    drop(apply);
    (said, started)
}

#[test]
fn once_reports_what_would_come_in_and_merges_nothing() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case.repo.watched);
    let (said, tree) = snapshot(Observer::new(Arc::clone(&case.rt), true).read(5_000));
    let report = texts(&said);
    assert_eq!(said[0].mark, Mark::Change, "{report}");
    assert!(report.contains("web"), "the plan names the server: {report}");
    assert!(report.contains("web/app.ts"), "the paths are listed: {report}");
    let tree = tree.expect("a snapshot");
    assert_eq!(tree.repo.as_ref().map(|repo| repo.behind), Some(1));
    assert_eq!(tree.incoming.as_ref().map(|view| view.total_commits), Some(1));
    assert_eq!(tree.next_check_seconds, None, "a single run is not watching");
    assert_eq!(tree.servers.len(), 1);
    // Nothing merged, nothing left pending, nothing run, and no state file written.
    assert_eq!(head(&case.repo.watched), before);
    assert!(case.rt.lock().pending.is_none());
    assert!(recorded(&case).is_empty());
    assert!(!case.rt.log_dir.join("watch-access.json").exists());
}

#[test]
fn a_dry_run_of_the_loop_reports_with_its_mark_once_and_merges_nothing() {
    let flags = TreeFlags {
        dry_run: true,
        ..TreeFlags::default()
    };
    let case = case(pulling(&[]), flags, &[]);
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case.repo.watched);
    let mut observer = Observer::new(Arc::clone(&case.rt), false);
    let (first, _) = snapshot(observer.read(1_000));
    assert!(
        texts(&first).contains("dry-run") || texts(&first).contains("dry"),
        "{}",
        texts(&first)
    );
    // The same commit is not reported again at the next check.
    let (second, _) = snapshot(observer.read(1_000 + 61_000));
    assert!(second.is_empty(), "{}", texts(&second));
    let (events, started) = watch_once_through(&case, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), before);
    assert!(!texts(&events).is_empty());
    // The startup start is announced and not done.
    assert!(started);
    assert!(recorded(&case).is_empty(), "{:?}", recorded(&case));
}

#[test]
fn the_loop_merges_installs_restarts_and_runs_the_after_pull_commands() {
    let settings = pulling(&[(
        "AFTER_PULL",
        Value::List(vec![
            table(&[("label", Value::str("always")), ("command", Value::str("touch-always"))]),
            table(&[
                ("label", Value::str("gated")),
                ("command", Value::str("touch-gated")),
                ("run_on", Value::strs(&["cron/schedule.json"])),
            ]),
        ]),
    )]);
    let case = case(settings, TreeFlags::default(), &[]);
    push_file(&case.repo, "package.json", "{}\n", "chore: dependencies");
    let (said, started) = watch_once_through(&case, Some(Vec::new()));
    assert!(started);
    let report = texts(&said);
    assert_eq!(head(&case.repo.watched), head(&case.repo.pusher), "{report}");
    // Passing example: the dependency path moved, so the install runs before the restart, and the restart is build-less stop then start. The gated command did not run.
    assert_eq!(
        recorded(&case),
        // The startup pass finds the server up and only says so (start on an up server is an adoption), then the pull follows.
        ["start web", "npm install", "stop web", "start web", "touch-always"]
    );
    assert!(report.contains("npm install"), "{report}");
    let lines = report.lines().collect::<Vec<_>>();
    assert!(lines.iter().any(|line| line.contains('1')), "{report}");
    let state = case.rt.lock();
    assert_eq!(state.last_pull.map(|pull| pull.commits), Some(1));
    assert_eq!(state.behind, 0);
    assert!(state.pending.is_none() && state.incoming.is_none());
}

#[test]
fn a_path_no_server_cares_about_pulls_and_restarts_nothing() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    push_file(&case.repo, "docs/note.txt", "note\n", "docs: add a note");
    let (_said, _) = watch_once_through(&case, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), head(&case.repo.pusher));
    assert_eq!(recorded(&case), ["start web"], "only the startup adoption");
}

#[test]
fn no_restart_merges_but_runs_nothing_after_it() {
    let flags = TreeFlags {
        restart: false,
        ..TreeFlags::default()
    };
    let case = case(pulling(&[]), flags, &[]);
    push_file(&case.repo, "package.json", "{}\n", "chore: dependencies");
    watch_once_through(&case, Some(Vec::new()));
    assert_eq!(
        head(&case.repo.watched),
        head(&case.repo.pusher),
        "the merge still happens"
    );
    assert_eq!(recorded(&case), ["start web"], "no install, no restart");
}

#[test]
fn a_failed_install_leaves_the_servers_alone_but_the_after_pull_commands_still_run() {
    let settings = pulling(&[(
        "AFTER_PULL",
        Value::List(vec![table(&[
            ("label", Value::str("cron")),
            ("command", Value::str("rewrite-crontab")),
        ])]),
    )]);
    let case = case(settings, TreeFlags::default(), &["npm install"]);
    push_file(&case.repo, "package.json", "{}\n", "chore: dependencies");
    let (said, _) = watch_once_through(&case, Some(Vec::new()));
    // Failing example: the install failed, so the servers are not restarted. The merge already happened and the hook runs anyway.
    assert_eq!(recorded(&case), ["start web", "npm install", "rewrite-crontab"]);
    assert!(said.iter().any(|event| event.mark == Mark::Error), "{}", texts(&said));
}

#[test]
fn a_blocked_path_stops_the_pull_and_says_which_and_why_once() {
    let settings = pulling(&[(
        "PULL_BLOCKED",
        Value::strs(&["data/=the database came from the remote"]),
    )]);
    let case = case(settings, TreeFlags::default(), &[]);
    push_file(&case.repo, "data/db.sqlite3", "x\n", "data: update the database");
    let before = head(&case.repo.watched);
    let mut observer = Observer::new(Arc::clone(&case.rt), false);
    let (first, tree) = snapshot(observer.read(1_000));
    assert_eq!(first[0].mark, Mark::Warn);
    assert!(texts(&first).contains("data/db.sqlite3") && texts(&first).contains("the database came from the remote"));
    assert!(case.rt.lock().pending.is_none());
    assert!(
        tree.unwrap().incoming.is_some(),
        "the screen still shows what is waiting"
    );
    let (second, _) = snapshot(observer.read(1_000 + 61_000));
    assert!(second.is_empty(), "said once: {}", texts(&second));
    watch_once_through(&case, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), before);
    assert_eq!(recorded(&case), ["start web"]);
}

#[test]
fn uncommitted_changes_the_pull_would_overwrite_stop_it_and_other_changes_do_not() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    push_file(&case.repo, "README.md", "from the remote\n", "docs: readme");
    std::fs::write(case.repo.watched.join("README.md"), "mine\n").unwrap();
    let (said, _) = snapshot(Observer::new(Arc::clone(&case.rt), false).read(1_000));
    assert_eq!(said[0].mark, Mark::Warn);
    assert!(texts(&said).contains("README.md"), "{}", texts(&said));
    assert!(case.rt.lock().pending.is_none());
    // Passing example: a dirty file the pull does not touch is no reason to refuse.
    git(&case.repo.watched, &["checkout", "--", "README.md"]);
    std::fs::write(case.repo.watched.join("scratch.txt"), "mine\n").unwrap();
    let (said, _) = snapshot(Observer::new(Arc::clone(&case.rt), false).read(100_000));
    assert!(said.is_empty(), "{}", texts(&said));
    assert!(case.rt.lock().pending.is_some());
}

#[test]
fn an_agent_working_in_the_tree_refuses_the_pull_but_not_the_servers_and_one_elsewhere_does_not() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case.repo.watched);
    let inside = session(&case.repo.watched.to_string_lossy());
    let (said, started) = watch_once_through(&case, Some(vec![inside.clone()]));
    // The server the watch owns is looked after (the startup pass runs), and the pull is refused: nothing is merged, installed, or restarted.
    assert!(started, "the servers are not stopped by an agent in the clone");
    assert!(texts(&said).contains("4242"), "the occupant is named: {}", texts(&said));
    assert_eq!(head(&case.repo.watched), before);
    assert_eq!(recorded(&case), ["start web"], "only the startup adoption");
    // The pending change is still there for when the agent has gone.
    assert!(case.rt.lock().pending.is_some());
    let elsewhere = session("/somewhere/else");
    let (_said, started) = watch_once_through(&case, Some(vec![elsewhere]));
    assert!(started);
    assert_eq!(head(&case.repo.watched), head(&case.repo.pusher));
}

fn with_role(role: Option<&str>, mut row: AgentSessionRow) -> AgentSessionRow {
    row.role = role.map(str::to_string);
    row
}

#[test]
fn a_clone_with_only_an_organizer_is_pulled_into_when_its_role_is_listed_and_otherwise_not() {
    let root = |case: &Case| case.repo.watched.to_string_lossy().to_string();
    // Passing example: `pull_allow_roles = ["organizer"]` and only an Organizer in the clone. The merge happens and the servers are restarted as for any pull.
    let allowing = || pulling(&[("PULL_ALLOW_ROLES", Value::strs(&["organizer"]))]);
    let case_ok = case(allowing(), TreeFlags::default(), &[]);
    push_file(&case_ok.repo, "web/app.ts", "one\n", "feat: add the app");
    let organizer = with_role(Some("organizer"), session(&root(&case_ok)));
    let (said, _) = watch_once_through(&case_ok, Some(vec![organizer]));
    assert_eq!(
        head(&case_ok.repo.watched),
        head(&case_ok.repo.pusher),
        "{}",
        texts(&said)
    );
    // Failing example 1: the default (nothing listed) refuses the same Organizer, and says nothing about roles.
    let case_default = case(pulling(&[]), TreeFlags::default(), &[]);
    push_file(&case_default.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case_default.repo.watched);
    let organizer = with_role(Some("organizer"), session(&root(&case_default)));
    let (said, _) = watch_once_through(&case_default, Some(vec![organizer]));
    assert_eq!(head(&case_default.repo.watched), before, "the default allows no role");
    assert!(!texts(&said).contains("pull_allow_roles"), "{}", texts(&said));
    // Failing example 2: a Worker in the clone, with the Organizer listed. Nothing is merged, the Worker is named with its role, and the Organizer is not named.
    let case_worker = case(allowing(), TreeFlags::default(), &[]);
    push_file(&case_worker.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case_worker.repo.watched);
    let mut organizer = with_role(Some("organizer"), session(&root(&case_worker)));
    organizer.pid = 1111;
    let mut worker = with_role(Some("worker"), session(&root(&case_worker)));
    worker.pid = 2222;
    let (said, _) = watch_once_through(&case_worker, Some(vec![organizer, worker]));
    assert_eq!(head(&case_worker.repo.watched), before);
    let text = texts(&said);
    assert!(text.contains("2222") && text.contains("役割 worker"), "{text}");
    assert!(!text.contains("1111"), "{text}");
    // Failing example 3: a session whose role cannot be read, with the Organizer listed. Refused, and told apart from a role that is not listed.
    let case_unreadable = case(allowing(), TreeFlags::default(), &[]);
    push_file(&case_unreadable.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case_unreadable.repo.watched);
    let unreadable = with_role(None, session(&root(&case_unreadable)));
    let (said, _) = watch_once_through(&case_unreadable, Some(vec![unreadable]));
    assert_eq!(head(&case_unreadable.repo.watched), before);
    assert!(texts(&said).contains("役割が読めない"), "{}", texts(&said));
}

#[test]
fn a_clone_that_is_allowed_still_refuses_a_pull_that_would_overwrite_uncommitted_changes_or_a_blocked_path() {
    // The roles only decide whether a session keeps the pull out; the dirty check and `pull_blocked` come after and are unchanged.
    let allowing = |extra: &[(&str, Value)]| {
        let mut entries = vec![("PULL_ALLOW_ROLES", Value::strs(&["organizer"]))];
        entries.extend(extra.iter().cloned());
        pulling(&entries)
    };
    let organizer = |case: &Case| {
        vec![with_role(
            Some("organizer"),
            session(&case.repo.watched.to_string_lossy()),
        )]
    };
    let dirty = case(allowing(&[]), TreeFlags::default(), &[]);
    push_file(&dirty.repo, "README.md", "from the remote\n", "docs: readme");
    std::fs::write(dirty.repo.watched.join("README.md"), "mine\n").unwrap();
    let before = head(&dirty.repo.watched);
    let (said, _) = watch_once_through(&dirty, Some(organizer(&dirty)));
    assert_eq!(
        head(&dirty.repo.watched),
        before,
        "an uncommitted change was overwritten"
    );
    assert_eq!(
        std::fs::read_to_string(dirty.repo.watched.join("README.md")).unwrap(),
        "mine\n"
    );
    assert!(texts(&said).contains("README.md"), "{}", texts(&said));
    let blocked = case(
        allowing(&[(
            "PULL_BLOCKED",
            Value::strs(&["data/=the database came from the remote"]),
        )]),
        TreeFlags::default(),
        &[],
    );
    push_file(&blocked.repo, "data/db.sqlite3", "x\n", "data: update the database");
    let before = head(&blocked.repo.watched);
    let (said, _) = watch_once_through(&blocked, Some(organizer(&blocked)));
    assert_eq!(head(&blocked.repo.watched), before);
    assert!(texts(&said).contains("data/db.sqlite3"), "{}", texts(&said));
}

#[test]
fn nothing_is_pulled_until_the_sessions_have_been_read() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case.repo.watched);
    let (said, started) = watch_once_through(&case, None);
    assert!(started, "the servers do not wait for the sessions");
    assert_eq!(head(&case.repo.watched), before);
    assert_eq!(recorded(&case), ["start web"]);
    assert_eq!(
        said.iter().filter(|event| event.mark == Mark::Info).count(),
        1,
        "one line, not one per pass"
    );
}

#[test]
fn a_busy_loop_and_a_running_worker_start_nothing_more() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    Observer::new(Arc::clone(&case.rt), false).read(1_000);
    let (sender, _receiver) = mpsc::channel();
    let mut apply = TreeApply::new(Some(Arc::clone(&case.rt)), sender);
    let mut panel = panel(Some(Vec::new()));
    assert!(!apply.pass(&mut panel, 0, true), "a typed verb is running");
    assert!(recorded(&case).is_empty());
    assert!(apply.pass(&mut panel, 0, false));
    wait_until_idle(&apply);
}

#[test]
fn a_branch_that_is_not_the_one_to_watch_turns_the_pull_off_and_says_so() {
    let case = case(
        pulling(&[("PULL_BRANCH", Value::str("release"))]),
        TreeFlags::default(),
        &[],
    );
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let (said, tree) = snapshot(Observer::new(Arc::clone(&case.rt), false).read(1_000));
    assert_eq!(said[0].mark, Mark::Warn);
    assert!(
        texts(&said).contains("release") && texts(&said).contains("main"),
        "{}",
        texts(&said)
    );
    assert!(tree.unwrap().repo.is_none());
    let before = head(&case.repo.watched);
    watch_once_through(&case, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), before);
    assert_eq!(
        recorded(&case),
        ["start web"],
        "the servers are looked after; the pull is off"
    );
}

// The checkout can leave the watched branch while the watch runs (a review on a detached HEAD, a branch for a change). One watch is kept alive across the move: the check has to
// follow the checkout, not the state at startup.

/// Moves the checkout away, lets the remote advance, and runs one more minute. Nothing may be merged, shown as the repository, or restarted.
fn nothing_is_merged_after_switching(away: &[&str]) {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(2, Some(Vec::new()));
    git(&case.repo.watched, away);
    clear(&case);
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case.repo.watched);
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), before, "{said}");
    assert!(recorded(&case).is_empty(), "{:?} {said}", recorded(&case));
    assert!(said.contains("main"), "the reason names the watched branch: {said}");
    let (_, tree) = snapshot(run.observer.read(run.now_ms + 1_000));
    let tree = tree.expect("a snapshot");
    assert!(tree.repo.is_none() && tree.incoming.is_none() && tree.next_check_seconds.is_none());
    // Said once, not every minute.
    let said = run.minute(1, Some(Vec::new()));
    assert!(said.is_empty(), "{said}");
    // Back on the watched branch, the pull goes on.
    git(&case.repo.watched, &["switch", "-q", "main"]);
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), head(&case.repo.pusher), "{said}");
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
}

#[test]
fn a_checkout_that_moved_to_another_branch_is_not_merged_into_until_it_is_back() {
    nothing_is_merged_after_switching(&["switch", "-q", "-c", "harness-v1"]);
}

#[test]
fn a_checkout_that_moved_to_a_detached_head_is_not_merged_into_until_it_is_back() {
    nothing_is_merged_after_switching(&["switch", "-q", "--detach"]);
}

#[test]
fn a_watch_started_off_the_watched_branch_pulls_once_the_checkout_reaches_it() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    git(&case.repo.watched, &["switch", "-q", "-c", "harness-v1"]);
    let mut run = Running::new(&case);
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let before = head(&case.repo.watched);
    let said = run.minute(2, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), before, "{said}");
    git(&case.repo.watched, &["switch", "-q", "main"]);
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), head(&case.repo.pusher), "{said}");
}

/// The observer found something on the watched branch, and the checkout moved before the acting side came to it.
fn a_finding_is_not_merged_after(change: &dyn Fn(&Case), after: &dyn Fn(&mut Running, &Case, String)) {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let said = run.minute(0, Some(Vec::new()));
    assert!(case.rt.lock().pending.is_some(), "{said}");
    change(&case);
    clear(&case);
    let before = head(&case.repo.watched);
    let mut panel = panel(Some(Vec::new()));
    run.apply.pass(&mut panel, 0, false);
    wait_until_idle(&run.apply);
    assert_eq!(head(&case.repo.watched), before);
    assert!(recorded(&case).is_empty(), "{:?}", recorded(&case));
    let said = texts(&events(&run.receiver));
    after(&mut run, &case, said);
}

#[test]
fn a_finding_is_not_merged_into_another_branch() {
    a_finding_is_not_merged_after(
        &|case| {
            git(&case.repo.watched, &["switch", "-q", "-c", "harness-v1"]);
        },
        &|run, _, _| {
            // The next read says why, without waiting for the next fetch.
            let (said, _) = snapshot(run.observer.read(run.now_ms + 1_000));
            assert!(texts(&said).contains("harness-v1"), "{}", texts(&said));
        },
    );
}

#[test]
fn a_finding_is_not_merged_into_a_head_that_moved_since_it_was_read() {
    // The plan, the blocked paths and the dirty files were checked against the HEAD that was read.
    a_finding_is_not_merged_after(
        &|case| {
            commit_file(&case.repo.watched, "local.txt", "x\n", "chore: local");
        },
        &|run, case, said| {
            assert!(said.contains("HEAD"), "the skip is said: {said}");
            // A second later, far short of the interval, it is judged again and merged.
            run.observer.read(run.now_ms + 1_000);
            let mut panel = panel(Some(Vec::new()));
            run.apply.pass(&mut panel, 0, false);
            wait_until_idle(&run.apply);
            assert!(case.repo.watched.join("web/app.ts").exists());
        },
    );
}

#[test]
fn a_single_run_and_a_dry_run_off_the_watched_branch_say_so_and_report_no_pull() {
    for (once, dry_run) in [(true, false), (false, true)] {
        let flags = TreeFlags {
            dry_run,
            ..TreeFlags::default()
        };
        let case = case(pulling(&[]), flags, &[]);
        git(&case.repo.watched, &["switch", "-q", "--detach"]);
        push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
        let (said, tree) = snapshot(Observer::new(Arc::clone(&case.rt), once).read(1_000));
        assert_eq!(said.len(), 1, "{}", texts(&said));
        assert_eq!(said[0].mark, Mark::Warn);
        assert!(texts(&said).contains("detached HEAD"), "{}", texts(&said));
        assert!(tree.expect("a snapshot").repo.is_none());
        assert!(case.rt.lock().pending.is_none());
    }
}

#[test]
fn a_server_is_not_rebuilt_from_another_branch() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    git(&case.repo.watched, &["switch", "-q", "-c", "harness-v1"]);
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    clear(&case);
    let said = run.minute(1, Some(Vec::new()));
    assert!(recorded(&case).is_empty(), "{:?} {said}", recorded(&case));
}

// Someone else is in the middle of a git operation in the clone. Nothing of it may be lost, nothing merged into it, and it is said once; when it is over, the pull goes on.

/// Commits to revert, made before the watch looks, so that only the operation itself starts later.
fn prepare_revert(dir: &std::path::Path) {
    commit_file(dir, "mine.txt", "one\n", "one");
    commit_file(dir, "mine.txt", "two\n", "two");
    commit_file(dir, "mine.txt", "three\n", "three");
}

/// A conflicted revert, resolved by hand, added, and not committed.
fn revert_resolved_by_hand(dir: &std::path::Path) {
    git_stops(dir, &["revert", "--no-edit", "HEAD~1"]);
    std::fs::write(dir.join("mine.txt"), "resolved by hand\n").expect("write");
    git(dir, &["add", "mine.txt"]);
}

struct Interrupted {
    prepare: fn(&std::path::Path),
    start: fn(&std::path::Path),
    mark: &'static str,
    name: &'static str,
}

fn an_operation_in_progress_is_left_alone(operation: &Interrupted, after_observing: bool) {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    (operation.prepare)(&case.repo.watched);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    if after_observing {
        run.minute(0, Some(Vec::new()));
        assert!(case.rt.lock().pending.is_some());
    }
    (operation.start)(&case.repo.watched);
    let before = head(&case.repo.watched);
    let mut said = String::new();
    if after_observing {
        let mut panel = panel(Some(Vec::new()));
        run.apply.pass(&mut panel, 0, false);
        wait_until_idle(&run.apply);
        said.push_str(&texts(&events(&run.receiver)));
    }
    said.push_str(&run.minute(1, Some(Vec::new())));
    assert_eq!(head(&case.repo.watched), before, "{said}");
    assert!(
        case.repo.watched.join(".git").join(operation.mark).exists(),
        "{} is gone: {said}",
        operation.mark
    );
    assert_eq!(
        std::fs::read_to_string(case.repo.watched.join("mine.txt")).unwrap(),
        "resolved by hand\n"
    );
    assert!(said.contains(operation.name), "{said}");
    // Said once: a second commit arriving does not say it again.
    push_file(&case.repo, "web/two.ts", "two\n", "feat: more");
    let said = run.minute(1, Some(Vec::new()));
    assert!(said.is_empty(), "{said}");
    git(&case.repo.watched, &[operation.name, "--abort"]);
    let said = run.minute(1, Some(Vec::new()));
    assert!(case.repo.watched.join("web/two.ts").exists(), "{said}");
}

#[test]
fn a_merge_in_progress_is_left_alone() {
    let merge = Interrupted {
        prepare: prepare_conflict,
        start: resolve_conflict_by_hand,
        mark: "MERGE_HEAD",
        name: "merge",
    };
    for after_observing in [false, true] {
        an_operation_in_progress_is_left_alone(&merge, after_observing);
    }
}

#[test]
fn a_revert_in_progress_is_left_alone() {
    let revert = Interrupted {
        prepare: prepare_revert,
        start: revert_resolved_by_hand,
        mark: "REVERT_HEAD",
        name: "revert",
    };
    for after_observing in [false, true] {
        an_operation_in_progress_is_left_alone(&revert, after_observing);
    }
}

/// The events of a pull whose merge fails for a reason the observer cannot see beforehand.
fn a_pull_that_fails(obstruct: &dyn Fn(&std::path::Path)) -> (Case, String) {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    commit_file(&case.repo.watched, "local.txt", "x\n", "local change");
    push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
    let mut run = Running::new(&case);
    run.minute(0, Some(Vec::new()));
    obstruct(&case.repo.watched);
    let said = run.minute(2, Some(Vec::new()));
    (case, said)
}

#[test]
fn a_merge_that_could_not_write_the_index_says_nothing_was_rewritten() {
    let (case, said) = a_pull_that_fails(&|dir| {
        std::fs::write(dir.join(".git/index.lock"), "").unwrap();
    });
    let ours = super::merge_report::merge_failed(crate::watch::io::git_merge::Undone::NothingToUndo).1;
    assert!(said.contains(&ours), "{said}");
    assert!(!case.repo.watched.join(".git/MERGE_HEAD").exists(), "{said}");
}

#[cfg(unix)]
#[test]
fn a_merge_whose_index_holds_something_else_is_left_and_said() {
    use std::os::unix::fs::PermissionsExt;
    // A hook that stages a file of its own and then refuses: the index holds something the merge does not write.
    let (case, said) = a_pull_that_fails(&|dir| {
        let hook = dir.join(".git/hooks/pre-merge-commit");
        std::fs::write(&hook, "#!/bin/sh\necho staged > other.txt\ngit add other.txt\nexit 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    });
    assert!(said.contains("MERGE_HEAD"), "{said}");
    assert!(case.repo.watched.join(".git/MERGE_HEAD").exists(), "{said}");
    assert!(case.repo.watched.join("other.txt").exists());
}

#[test]
fn a_single_run_and_a_dry_run_say_the_refusal_while_an_operation_is_in_progress() {
    for (once, dry_run) in [(true, false), (false, true)] {
        let flags = TreeFlags {
            dry_run,
            ..TreeFlags::default()
        };
        let case = case(pulling(&[]), flags, &[]);
        merge_resolved_by_hand(&case.repo.watched);
        push_file(&case.repo, "web/app.ts", "one\n", "feat: add the app");
        let (said, _) = snapshot(Observer::new(Arc::clone(&case.rt), once).read(1_000));
        assert_eq!(
            said.len(),
            1,
            "the refusal and no report of what would come in: {}",
            texts(&said)
        );
        assert_eq!(said[0].mark, Mark::Warn);
        assert!(texts(&said).contains("merge"), "{}", texts(&said));
    }
}

#[test]
fn a_tree_that_does_not_pull_has_no_repo_and_never_looks_at_git() {
    let settings = settings_of(&values(&[]));
    let case = case(settings, TreeFlags::default(), &[]);
    let (said, tree) = snapshot(Observer::new(Arc::clone(&case.rt), false).read(1_000));
    assert!(said.is_empty());
    let tree = tree.unwrap();
    assert!(tree.repo.is_none() && tree.incoming.is_none() && tree.next_check_seconds.is_none());
    assert_eq!(tree.servers.len(), 1, "the servers of --start are shown");
}

#[test]
fn dropping_the_acting_side_tells_the_servers_the_watch_is_ending() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let (sender, _receiver) = mpsc::channel();
    let apply = TreeApply::new(Some(Arc::clone(&case.rt)), sender);
    drop(apply);
    assert_eq!(*case.calls.lock().unwrap(), ["leave web"]);
}

#[test]
fn a_fetch_that_fails_is_said_once_and_the_watch_goes_on() {
    let case = case(
        pulling(&[("PULL_REMOTE", Value::str("nowhere/main"))]),
        TreeFlags::default(),
        &[],
    );
    let mut observer = Observer::new(Arc::clone(&case.rt), false);
    let (first, tree) = snapshot(observer.read(1_000));
    assert_eq!(first[0].mark, Mark::Warn, "{}", texts(&first));
    assert!(tree.is_some(), "the snapshot still goes out");
    let (second, _) = snapshot(observer.read(1_000 + 61_000));
    assert!(second.is_empty());
    // A local commit alone is not behind, and says nothing even with --verbose off.
    commit_file(&case.repo.watched, "local.txt", "x\n", "local");
}

fn building_settings() -> TreeSettings {
    pulling(&[(
        "SERVERS",
        Value::List(vec![table(&[
            ("id", Value::str("web")),
            ("script", Value::str("start")),
            ("build", Value::str("build")),
            ("pre_start", Value::str("migrate")),
        ])]),
    )])
}

fn quiet() -> crate::watch::io::stream_command::Emit {
    Arc::new(|_, _, _| {})
}

#[test]
fn a_restart_builds_prepares_stops_and_starts_in_that_order() {
    let repo = trio();
    let (rt, calls) = runtime(
        &repo.watched,
        building_settings(),
        TreeFlags::default(),
        &[("web", true)],
        &[],
    );
    assert!(super::lifecycle::restart(&rt, &rt.servers[0], &quiet()));
    assert_eq!(
        *calls.lock().unwrap(),
        ["npm run build", "npm run migrate", "stop web", "start web"]
    );
}

#[test]
fn a_failed_build_or_preparation_leaves_the_old_server_serving() {
    // Failing examples: the build fails, and the preparation fails. In both, nothing is stopped and the answer is that the old server is still up. Passing example: a server that
    // was down stays down (nothing was running to leave).
    for (failing, up, expected_calls, expected_up) in [
        ("npm run build", true, vec!["npm run build"], true),
        ("npm run migrate", true, vec!["npm run build", "npm run migrate"], true),
        ("npm run build", false, vec!["npm run build"], false),
    ] {
        let repo = trio();
        let (rt, calls) = runtime(
            &repo.watched,
            building_settings(),
            TreeFlags::default(),
            &[("web", up)],
            &[failing],
        );
        assert_eq!(
            super::lifecycle::restart(&rt, &rt.servers[0], &quiet()),
            expected_up,
            "{failing} {up}"
        );
        assert_eq!(*calls.lock().unwrap(), expected_calls, "{failing} {up}");
    }
}

#[test]
fn a_start_prepares_only_when_something_is_really_going_to_start() {
    // Adoption is not a start: a server that is up is not prepared for (the preparation could rewrite what it serves from). A server that is down is prepared and then started,
    // and one whose preparation fails is not started.
    let repo = trio();
    let (rt, calls) = runtime(
        &repo.watched,
        building_settings(),
        TreeFlags::default(),
        &[("web", true)],
        &[],
    );
    assert!(super::lifecycle::start(&rt, &rt.servers[0], &quiet()));
    assert_eq!(*calls.lock().unwrap(), ["start web"]);
    let (rt, calls) = runtime(
        &repo.watched,
        building_settings(),
        TreeFlags::default(),
        &[("web", false)],
        &[],
    );
    assert!(super::lifecycle::start(&rt, &rt.servers[0], &quiet()));
    assert_eq!(*calls.lock().unwrap(), ["npm run migrate", "start web"]);
    let (rt, calls) = runtime(
        &repo.watched,
        building_settings(),
        TreeFlags::default(),
        &[("web", false)],
        &["npm run migrate"],
    );
    assert!(!super::lifecycle::start(&rt, &rt.servers[0], &quiet()));
    assert_eq!(*calls.lock().unwrap(), ["npm run migrate"]);
}

#[test]
fn servers_of_the_settings_run_whether_or_not_the_tree_pulls_and_the_start_servers_join_them() {
    // `pull` switches taking in origin, not looking after the dev servers: [[watch.servers]] and `--start` are both kept with `pull` off, and the startup pass starts them.
    let repo = trio();
    let entries = values(&[(
        "SERVERS",
        Value::List(vec![table(&[("id", Value::str("web")), ("script", Value::str("dev"))])]),
    )]);
    let flags = TreeFlags {
        start: vec!["docs".to_string()],
        ..TreeFlags::default()
    };
    let calls = Arc::new(Mutex::new(Vec::new()));
    let made = Arc::clone(&calls);
    let rt = Arc::new(TreeRuntime::build(
        &repo.watched,
        &entries,
        flags,
        &move |spec, _, _| Arc::new(super::testing::FakeServer::new(&spec.id, false, &made)),
        Arc::new(super::testing::FakeSteps {
            calls: Arc::clone(&calls),
            failing: Vec::new(),
        }),
    ));
    assert_eq!(
        rt.settings
            .servers
            .iter()
            .map(|spec| spec.id.as_str())
            .collect::<Vec<_>>(),
        ["web", "docs"]
    );
    assert!(rt.settings.problems.is_empty(), "{:?}", rt.settings.problems);
    assert!(rt.active() && !rt.settings.pull);
    let (sender, receiver) = mpsc::channel();
    let mut apply = TreeApply::new(Some(Arc::clone(&rt)), sender);
    let mut panel = panel(None);
    assert!(
        apply.pass(&mut panel, 0, false),
        "no sessions are needed to start servers"
    );
    wait_until_idle(&apply);
    assert_eq!(*calls.lock().unwrap(), ["start web", "start docs"]);
    drop(receiver);
}

// HEAD moves by routes other than the watch's own pull: a pull by hand, a commit in the clone, a note left by an earlier watch. Each is a pair: a change that the restart rule calls for, which rebuilds,
// and a change it does not, which does not. `web` here restarts for anything but `docs/`.

/// A watch kept alive across passes, with the clock the observer is asked by.
struct Running {
    observer: Observer,
    apply: TreeApply,
    receiver: Receiver<Update>,
    now_ms: i64,
}

impl Running {
    fn new(case: &Case) -> Running {
        let (sender, receiver) = mpsc::channel();
        Running {
            observer: Observer::new(Arc::clone(&case.rt), false),
            apply: TreeApply::new(Some(Arc::clone(&case.rt)), sender),
            receiver,
            now_ms: 1_000_000,
        }
    }

    /// One observing pass a minute after the last, then `passes` acting passes; returns what was said.
    fn minute(&mut self, passes: usize, sessions: Option<Vec<AgentSessionRow>>) -> String {
        self.now_ms += 60_000;
        let (mut said, _) = snapshot(self.observer.read(self.now_ms));
        let mut panel = panel(sessions);
        for _ in 0..passes {
            self.apply.pass(&mut panel, 0, false);
            wait_until_idle(&self.apply);
        }
        said.extend(events(&self.receiver));
        texts(&said)
    }
}

fn clear(case: &Case) {
    case.calls.lock().unwrap().clear();
}

// `ignore_paths` is matched against names as they are, not as git quotes a name that is not ASCII.
#[test]
fn a_pull_of_a_name_that_is_not_ascii_is_matched_against_ignore_paths() {
    for (path, calls) in [
        ("docs/メモ.md", &["start web"][..]),
        ("app/画面.ts", &["start web", "stop web", "start web"][..]),
    ] {
        let case = case(pulling(&[]), TreeFlags::default(), &[]);
        push_file(&case.repo, path, "x\n", "feat: a file");
        let (said, _) = watch_once_through(&case, Some(Vec::new()));
        assert_eq!(head(&case.repo.watched), head(&case.repo.pusher), "{}", texts(&said));
        assert_eq!(recorded(&case), calls, "{path}: {}", texts(&said));
    }
}

// The same for the comparison with what a server was built from.
#[test]
fn a_commit_of_a_name_that_is_not_ascii_is_matched_against_ignore_paths() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    commit_file(&case.repo.watched, "docs/メモ.md", "x\n", "docs: a note");
    let said = run.minute(1, Some(Vec::new()));
    assert!(recorded(&case).is_empty(), "{said}");
    commit_file(&case.repo.watched, "app/画面.ts", "x\n", "feat: a page");
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
}

// A file of the clone that the pull would overwrite is found: a changed one whose name is not ASCII, and an untracked one
// in a new directory with the settings hiding it.
#[test]
fn a_pull_over_a_file_of_the_clone_is_refused_whatever_its_name_and_the_git_settings() {
    for (path, tracked) in [("メモ 1.md", true), ("new/画面.ts", false)] {
        let case = case(pulling(&[]), TreeFlags::default(), &[]);
        if tracked {
            push_file(&case.repo, path, "first\n", "docs: a note");
            git(&case.repo.watched, &["pull", "-q", "--ff-only"]);
        }
        git(&case.repo.watched, &["config", "status.showUntrackedFiles", "no"]);
        push_file(&case.repo, path, "from the remote\n", "docs: change");
        std::fs::create_dir_all(case.repo.watched.join(path).parent().unwrap()).unwrap();
        std::fs::write(case.repo.watched.join(path), "mine\n").unwrap();
        let before = head(&case.repo.watched);
        let (said, _) = watch_once_through(&case, Some(Vec::new()));
        assert_eq!(head(&case.repo.watched), before, "{path}");
        assert!(texts(&said).contains(path), "{}", texts(&said));
        assert!(texts(&said).contains("未 commit"), "{}", texts(&said));
    }
}

#[test]
fn a_commit_made_in_the_clone_rebuilds_a_server_whose_rule_calls_for_it() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    // Failing example: a change outside ignore_paths, committed in the clone (nothing arrives from the remote, so the plan of a pull has nothing to say).
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
    assert!(said.contains("web") && said.contains("app/page.ts"), "{said}");
    // The note moved to the HEAD the build came from, so the next minute is quiet.
    clear(&case);
    let said = run.minute(1, Some(Vec::new()));
    assert!(
        recorded(&case).is_empty() && said.is_empty(),
        "{:?} {said}",
        recorded(&case)
    );
}

#[test]
fn a_commit_made_in_the_clone_that_the_rule_ignores_rebuilds_nothing_and_the_baseline_moves_on() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    // Passing example: only `docs/` and a document at the root changed.
    commit_file(&case.repo.watched, "docs/note.md", "note\n", "docs: a note");
    let said = run.minute(1, Some(Vec::new()));
    assert!(
        recorded(&case).is_empty() && said.is_empty(),
        "{:?} {said}",
        recorded(&case)
    );
    let mark = crate::watch::io::built_mark::read(&case.rt.log_dir, "web");
    assert_eq!(
        mark,
        Some(head(&case.repo.watched)),
        "a build that the change does not touch is as new as HEAD"
    );
    // And a later change that does matter is judged against that, not against the first build.
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
    assert!(!said.contains("docs/note.md"), "{said}");
}

#[test]
fn a_pull_by_hand_is_seen_even_though_the_next_fetch_finds_the_clone_level() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    push_file(&case.repo, "app/page.ts", "one\n", "feat: a page");
    git(&case.repo.watched, &["pull", "--quiet", "--ff-only"]);
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(
        case.rt.lock().behind,
        0,
        "the clone is level: the pull plan has nothing to say"
    );
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
    // Passing example: the same by hand, with only a document.
    clear(&case);
    push_file(&case.repo, "docs/b.md", "b\n", "docs: b");
    git(&case.repo.watched, &["pull", "--quiet", "--ff-only"]);
    let said = run.minute(1, Some(Vec::new()));
    assert!(
        recorded(&case).is_empty() && said.is_empty(),
        "{:?} {said}",
        recorded(&case)
    );
}

#[test]
fn a_pull_by_hand_followed_by_the_watchs_own_merge_still_rebuilds() {
    // The measured shape: a pull by hand brings a change that matters, then the watch merges a change that does not. The plan of the merge names nothing, and the earlier change must
    // still reach the build.
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    push_file(&case.repo, "app/page.ts", "one\n", "feat: a page");
    git(&case.repo.watched, &["pull", "--quiet", "--ff-only"]);
    push_file(&case.repo, "docs/b.md", "b\n", "docs: b");
    let said = run.minute(2, Some(Vec::new()));
    assert_eq!(head(&case.repo.watched), head(&case.repo.pusher), "{said}");
    assert_eq!(recorded(&case), ["stop web", "start web"], "rebuilt once: {said}");
}

#[test]
fn the_watchs_own_pull_that_restarts_is_not_rebuilt_a_second_time() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    push_file(&case.repo, "app/page.ts", "one\n", "feat: a page");
    let said = run.minute(3, Some(Vec::new()));
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
    assert!(!said.contains("pull の外") && !said.contains("outside"), "{said}");
}

#[test]
fn the_note_an_earlier_watch_left_is_the_baseline_and_a_missing_commit_rebuilds() {
    // A detached server outlives the watch, and its note with it: the next watch finds the server built from an older commit though nothing moved while it was running.
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let before = head(&case.repo.watched);
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    crate::watch::io::built_mark::write(&case.rt.log_dir, "web", &before);
    let mut run = Running::new(&case);
    let said = run.minute(2, Some(Vec::new()));
    assert_eq!(recorded(&case), ["start web", "stop web", "start web"], "{said}");
    // Failing example: a note naming a commit this repository does not have. Passing example: no note at all, which takes HEAD and rebuilds nothing.
    clear(&case);
    crate::watch::io::built_mark::write(&case.rt.log_dir, "web", "0123456789abcdef0123456789abcdef01234567");
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
    clear(&case);
    std::fs::remove_file(crate::watch::io::built_mark::path_for(&case.rt.log_dir, "web")).unwrap();
    commit_file(&case.repo.watched, "app/other.ts", "two\n", "feat: another");
    let said = run.minute(1, Some(Vec::new()));
    assert!(
        recorded(&case).is_empty() && said.is_empty(),
        "{:?} {said}",
        recorded(&case)
    );
}

#[test]
fn a_run_that_only_reports_says_what_would_be_rebuilt_and_writes_and_runs_nothing() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let before = head(&case.repo.watched);
    crate::watch::io::built_mark::write(&case.rt.log_dir, "web", &before);
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    let (said, _) = snapshot(Observer::new(Arc::clone(&case.rt), true).read(1_000_000));
    assert!(
        texts(&said).contains("web") && texts(&said).contains("app/page.ts"),
        "{}",
        texts(&said)
    );
    assert!(recorded(&case).is_empty());
    assert!(case.rt.lock().drift.is_none(), "nothing is left for the acting side");
    assert_eq!(
        crate::watch::io::built_mark::read(&case.rt.log_dir, "web"),
        Some(before)
    );
    // `--no-restart` leaves nothing for the acting side either: it is the promise that nothing is rebuilt.
    let flags = TreeFlags {
        restart: false,
        ..TreeFlags::default()
    };
    let case = self::case(pulling(&[]), flags, &[]);
    crate::watch::io::built_mark::write(&case.rt.log_dir, "web", &head(&case.repo.watched));
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    let mut run = Running::new(&case);
    run.minute(2, Some(Vec::new()));
    assert!(case.rt.lock().drift.is_none());
    assert_eq!(recorded(&case), ["start web"], "only the startup adoption");
}

#[test]
fn a_server_that_is_down_is_not_started_by_a_rebuild() {
    // A stopped server was stopped on purpose or by a crash: starting it is not this function's business. Its note stays, so it is judged when it is up again.
    let repo = trio();
    let (rt, _calls) = runtime(
        &repo.watched,
        pulling(&[]),
        TreeFlags::default(),
        &[("web", false)],
        &[],
    );
    let before = head(&repo.watched);
    crate::watch::io::built_mark::write(&rt.log_dir, "web", &before);
    commit_file(&repo.watched, "app/page.ts", "one\n", "feat: a page");
    assert_eq!(super::drift::evaluate(&rt, true), None);
    assert_eq!(
        crate::watch::io::built_mark::read(&rt.log_dir, "web"),
        Some(before.clone())
    );
    let (rt, _calls) = runtime(&repo.watched, pulling(&[]), TreeFlags::default(), &[("web", true)], &[]);
    let found = super::drift::evaluate(&rt, true).expect("up: out of date");
    assert_eq!(found.stale.len(), 1);
    assert_eq!(found.stale[0].base, before);
}

#[test]
fn a_server_run_by_a_process_outside_the_watch_is_rebuilt_when_a_change_that_matters_arrives() {
    // An outside server shows `up`, so it is judged like any other: the rebuild runs the repository's own start script, which takes the port from the outside process.
    let repo = trio();
    let outside = "pid 4242（watch の管理外）";
    let (rt, _calls) = super::testing::runtime_owned(
        &repo.watched,
        pulling(&[]),
        TreeFlags::default(),
        &[("web", true)],
        &[],
        Some(outside),
    );
    let before = head(&repo.watched);
    crate::watch::io::built_mark::write(&rt.log_dir, "web", &before);
    commit_file(&repo.watched, "app/page.ts", "one\n", "feat: a page");
    let found = super::drift::evaluate(&rt, true).expect("an outside server is rebuilt");
    assert_eq!((found.stale.len(), found.stale[0].base.as_str()), (1, before.as_str()));
    // Passing example: the same server, with only a document changed, is left alone like any other.
    let (rt, _calls) = super::testing::runtime_owned(
        &repo.watched,
        pulling(&[]),
        TreeFlags::default(),
        &[("web", true)],
        &[],
        Some(outside),
    );
    crate::watch::io::built_mark::write(&rt.log_dir, "web", &head(&repo.watched));
    commit_file(&repo.watched, "docs/note.md", "note\n", "docs: a note");
    assert_eq!(super::drift::evaluate(&rt, true), None);
}

#[test]
fn a_failed_rebuild_is_not_tried_again_until_head_moves() {
    let case = case(building_settings(), TreeFlags::default(), &["npm run build"]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(recorded(&case), ["npm run build"], "{said}");
    // The note did not move (the old server still serves the old build), and the same HEAD is not built again once a minute.
    clear(&case);
    let said = run.minute(2, Some(Vec::new()));
    assert!(
        recorded(&case).is_empty() && said.is_empty(),
        "{:?} {said}",
        recorded(&case)
    );
    commit_file(&case.repo.watched, "app/other.ts", "two\n", "feat: another");
    run.minute(1, Some(Vec::new()));
    assert_eq!(recorded(&case), ["npm run build"], "a new HEAD is a new attempt");
}

#[test]
fn an_agent_working_in_the_clone_holds_back_a_rebuild_as_it_does_a_pull() {
    let case = case(pulling(&[]), TreeFlags::default(), &[]);
    let mut run = Running::new(&case);
    run.minute(1, Some(Vec::new()));
    clear(&case);
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    let inside = session(&case.repo.watched.to_string_lossy());
    let said = run.minute(1, Some(vec![inside]));
    assert!(recorded(&case).is_empty(), "{:?}", recorded(&case));
    assert!(said.contains("4242"), "{said}");
    let said = run.minute(1, Some(Vec::new()));
    assert_eq!(recorded(&case), ["stop web", "start web"], "{said}");
}

#[test]
fn a_clone_that_does_not_pull_does_not_rebuild() {
    let settings = settings_of(&values(&[(
        "SERVERS",
        Value::List(vec![table(&[("id", Value::str("web")), ("script", Value::str("dev"))])]),
    )]));
    let case = case(settings, TreeFlags::default(), &[]);
    crate::watch::io::built_mark::write(&case.rt.log_dir, "web", &head(&case.repo.watched));
    commit_file(&case.repo.watched, "app/page.ts", "one\n", "feat: a page");
    let mut run = Running::new(&case);
    run.minute(2, None);
    assert_eq!(recorded(&case), ["start web"], "only the startup adoption");
}

// Passing example: a second `--start` with an id that is already taken is left out with one line. Failing example: two ids
// that differ are both kept and nothing is said.
#[test]
fn a_start_whose_id_is_already_a_server_is_left_out_with_a_line() {
    let build = |ids: &[&str]| {
        let flags = TreeFlags {
            start: ids.iter().map(ToString::to_string).collect(),
            ..TreeFlags::default()
        };
        let dir = TempDir::new("watch-start-clash-").expect("tempdir");
        let calls = Arc::new(Mutex::new(Vec::new()));
        TreeRuntime::build(
            &dir.path,
            &values(&[]),
            flags,
            &|spec, _, _| Arc::new(FakeServer::new(&spec.id, false, &calls)),
            Arc::new(FakeSteps {
                calls: Arc::clone(&calls),
                failing: Vec::new(),
            }),
        )
    };
    let clashed = build(&["web", "web"]);
    assert_eq!(clashed.settings.servers.len(), 1);
    assert!(
        matches!(clashed.settings.problems.as_slice(), [line] if line.contains("web")),
        "{:?}",
        clashed.settings.problems
    );
    let distinct = build(&["web", "docs"]);
    assert_eq!(distinct.settings.servers.len(), 2);
    assert!(
        distinct.settings.problems.is_empty(),
        "{:?}",
        distinct.settings.problems
    );
}
