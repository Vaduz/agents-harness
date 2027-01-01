//! The records of cloud Workers under `records adopt`, `set-aside` and their undoing (→ docs/decisions/records.md#クラウドの-worker-の記録も移し名前が重なるときは引き継がない).
//! The records are written by hand: the session id and the address are marks that no output of `records` may hold.

use super::*;

const SECRET: &str = "session_SENTINEL";

impl World {
    fn cloud_dir(&self, key: &str) -> PathBuf {
        self.state().join("cloud-workers").join(key)
    }

    /// The cloud Worker `name` of `clone` under `key`, as `workers add --cloud` leaves it.
    fn cloud(&self, key: &str, clone: &Path, name: &str, mark: &str) {
        let dir = self.cloud_dir(key);
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).unwrap();
        let record =
            json!({"session": format!("{SECRET}{mark}"), "address": format!("https://claude.ai/code/{SECRET}{mark}")});
        fs::write(dir.join(format!("{name}.json")), record.to_string()).unwrap();
        fs::write(dir.join("root"), clone.display().to_string()).unwrap();
    }

    fn record(&self, key: &str, name: &str) -> String {
        fs::read_to_string(self.cloud_dir(key).join(format!("{name}.json"))).unwrap_or_default()
    }

    /// The names in the cloud section of `watch --once --json` of `clone`. `workers list` needs a pane, so its side is in `tests/tasks/cloud_worker.rs`.
    fn shown(&self, clone: &Path) -> Vec<String> {
        let watched = self.run(clone, "watch --once --json");
        silent_about_sessions(watched.ok());
        let whole: Value = serde_json::from_str(&watched.out).unwrap();
        whole["cloudWorkers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| row["name"].as_str().unwrap().to_string())
            .collect()
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[track_caller]
fn silent_about_sessions(said: &Said) -> &Said {
    said.lacks(SECRET)
}

#[test]
fn cloud_records_follow_their_tasks_through_adopt_and_undo() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    world.cloud(&key_p, &first, "cloud-1", "a");
    assert_eq!(world.shown(&first), names(&["cloud-1"]));
    let (first_now, _) = world.moved("p", "q");
    // Failing: before the adoption they do not appear.
    assert_eq!(world.shown(&first_now), names(&[]));
    silent_about_sessions(world.run(&first_now, "records list").ok()).has("クラウドの Worker 1 個");
    silent_about_sessions(world.run(&first_now, &format!("records adopt {key_p} --check")).ok()).has("cloud-1");
    assert_eq!(world.shown(&first_now), names(&[]));
    // Passing: after it, every reader names them.
    let adopted = world.run(&first_now, &format!("records adopt {key_p}"));
    silent_about_sessions(adopted.ok()).has("cloud-1");
    let key_q = world.key_of(&first_now);
    assert_eq!(world.shown(&first_now), names(&["cloud-1"]));
    world.run(&first_now, "tasks list").ok().has(" 7 ");
    assert_eq!(world.record(&key_p, "cloud-1"), "");
    assert!(world.record(&key_q, "cloud-1").contains(SECRET));
    // Undone: gone from the key, and the set they came from holds them again.
    let before = world
        .names("set-aside")
        .into_iter()
        .find(|name| name.contains("-before-adopt-"))
        .unwrap();
    silent_about_sessions(world.run(&first_now, &format!("records adopt {before} --check")).ok())
        .has("クラウドの Worker 1 個");
    silent_about_sessions(world.run(&first_now, &format!("records adopt {before}")).ok());
    assert_eq!(world.shown(&first_now), names(&[]));
    let aside = world.aside_of(&key_p);
    silent_about_sessions(world.run(&first_now, &format!("records adopt {aside}")).ok());
    assert_eq!(world.shown(&first_now), names(&["cloud-1"]));
}

#[test]
fn a_key_with_only_cloud_records_is_set_aside_and_adopted_like_any_other() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    // A command writes the claim, as `workers add --cloud` does; the log of the assignment is then removed.
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    world.cloud(&key, &first, "cloud-1", "a");
    fs::remove_dir_all(world.state().join("tasks").join(&key)).unwrap();
    // Failing: another repository at the path neither takes them as its own nor shows them.
    fs::remove_dir_all(world.scratch.path.join("p")).unwrap();
    let (second, _) = world.repository("p", SECOND);
    assert_eq!(world.shown(&second), names(&[]));
    silent_about_sessions(world.run(&second, "records list").ok())
        .has("この clone のものでない")
        .has("クラウドの Worker 1 個");
    silent_about_sessions(world.run(&second, "records set-aside --check").ok()).has("クラウドの Worker 1 個");
    assert!(!world.record(&key, "cloud-1").is_empty());
    silent_about_sessions(world.run(&second, "records set-aside").ok());
    assert_eq!(world.record(&key, "cloud-1"), "");
    assert_eq!(world.shown(&second), names(&[]));
    // Passing: the clone of their repository elsewhere is told of them and takes them.
    let (again, _) = world.repository("q", FIRST);
    let aside = world.aside_of(&key);
    silent_about_sessions(world.run(&again, "tasks list").ok()).has(&aside);
    silent_about_sessions(world.run(&again, &format!("records adopt {aside}")).ok()).has("cloud-1");
    assert_eq!(world.shown(&again), names(&["cloud-1"]));
}

