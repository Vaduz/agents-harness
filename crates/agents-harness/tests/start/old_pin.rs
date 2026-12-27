//! The decision table of the pin of an existing Worker clone at launch: a pin older than the first release with the handover stops `start` before tmux is started or a clone is prepared, and the same clone with a newer
//! pin, a clone without a pin, and a launch without such a clone do not change (→ docs/decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする).
//! Failing and passing examples are kept in pairs (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).

use super::{fake_tmuxp, fixture, run};
use crate::common::{CONF_D, Scratch, pin_line, text, write};

#[test]
fn an_existing_clone_whose_pin_is_older_than_the_handover_stops_start_and_a_newer_one_does_not() {
    let scratch = Scratch::new("start-old-pin");
    let root = fixture(&scratch, Some(true));
    let worker = scratch.path.join("repo2");
    let (path, record) = fake_tmuxp(&scratch);
    // (label, the pin of repo2 (None: no conf.d), whether start stops). Failing examples: the version before the handover and an old one, with and without the v.
    // Passing examples: the first version with the handover, a newer one, and no conf.d.
    let rows: [(&str, Option<&str>, bool); 6] = [
        ("just before", Some("v2.38.0"), true),
        ("old without v", Some("2.33.0"), true),
        ("first with the handover", Some("v2.39.0"), false),
        ("newer", Some("v2.47.0"), false),
        ("no conf.d", None, false),
        ("old without v again after a newer one", Some("2.34.0"), true),
    ];
    for (label, version, stops) in rows {
        // An earlier row that launched has prepared repo3 from origin.
        let _ = std::fs::remove_dir_all(scratch.path.join("repo3"));
        let conf = worker.join(CONF_D);
        let _ = std::fs::remove_file(&conf);
        if let Some(version) = version {
            write(&worker, CONF_D, &pin_line(version));
        }
        let done = run(&scratch, &root, &["--check"], &path);
        let said = format!("{}{}", text(&done.stdout), text(&done.stderr));
        assert_eq!(done.status.code(), Some(i32::from(stops)), "{label}: {said}");
        assert_eq!(said.contains("より古い clone: 1 件"), stops, "{label}: {said}");
        let done = run(&scratch, &root, &["-d"], &path);
        let said = text(&done.stderr);
        assert_eq!(done.status.code(), Some(i32::from(stops)), "{label}: {said}");
        if stops {
            // The sentence names the clone, the pin and the fix, and nothing was prepared or started.
            assert!(
                said.contains("repo2") && said.contains(version.unwrap()) && said.contains("git pull --ff-only"),
                "{label}: {said}"
            );
            assert!(
                !record.exists() && !scratch.path.join("repo3").exists(),
                "{label}: launched or prepared"
            );
        } else {
            assert!(record.exists(), "{label}: tmuxp was not started");
            let _ = std::fs::remove_file(&record);
        }
    }
}

#[test]
fn a_launch_without_an_old_clone_prints_what_it_always_printed() {
    // Passing example: a launch whose clones are not old does not mention the pin at all (the output is as before), with a pin that is current and with no clone existing yet.
    for (label, worker2, version) in [("current", Some(true), Some("v2.47.0")), ("not yet there", None, None)] {
        let scratch = Scratch::new("start-old-pin-quiet");
        let root = fixture(&scratch, worker2);
        if let Some(version) = version {
            write(&scratch.path.join("repo2"), CONF_D, &pin_line(version));
        }
        let (path, _record) = fake_tmuxp(&scratch);
        let done = run(&scratch, &root, &["--check"], &path);
        let said = format!("{}{}", text(&done.stdout), text(&done.stderr));
        assert_eq!(done.status.code(), Some(0), "{label}: {said}");
        assert!(!said.contains("引き継ぎを持つ最初の版"), "{label}: {said}");
    }
}
