//! The notice that the free space of the disk is low, told by a real `harness watch` to a fake Organizer (→ docs/decisions/architecture.md#watch-はディスクの空きが少ないことを-organizer-へ-1-回だけ知らせる).
//! It holds a failing and a passing example as a pair (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! The binary has no way to be told a false free space (no environment variable, no setting), and the watch reads the real one, so the case makes the space really small: the watch is started in a new mount namespace (`unshare -rm`, no
//! privilege needed where the kernel allows it) in which a 2 MiB `tmpfs` is mounted on a directory of the Organizer's clone, almost filled, and the watch is run with that directory as its working directory. Nothing outside the namespace
//! changes. The fake agents and the throwaway tmux server are those of the `harness message` table, and `HOME`, `XDG_STATE_HOME` and `TMPDIR` are the case's own, so no real Organizer is told. Where tmux or an unprivileged
//! mount namespace is missing, the case says so and passes.

mod agent_world;
mod common;
mod organizer_clone;

use std::fs;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};

use agent_world::{Kind, World, processes_under, wait_until};
use organizer_clone::organizer_clone;

/// Whether this machine lets a process make a mount namespace and mount a `tmpfs` in it without privilege.
fn can_mount() -> bool {
    std::process::Command::new("unshare")
        .args([
            "-rm",
            "sh",
            "-c",
            "d=$(mktemp -d) && mount -t tmpfs tmpfs \"$d\" && umount \"$d\"; r=$?; rmdir \"$d\"; exit $r",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// A running watch and what it has written to its standard output so far.
struct Watch {
    child: Child,
    output: Arc<Mutex<Vec<u8>>>,
}

impl Watch {
    fn new(mut child: Child) -> Watch {
        let output = Arc::new(Mutex::new(Vec::new()));
        let (mut stdout, sink) = (child.stdout.take().unwrap(), Arc::clone(&output));
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(read @ 1..) = stdout.read(&mut chunk) {
                sink.lock().unwrap().extend_from_slice(&chunk[..read]);
            }
        });
        Watch { child, output }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.output.lock().unwrap()).into_owned()
    }

    /// Waits until the watch has gone round its loop `ROUNDS` more times. In each round it runs its passes, the one of the disk alarm among them, and then draws the heartbeat, so the spinner of a heartbeat is a round that
    /// has been made. (However many rounds there are, the disk is read at most once in 15 seconds.)
    fn goes_round_again(&self) -> bool {
        let beats = || self.text().chars().filter(|c| "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".contains(*c)).count();
        let from = beats();
        wait_until(|| beats() >= from + ROUNDS)
    }
}

/// How many rounds a case lets pass to see that no notice follows at once. They do not span the 15 seconds the watch keeps between two reads of the disk: that a disk that stays low is not told again is checked by the unit
/// tests of `watch::core::disk_alert` and `watch::cli::disk_alert`, which give the time themselves.
const ROUNDS: usize = 5;

/// A world with the Organizer's clone `site`, a fake Organizer in it, and a watch started in a clone-side directory `small` that is on a `tmpfs` of 2 MiB filled to `fill_kib` KiB. None where tmux or the mount namespace is not there.
fn watched(label: &str, fill_kib: u32, config: Option<&str>) -> Option<(World, agent_world::Agent, Watch)> {
    let mut world = World::new(label)?;
    if !can_mount() {
        common::not_run::case(
            "no mount namespaces without privileges",
            &format!("the real run of the disk space notice ({label})"),
        );
        return None;
    }
    let site = organizer_clone(&world, "site");
    let small = site.join("small");
    fs::create_dir_all(&small).unwrap();
    // The settings of the clone: a repository that writes `[language] message` gets the notice in that language.
    if let Some(text) = config {
        fs::create_dir_all(site.join(".config")).unwrap();
        fs::write(site.join(".config/agent-harness.toml"), text).unwrap();
    }
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let script = format!(
        "mount -t tmpfs -o size=2m tmpfs \"$SMALL\" && cd \"$SMALL\" && dd if=/dev/zero of=fill bs=1024 count={fill_kib} 2>/dev/null; exec \"$HARNESS\" watch"
    );
    // `outside_command` carries the world's environment (the isolated `HOME`, state and temporary directories, and the `TMUX` of its server); `unshare` is started with that environment and runs the script in the new namespace.
    let base = world.outside_command(&["watch"], &[("SMALL", small.to_str().unwrap())]);
    let mut command = std::process::Command::new("unshare");
    command
        .args(["-rm", "sh", "-c", &script])
        .env_clear()
        .envs(crate::common::profile_env())
        .envs(base.get_envs().filter_map(|(key, value)| Some((key, value?))));
    command
        .current_dir(&site)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let child = command.spawn().expect("unshare");
    Some((world, organizer, Watch::new(child)))
}

/// Stops the watch the way a person closing it would: SIGTERM, which it answers by ending in order (the stop is recorded and the process exits by itself, so the coverage data of the run is written). A watch that has not ended
/// in ten seconds is killed.
fn stop(watch: Watch) {
    let mut child = watch.child;
    // SAFETY: `kill` only sends a signal to the pid of the child this test started.
    unsafe {
        libc::kill(i32::try_from(child.id()).expect("pid"), libc::SIGTERM);
    }
    let ended = wait_until(|| child.try_wait().is_ok_and(|status| status.is_some()));
    if !ended {
        let _ = child.kill();
    }
    let _ = child.wait();
}