#[test]
fn cloud_workers_of_one_name_and_two_sessions_stop_the_adoption_before_anything_is_written() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    world.cloud(&key_p, &first, "cloud-1", "old");
    world.cloud(&key_p, &first, "cloud-2", "old2");
    let (first_now, _) = world.moved("p", "q");
    // A new `cloud-1` at the new place, before the adoption.
    world.run(&first_now, "tasks list").ok();
    world.assign(&first_now, 8).ok();
    let key_q = world.key_of(&first_now);
    world.cloud(&key_q, &first_now, "cloud-1", "new");
    let (log, new, old) = (
        world.log(&key_q),
        world.record(&key_q, "cloud-1"),
        world.record(&key_p, "cloud-1"),
    );
    // Failing: `--check` and `adopt` give the same answer, and neither writes.
    for line in [
        format!("records adopt {key_p} --check"),
        format!("records adopt {key_p}"),
    ] {
        silent_about_sessions(world.run(&first_now, &line).refused())
            .has("cloud-1")
            .has("workers remove")
            .lacks("cloud-2");
        assert_eq!(world.log(&key_q), log);
        assert_eq!(world.record(&key_q, "cloud-1"), new);
        assert_eq!(world.record(&key_q, "cloud-2"), "");
        assert_eq!(world.record(&key_p, "cloud-1"), old);
    }
    // Passing: with the record here forgotten, as `workers remove` does, all of it is taken.
    fs::remove_file(world.cloud_dir(&key_q).join("cloud-1.json")).unwrap();
    silent_about_sessions(world.run(&first_now, &format!("records adopt {key_p}")).ok());
    assert_eq!(world.record(&key_q, "cloud-1"), old);
    assert_eq!(world.shown(&first_now), names(&["cloud-1", "cloud-2"]));
}

#[test]
fn different_names_and_the_same_session_are_no_clash_and_the_adoption_is_taken_back() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    world.cloud(&key_p, &first, "cloud-1", "same");
    world.cloud(&key_p, &first, "cloud-2", "theirs");
    let (first_now, _) = world.moved("p", "q");
    world.run(&first_now, "tasks list").ok();
    world.assign(&first_now, 8).ok();
    let key_q = world.key_of(&first_now);
    world.cloud(&key_q, &first_now, "cloud-1", "same");
    world.cloud(&key_q, &first_now, "cloud-3", "mine");
    silent_about_sessions(world.run(&first_now, &format!("records adopt {key_p}")).ok()).has("cloud-2");
    assert_eq!(world.shown(&first_now), names(&["cloud-1", "cloud-2", "cloud-3"]));
    let before = world
        .names("set-aside")
        .into_iter()
        .find(|name| name.contains("-before-adopt-"))
        .unwrap();
    silent_about_sessions(world.run(&first_now, &format!("records adopt {before}")).ok());
    // What was here stays, and what came along leaves.
    assert_eq!(world.shown(&first_now), names(&["cloud-1", "cloud-3"]));
    assert!(world.record(&key_q, "cloud-2").is_empty());
}

#[test]
fn undoing_leaves_a_record_made_since_under_the_same_name() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    world.cloud(&key_p, &first, "cloud-1", "a");
    let (first_now, _) = world.moved("p", "q");
    world.run(&first_now, &format!("records adopt {key_p}")).ok();
    let key_q = world.key_of(&first_now);
    // `workers remove`, and a new Worker under the name.
    world.cloud(&key_q, &first_now, "cloud-1", "since");
    let since = world.record(&key_q, "cloud-1");
    let before = world
        .names("set-aside")
        .into_iter()
        .find(|name| name.contains("-before-adopt-"))
        .unwrap();
    silent_about_sessions(world.run(&first_now, &format!("records adopt {before}")).ok());
    assert_eq!(world.record(&key_q, "cloud-1"), since);
}

