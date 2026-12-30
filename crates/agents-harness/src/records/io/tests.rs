//! The pairs that need no command to show: the watch's questions claim nothing, and a report queued from Codex's sandbox waits while the records are another repository's
//! (→ docs/decisions/records.md#claim-するのは-organizer-の-clone-のコマンドと-sessionstart-だけ).

use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use super::access::{Use, access, current, refusal_of_check, usable};
use super::claims;
use super::clone_id;
use super::moves::{confirm, set_aside};
use super::others::others;
use super::view::view;
use crate::clone_place::origin_of;
use crate::message::core::schema::{Message, State};
use crate::message::io::dirs::Dirs;
use crate::message::io::store::Store;
use crate::process::git::git_in;
use crate::records::core::claim::{Claim, Owner};
use crate::tasks::io::outbox::{Entry, deliver_reports, entries, write};
use crate::tempdir::TempDir;
use crate::worker_clone::repo_key;

const ORIGIN: &str = "https://example.invalid/me/first.git";

struct World {
    _scratch: TempDir,
    dirs: Dirs,
    organizer: PathBuf,
    worker: PathBuf,
    key: String,
}

fn private(dir: &Path) {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).unwrap();
}

/// The clones `app` and `app2`, and a tasks log under their key that gives the Worker Issue 7.
fn world() -> World {
    let scratch = TempDir::new("records-io-").unwrap();
    let root = fs::canonicalize(&scratch.path).unwrap();
    let [organizer, worker] = ["app", "app2"].map(|name| {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        for args in [vec!["init", "-q"], vec!["remote", "add", "origin", ORIGIN]] {
            assert!(git_in(&dir, &args, 20).unwrap().success(), "{args:?}");
        }
        dir
    });
    let state = root.join("state").join("agents-harness");
    let dirs = Dirs {
        store: state.join("messages"),
        outbox: root.join("outbox"),
    };
    private(&dirs.store);
    let key = repo_key(&organizer);
    private(&state.join("tasks").join(&key));
    fs::write(
        state.join("tasks").join(&key).join("events.jsonl"),
        "{\"schema\":1,\"event\":\"assigned\",\"at\":\"2026-12-30T00:00:00.000Z\",\"repo\":\"app\",\"issue\":\"7\",\"clone\":\"app2\",\"worker\":2,\"by\":{\"role\":\"organizer\",\"clone\":\"app\",\"session\":null}}\n",
    )
    .unwrap();
    World {
        _scratch: scratch,
        dirs,
        organizer,
        worker,
        key,
    }
}

/// Writes a claim that says the records under the key are those of a clone of `origin`.
fn claimed_by(world: &World, origin: &str) {
    let claim = Claim {
        owner: Some(Owner {
            id: None,
            origin: Some(origin.to_string()),
            root: world.organizer.display().to_string(),
            at: "2026-12-30T00:00:00.000Z".into(),
        }),
        former: Vec::new(),
    };
    claims::write(&world.dirs, &world.key, &claim).unwrap();
}

/// Claims a key that no clone is left at for the Organizer's clone, as a move leaves things.
fn moved_here(world: &World) {
    let gone = Claim {
        owner: Some(Owner {
            id: clone_id::ensure(&world.organizer),
            origin: None,
            root: "/nowhere/app".into(),
            at: "2026-12-30T00:00:00.000Z".into(),
        }),
        former: Vec::new(),
    };
    claims::write(&world.dirs, "app-00000000", &gone).unwrap();
}

#[test]
fn what_the_watch_asks_claims_nothing_and_answers_for_the_clone_at_the_path() {
    let world = world();
    // Passing: unclaimed records are those of the clone at their path, and asking writes nothing.
    assert!(usable(&world.dirs, &world.organizer));
    assert!(current(&world.dirs, &world.key, &world.organizer));
    assert!(!claims::dir(&world.dirs).exists());
    assert!(!world.organizer.join(".git/agents-harness").exists());
    // Failing: records under another key than the clone's, and records another repository claims.
    assert!(!current(&world.dirs, "app-00000000", &world.organizer));
    claimed_by(&world, "https://example.invalid/me/second.git");
    assert!(!usable(&world.dirs, &world.organizer));
    assert!(!current(&world.dirs, &world.key, &world.organizer));
}

#[test]
fn a_report_queued_in_the_sandbox_waits_while_the_records_are_another_repositorys() {
    let world = world();
    let store = Store::at(&world.dirs.store);
    store
        .write(&Message {
            id: "m-1-12345678".into(),
            from: "codex-019a".into(),
            to: "claude-organizer".into(),
            body: "done".into(),
            sent_at: "2026-12-30T01:00:00.000Z".into(),
            reply_to: None,
            state: State::Pending,
            read_at: None,
        })
        .unwrap();
    let entry = Entry {
        message: "m-1-12345678".into(),
        issue: "7".into(),
        commit: "abc123".into(),
        summary: None,
        branch: None,
        at: "2026-12-30T01:00:00.000Z".into(),
    };
    write(&world.dirs.outbox, "codex-019a", &entry).unwrap();
    // Failing: the records are another repository's. Nothing is recorded, and the entry stays.
    claimed_by(&world, "https://example.invalid/me/second.git");
    let done = deliver_reports(&world.dirs, Some(&world.worker), "codex-019a", &store);
    assert!(done.recorded.is_empty() && done.dropped.is_empty());
    assert_eq!(entries(&world.dirs.outbox, "codex-019a").len(), 1);
    // Failing: the clone was moved here and nothing has claimed its empty key. The log has no task yet, and the report must not be dropped for that.
    let log = world.dirs.beside("tasks").join(&world.key).join("events.jsonl");
    let held = fs::read_to_string(&log).unwrap();
    fs::remove_file(&log).unwrap();
    fs::remove_dir_all(claims::dir(&world.dirs)).unwrap();
    moved_here(&world);
    let done = deliver_reports(&world.dirs, Some(&world.worker), "codex-019a", &store);
    assert!(done.recorded.is_empty() && done.dropped.is_empty());
    assert_eq!(entries(&world.dirs.outbox, "codex-019a").len(), 1);
    fs::write(&log, held).unwrap();
    fs::remove_dir_all(claims::dir(&world.dirs)).unwrap();
    // Passing: once they are this clone's, the record is written and the entry is gone.
    claimed_by(&world, &origin_of(&world.organizer).unwrap());
    let done = deliver_reports(&world.dirs, Some(&world.worker), "codex-019a", &store);
    assert_eq!(done.recorded, ["m-1-12345678"]);
    assert!(entries(&world.dirs.outbox, "codex-019a").is_empty());
}