#[test]
fn a_watch_on_a_nearly_full_disk_tells_the_organizer_once_and_one_on_a_free_disk_tells_nothing() {
    // The two watches run at the same time. The free one is judged after the other has told its notice, so it has had at least the time that a notice takes on this machine now.
    let Some((world, organizer, watch)) = watched("disk-alert-low", 1900, None) else {
        return;
    };
    let Some((free_world, bystander, free_watch)) = watched("disk-alert-free", 100, None) else {
        stop(watch);
        return;
    };
    // Failing example: 1900 of 2048 KiB used, so under a tenth is free. One message from `harness` reaches the fake Organizer, and no second one right after it.
    let told = wait_until(|| world.messages().iter().any(|m| m["from"] == "harness"));
    let went_on = watch.goes_round_again();
    let from_harness: Vec<_> = world
        .messages()
        .into_iter()
        .filter(|m| m["from"] == "harness")
        .collect();
    // Passing example: the same with 100 of 2048 KiB used. Nothing reaches the fake Organizer. The panel shows a file system of 2 MiB, so this watch reads the disk this case made, and the rounds after that give a
    // notice the time to go.
    let read = wait_until(|| free_watch.text().contains("/ 2.0M"));
    let free_went_on = free_watch.goes_round_again();
    let from_the_free_one = free_world
        .messages()
        .into_iter()
        .filter(|m| m["from"] == "harness")
        .count();
    let screen = free_watch.text();
    // Both at the same time: a watch takes about a second to end.
    std::thread::scope(|scope| {
        crate::common::parallel::spawn_named(scope, || stop(watch));
        stop(free_watch);
    });
    assert!(told && from_harness.len() == 1, "{from_harness:?}");
    assert!(went_on, "the watch did not go on");
    assert_eq!(from_harness[0]["to"], organizer.ident().as_str());
    let body = from_harness[0]["body"].as_str().unwrap_or_default();
    // No `[language] message` is written, so the body is English, whatever the display language of the watch is.
    assert!(
        body.contains("Free disk space is low") && body.contains("The harness deletes nothing."),
        "{body}"
    );
    assert!(
        wait_until(|| organizer.received().len() == 1),
        "{:?}",
        organizer.received()
    );
    assert!(read && free_went_on, "{screen}");
    assert_eq!(from_the_free_one, 0);
    assert!(bystander.received().is_empty(), "{:?}", bystander.received());
}

#[test]
fn a_repository_that_writes_ja_for_the_messages_is_told_in_japanese() {
    // Failing example (the same fall as the first case, with `[language] message = "ja"` written in the clone): the body is the Japanese one, read from the settings of the clone, not from the display language.
    if let Some((world, _organizer, watch)) = watched("disk-alert-ja", 1900, Some("[language]\nmessage = \"ja\"\n")) {
        let told = wait_until(|| world.messages().iter().any(|m| m["from"] == "harness"));
        let body = world
            .messages()
            .into_iter()
            .find(|m| m["from"] == "harness")
            .and_then(|m| m["body"].as_str().map(str::to_string))
            .unwrap_or_default();
        stop(watch);
        assert!(told, "{body}");
        assert!(
            body.contains("ディスクの空きが少ない") && body.contains("何も削除しない"),
            "{body}"
        );
        // The watch was stopped a few seconds after it started, while its `claude --version` and `codex --version` were still running (the time-out that kills them is ten seconds): nothing of the world stays once the world is gone.
        let root = world.scratch.path.clone();
        drop(world);
        assert!(
            wait_until(|| processes_under(&root).is_empty()),
            "{:?}",
            processes_under(&root)
        );
    }
}

#[test]
fn the_fake_agents_answer_version_and_end_and_the_check_for_what_stays_sees_a_process_that_stays() {
    use std::os::unix::process::CommandExt;
    // Passing example: `claude --version`, `codex --version` and `update` of the world print a version or nothing on their own and end, so nothing of the world is left.
    let Some(world) = World::new("disk-alert-version") else {
        return;
    };
    let bin = world.scratch.path.join("bin");
    for (name, want) in [("claude", "99.0.0"), ("codex", "99.0.0")] {
        let mut command = std::process::Command::new(bin.join(name));
        let child = command
            .arg("--version")
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("fake");
        let out = child.wait_with_output().expect("wait");
        assert!(out.status.success(), "{name}: {:?}", out.status);
        assert!(String::from_utf8_lossy(&out.stdout).contains(want), "{name}");
        // `update` (the auto-update of the watch) ends at once too.
        let update = std::process::Command::new(bin.join(name))
            .arg("update")
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("fake update");
        assert!(update.success(), "{name} update: {update:?}");
    }
    assert_eq!(processes_under(&world.scratch.path), Vec::<(u32, String)>::new());
    // Failing example: a process that stays with the path of the world in its command line (what the fake without `--version` was) is found, and once it is stopped it is not.
    let mut staying = std::process::Command::new("sleep")
        .arg0(bin.join("claude"))
        .arg("60")
        .spawn()
        .expect("sleep");
    common::wait_for_environment(staying.id());
    let seen = processes_under(&world.scratch.path);
    let _ = staying.kill();
    let _ = staying.wait();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(seen[0].0, staying.id());
    assert!(processes_under(&world.scratch.path).is_empty());
}