#[test]
fn confirming_a_clone_made_again_shows_its_cloud_workers() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    world.cloud(&key, &first, "cloud-1", "a");
    // The records remember the id of the clone, as `workers add --cloud` writes it.
    let id = fs::read_to_string(first.join(".git/agents-harness/repository-id")).unwrap();
    fs::write(world.cloud_dir(&key).join("clone-id"), id.trim()).unwrap();
    fs::remove_dir_all(&first).unwrap();
    fs::create_dir_all(&first).unwrap();
    git(&first, &["init", "-q"]);
    git(&first, &["remote", "add", "origin", FIRST]);
    assert_eq!(world.shown(&first), names(&[]));
    silent_about_sessions(world.run(&first, &format!("records adopt {key}")).ok());
    assert_eq!(world.shown(&first), names(&["cloud-1"]));
}

#[test]
fn a_key_with_only_cloud_records_and_no_claim_keeps_them_while_its_clone_stands() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key = world.key_of(&first);
    world.cloud(&key, &first, "cloud-1", "a");
    fs::remove_dir_all(world.state().join("tasks").join(&key)).unwrap();
    fs::remove_dir_all(world.state().join("repos")).unwrap();
    // Failing: the records name the clone they are of, so another clone of the origin does not take them.
    let (other, _) = world.repository("o", FIRST);
    silent_about_sessions(world.run(&other, &format!("records adopt {key}")).refused()).has("別の clone がある");
    // Passing: the clone at the path claims them, and says how many there are.
    silent_about_sessions(world.run(&first, "tasks list").ok()).has("cloud Workers 1");
    assert_eq!(world.shown(&first), names(&["cloud-1"]));
}

#[test]
fn an_adoption_recorded_without_cloud_workers_is_still_taken_back() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    let (first_now, _) = world.moved("p", "q");
    world.run(&first_now, &format!("records adopt {key_p}")).ok();
    let before = world
        .names("set-aside")
        .into_iter()
        .find(|name| name.contains("-before-adopt-"))
        .unwrap();
    // As a version before cloud Workers wrote it.
    let file = world.state().join("set-aside").join(&before).join("adopt.json");
    let mut adoption: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    adoption.as_object_mut().unwrap().remove("clouds").unwrap();
    fs::write(&file, adoption.to_string()).unwrap();
    world
        .run(&first_now, &format!("records adopt {before}"))
        .ok()
        .has("取り消した");
}

// The way out the refusal gives: the merged log goes by time and name, so a later, finished task of the name hides the unfinished one of the set. The output says so.
#[test]
fn a_task_hidden_by_a_later_one_of_the_same_cloud_worker_is_named() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    world.cloud(&key_p, &first, "cloud-1", "old");
    let as_cloud = |key: &str| {
        let line = world
            .log(key)
            .replace("\"clone\":\"app2\"", "\"clone\":\"cloud-1\"")
            .replace("\"worker\":2", "\"worker\":1001");
        fs::write(world.state().join("tasks").join(key).join("events.jsonl"), line).unwrap();
    };
    as_cloud(&key_p);
    let (first_now, _) = world.moved("p", "q");
    // The new `cloud-1` had Issue 8, which was withdrawn, and was removed.
    world.run(&first_now, "tasks list").ok();
    world.assign(&first_now, 8).ok();
    world.run(&first_now, "tasks withdraw 8").ok();
    as_cloud(&world.key_of(&first_now));
    silent_about_sessions(world.run(&first_now, &format!("records adopt {key_p}")).ok())
        .has("cloud-1 の Issue 7")
        .has("一覧に出ない");
}

// A version that did not handle these records adopted the rest and left them at the former place.
#[test]
fn cloud_records_left_at_the_former_place_are_adopted_afterwards() {
    let world = World::new();
    let (first, _) = world.repository("p", FIRST);
    world.assign(&first, 7).ok();
    let key_p = world.key_of(&first);
    let (first_now, _) = world.moved("p", "q");
    world.run(&first_now, &format!("records adopt {key_p}")).ok();
    world.cloud(&key_p, &first, "cloud-1", "a");
    assert_eq!(world.shown(&first_now), names(&[]));
    silent_about_sessions(world.run(&first_now, "records list").ok()).has(&key_p);
    silent_about_sessions(world.run(&first_now, &format!("records adopt {key_p}")).ok()).has("cloud-1");
    assert_eq!(world.shown(&first_now), names(&["cloud-1"]));
}