#[test]
fn the_conversations_of_another_owner_are_those_its_records_name_and_this_repositorys_do_not() {
    let world = world();
    // Passing: unclaimed records are this repository's, and no conversation is another's.
    let found = others(&world.dirs, &world.organizer);
    assert!(!found.had && found.theirs.is_empty());
    // Failing: the records under the key are another repository's, so the conversations they name are.
    let log = world.dirs.beside("tasks").join(&world.key).join("events.jsonl");
    let line = fs::read_to_string(&log)
        .unwrap()
        .replace("\"session\":null", "\"session\":\"claude-aaaa\"");
    fs::write(&log, line).unwrap();
    claimed_by(&world, "https://example.invalid/me/second.git");
    let found = others(&world.dirs, &world.organizer);
    assert!(found.had && found.theirs.contains("claude-aaaa") && found.own.is_empty());
}

#[test]
fn the_former_owners_conversations_stay_theirs_and_a_clone_is_not_another_to_itself() {
    let world = world();
    let log = world.dirs.beside("tasks").join(&world.key).join("events.jsonl");
    let line = fs::read_to_string(&log)
        .unwrap()
        .replace("\"session\":null", "\"session\":\"claude-aaaa\"");
    // Failing: another repository's records were set aside, and whoever adopted them has moved the set on. The claim of the key still names the conversations.
    fs::write(&log, &line).unwrap();
    claimed_by(&world, "https://example.invalid/me/second.git");
    set_aside(&world.dirs, &view(&world.dirs, &world.organizer)).unwrap();
    confirm(&world.dirs, &view(&world.dirs, &world.organizer)).unwrap();
    fs::remove_dir_all(world.dirs.beside("set-aside")).unwrap();
    let found = others(&world.dirs, &world.organizer);
    assert!(found.had && found.theirs.contains("claude-aaaa"), "{found:?}");
    // Passing: what this clone itself set aside is not another repository's.
    fs::write(&log, &line).unwrap();
    fs::remove_dir_all(claims::dir(&world.dirs)).unwrap();
    confirm(&world.dirs, &view(&world.dirs, &world.organizer)).unwrap();
    set_aside(&world.dirs, &view(&world.dirs, &world.organizer)).unwrap();
    let found = others(&world.dirs, &world.organizer);
    assert!(!found.had && found.theirs.is_empty(), "{found:?}");
    // Passing: a clone made again at the path and confirmed with its own key has no former owner.
    fs::remove_dir_all(claims::dir(&world.dirs)).unwrap();
    fs::remove_dir_all(world.organizer.join(".git/agents-harness")).unwrap();
    fs::write(&log, &line).unwrap();
    claimed_by(&world, &origin_of(&world.organizer).unwrap());
    confirm(&world.dirs, &view(&world.dirs, &world.organizer)).unwrap();
    let found = others(&world.dirs, &world.organizer);
    assert!(!found.had && found.own.contains("claude-aaaa"), "{found:?}");
}

#[test]
fn a_moved_clone_is_not_written_for_until_the_organizers_clone_has_claimed_its_empty_key() {
    let world = world();
    fs::remove_dir_all(world.dirs.beside("tasks").join(&world.key)).unwrap();
    // Passing: an empty key of a clone that never moved takes whatever writes first.
    assert!(current(&world.dirs, &world.key, &world.organizer));
    // Failing: the clone's id is claimed at a key that no clone is left at, so it was moved here.
    moved_here(&world);
    assert!(!current(&world.dirs, &world.key, &world.organizer));
    let here = |root: &Path| crate::clone_place::here_of(root);
    // A Worker's clone reads but does not write, and claims nothing.
    let worker = access(&world.dirs, &here(&world.worker), Use::Write);
    let allowed = worker.say();
    assert!(!allowed.usable && !allowed.writable);
    assert!(refusal_of_check(&world.dirs, &here(&world.worker)).is_some());
    assert!(!current(&world.dirs, &world.key, &world.organizer));
    // `--check` in the Organizer's clone claims nothing either. A command that reads there does, and then everything writes.
    let _ = access(&world.dirs, &here(&world.organizer), Use::Check).say();
    assert!(!current(&world.dirs, &world.key, &world.organizer));
    let organizer = access(&world.dirs, &here(&world.organizer), Use::Read).say();
    assert!(organizer.usable && organizer.writable);
    assert!(current(&world.dirs, &world.key, &world.organizer));
    assert!(access(&world.dirs, &here(&world.worker), Use::Write).say().writable);
}
