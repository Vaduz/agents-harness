//! Decision table for handing a command over to the clone's bootstrap when the executable found by name is not the one the clone calls for (→
//! docs/decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ).
//!
//! The clone's bootstrap is a fake sh that writes the arguments and the marker it received. Failing and passing examples are in pairs: a pin that differs hands over (arguments, marker, the
//! one line on stderr, and the exit code of the bootstrap come back), and the same version, a marked launch, `version` and a missing bootstrap do not.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{LANG_ENV, LANG_JA, MARKER_ENV, Scratch, bin, git_unchecked, text, write, write_exec};

const FAKE: &str = "#!/bin/sh\necho \"bootstrap:$*:marker=${AGENTS_HARNESS_PINNED-unset}\"\nexit 7\n";

/// A derived clone pinned at `pin`, with the fake bootstrap if `with_bootstrap`.
fn derived(scratch: &Scratch, pin: &str, with_bootstrap: bool) -> PathBuf {
    let root = scratch.path.join("clone");
    write(
        &root,
        ".config/mise/conf.d/agents-harness.toml",
        &format!("[tools]\n\"github:Vaduz/agents-harness\" = \"{pin}\"\n"),
    );
    git_unchecked(&root, &["init", "-q", "."]);
    if with_bootstrap {
        write_exec(&root.join(".agents/harness/bin/bootstrap"), FAKE);
    }
    root
}

/// Launches the built binary in `cwd` with only the environment passed, and with the marker only if `marked`.
fn run(cwd: &Path, args: &[&str], marked: bool) -> Output {
    let mut command = Command::new(bin());
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .env_clear()
        .envs(crate::common::profile_env())
        .env(LANG_ENV, LANG_JA)
        .env("HOME", cwd)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    if marked {
        command.env(MARKER_ENV, "1");
    }
    command.output().expect("cannot launch")
}

fn handed(done: &Output) -> bool {
    text(&done.stdout).contains("bootstrap:")
}

#[test]
fn a_different_pin_hands_the_command_over_with_the_marker_and_one_line() {
    let scratch = Scratch::new("handover-differs");
    let root = derived(&scratch, "v0.0.1", true);
    let done = run(&root, &["tasks", "report", "1"], false);
    // Failing example (it hands over): the bootstrap answers with the arguments as typed, with the marker, and its exit code comes back.
    assert_eq!(
        done.status.code(),
        Some(7),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(text(&done.stdout), "bootstrap:tasks report 1:marker=1\n");
    let stderr = text(&done.stderr);
    assert!(
        stderr.contains("v0.0.1") && stderr.contains(".agents/harness/bin/bootstrap restart --resume"),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
}

#[test]
fn the_same_version_a_marked_launch_and_version_stay_on_this_executable() {
    // Passing examples: the pin is the version of this executable (written with the v); the launch is marked; the subcommand is `version`.
    // Each of them writes nothing of the handover, and the fake bootstrap does not run.
    let scratch = Scratch::new("handover-stays");
    let same = derived(&scratch, concat!("v", env!("CARGO_PKG_VERSION")), true);
    let done = run(&same, &["tasks", "report", "1"], false);
    assert!(
        !handed(&done) && !text(&done.stderr).contains("引き継"),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    let other = Scratch::new("handover-stays-other");
    let old = derived(&other, "v0.0.1", true);
    let done = run(&old, &["tasks", "report", "1"], true);
    assert!(
        !handed(&done) && !text(&done.stderr).contains("引き継"),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    let done = run(&old, &["version"], false);
    assert!(
        !handed(&done) && !text(&done.stderr).contains("引き継"),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
}

#[test]
fn a_missing_bootstrap_says_so_and_the_command_continues() {
    // Failing example: no bootstrap to hand over to. The command is not stopped: one line names why and the bootstrap to use, and the command runs on this executable.
    let scratch = Scratch::new("handover-missing");
    let root = derived(&scratch, "v0.0.1", false);
    let done = run(&root, &["tasks", "report", "1"], false);
    let stderr = text(&done.stderr);
    assert!(!handed(&done), "{}", text(&done.stdout));
    assert!(
        stderr.contains("引き継げない") && stderr.contains(".agents/harness/bin/bootstrap"),
        "{stderr}"
    );
}

#[test]
fn the_harness_repository_hands_over_an_executable_that_is_not_its_build() {
    // Failing example: the clone declares the harness repository, and the built binary here is not under its target/, so the command goes to
    // src/agents_harness/bin/bootstrap (the version number of the pin plays no part).
    let scratch = Scratch::new("handover-harness");
    let root = scratch.path.join("clone");
    write(
        &root,
        "crates/agents-harness/Cargo.toml",
        "[package]\nname = \"agents-harness\"\n",
    );
    git_unchecked(&root, &["init", "-q", "."]);
    write_exec(&root.join("src/agents_harness/bin/bootstrap"), FAKE);
    let done = run(&root, &["recall", "-h"], false);
    assert_eq!(
        done.status.code(),
        Some(7),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(text(&done.stdout), "bootstrap:recall -h:marker=1\n");
    assert!(text(&done.stderr).contains("開発用のビルド"), "{}", text(&done.stderr));
}

#[test]
fn a_marked_launch_does_not_pass_the_marker_to_a_step_it_starts() {
    // Failing example: a step that writes the variable it received. Passing example: with the marker in the environment, the step sees it unset, so a session that
    // `start` or `restart` launches does not inherit it.
    let scratch = Scratch::new("handover-child");
    let root = scratch.path.join("clone");
    write(&root, ".agents/harness/.keep", "");
    write(
        &root,
        ".config/agent-harness.toml",
        "[git.pre_commit]\nenabled = true\nsteps = [\n  \
         { id = \"seen\", cmd = \"echo \\\"${AGENTS_HARNESS_PINNED-unset}\\\" > marker.seen\", lane = \"one\" },\n]\n",
    );
    git_unchecked(&root, &["init", "-q", "."]);
    let done = run(&root, &["check"], true);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("marker.seen")).unwrap_or_default(),
        "unset\n"
    );
}

#[test]
fn the_notice_of_the_handover_is_english_for_watch_and_not_for_its_help_or_for_sessions() {
    // The notice is written before the subcommand is dispatched, with the display language Japanese. Passing example: `watch` (the unknown flag ends it at
    // once). Failing examples: `watch -h` and `sessions`, which stay in the display language.
    let scratch = Scratch::new("handover-watch");
    let root = derived(&scratch, "v0.0.1", false);
    let stderr = |args: &[&str]| text(&run(&root, args, false).stderr);
    let watch = stderr(&["watch", "--nope"]);
    assert!(watch.contains("cannot be handed over"), "{watch}");
    assert!(!watch.contains("引き継"), "{watch}");
    for args in [&["watch", "-h"][..], &["sessions", "--nope"]] {
        assert!(stderr(args).contains("引き継げない"), "{args:?}");
    }
}
