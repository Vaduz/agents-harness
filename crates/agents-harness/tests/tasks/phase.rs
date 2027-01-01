//! The `task_accept` phase of `harness tasks accept`: the commands the settings at HEAD of the Organizer's clone name run once, in the Worker's clone, with the phase's variables, after the acceptance is recorded; what is
//! only written in the working tree does not run; a failure warns and the acceptance stays, and only a row that says `required` makes the exit code 1.

use std::fs;
use std::path::Path;

use crate::agent_world::{Agent, Kind, World, wait_until};
use crate::organizer_clone::{PUSH_FLOW, commit, names, organizer_clone, worker_clone};

const CONFIG: &str = ".config/agent-harness.toml";

fn write_config(site: &Path, text: &str) {
    fs::create_dir_all(site.join(".config")).unwrap();
    fs::write(site.join(CONFIG), format!("{PUSH_FLOW}\n{text}")).unwrap();
}

/// An Organizer clone whose HEAD holds `config`, one Worker clone, and a task of Worker 2 that is reported (so that `tasks accept` can take it).
fn reported(
    label: &str,
    config: impl Fn(&Path) -> String,
) -> Option<(World, Agent, std::path::PathBuf, std::path::PathBuf)> {
    let mut world = World::new(label)?;
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let marker = world.scratch.path.join("marker");
    write_config(&site, &config(&marker));
    commit(&site, "phases");
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let worker2 = world.agent(Kind::Claude, "t", "b92c1422-aaaa-bbbb", Some("worker"), &site2);
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker2.received().len() == 1));
    let (code, out) = worker2.run("tasks report 656 --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| organizer.received().len() == 1));
    Some((world, organizer, marker, site2))
}

fn record_row(marker: &Path, extra: &str) -> String {
    format!(
        "[[phase.task_accept]]\nlabel = \"record\"\ncommand = \"sh\"\nargs = [\"-c\", \"echo \\\"$HARNESS_PHASE|$PWD|$HARNESS_PHASE_WORKER|$HARNESS_PHASE_ISSUE|$HARNESS_PHASE_ORGANIZER_ROOT\\\" >> {}\"]\n{extra}\n",
        marker.display()
    )
}

#[test]
fn the_commands_run_once_in_the_workers_clone_after_the_acceptance_and_check_runs_nothing() {
    let Some((world, organizer, marker, site2)) = reported("phase-accept", |marker| record_row(marker, "")) else {
        return;
    };
    // `--check` says what would run and runs nothing, and records nothing.
    let (code, out) = organizer.run("tasks accept 656 --check");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("What phase task_accept runs") && out.contains("record: sh"),
        "{out}"
    );
    assert!(!marker.exists());
    assert_eq!(names(&world), ["assigned", "reported"]);
    // Passing example: once, in the Worker's clone, with the variables.
    let (code, out) = organizer.run("tasks accept 656");
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&world), ["assigned", "reported", "accepted"]);
    let said = fs::read_to_string(&marker).expect("the phase command ran");
    let real = fs::canonicalize(&site2).unwrap();
    let site = fs::canonicalize(site2.with_file_name("site")).unwrap();
    assert_eq!(
        said,
        format!("task_accept|{}|2|656|{}\n", real.display(), site.display()),
        "{out}"
    );
}

#[test]
fn what_is_only_written_in_the_working_tree_does_not_run() {
    let Some((world, organizer, marker, _site2)) = reported("phase-accept-head", |_| String::new()) else {
        return;
    };
    // Failing example: written but not committed. The acceptance is recorded and nothing runs.
    write_config(&world.clone_dir("site"), &record_row(&marker, ""));
    let (code, out) = organizer.run("tasks accept 656");
    assert_eq!(code, 0, "{out}");
    assert!(!marker.exists(), "{out}");
    assert_eq!(names(&world), ["assigned", "reported", "accepted"]);
}

fn failing(marker: &Path, required: &str) -> String {
    format!(
        "[[phase.task_accept]]\nlabel = \"fails\"\ncommand = \"sh\"\nargs = [\"-c\", \"echo broken >&2; exit 3\"]\n{required}\n\n{}",
        record_row(marker, "")
    )
}

#[test]
fn a_failing_command_warns_and_the_next_still_runs_and_only_a_required_one_makes_the_exit_code_1() {
    // The two rows are in worlds of their own and run at the same time.
    std::thread::scope(|scope| {
        crate::common::parallel::spawn_named(scope, a_row_that_is_not_required_fails);
        a_required_row_fails();
    });
}

fn a_row_that_is_not_required_fails() {
    // Passing example: not required: a warning with the output, the exit code 0, the acceptance kept, and the next row runs.
    let Some((world, organizer, marker, _site2)) = reported("phase-accept-fails", |marker| failing(marker, "")) else {
        return;
    };
    let (code, out) = organizer.run("tasks accept 656");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("fails failed: exit code 3") && out.contains("broken"),
        "{out}"
    );
    assert!(marker.exists(), "{out}");
    assert_eq!(names(&world), ["assigned", "reported", "accepted"]);
}

fn a_required_row_fails() {
    // Failing example: required: the exit code is 1, the acceptance is kept (it cannot be taken back), and the rows after it do not run.
    let Some((world, organizer, marker, _site2)) =
        reported("phase-accept-required", |marker| failing(marker, "required = true"))
    else {
        return;
    };
    let (code, out) = organizer.run("tasks accept 656");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("the required row fails failed"), "{out}");
    assert!(!marker.exists(), "{out}");
    assert_eq!(names(&world), ["assigned", "reported", "accepted"]);
}

#[test]
fn a_mistake_in_the_settings_runs_nothing_and_the_acceptance_goes_through() {
    let Some((world, organizer, marker, _site2)) = reported("phase-accept-mistake", |marker| {
        format!(
            "{}\n[[phase.worker_add]]\nlabel = \"no command\"\n",
            record_row(marker, "")
        )
    }) else {
        return;
    };
    let (code, out) = organizer.run("tasks accept 656");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Row 1 of worker_add was left out: command is missing") && out.contains("runs nothing"),
        "{out}"
    );
    assert!(!marker.exists(), "{out}");
    assert_eq!(names(&world), ["assigned", "reported", "accepted"]);
}
